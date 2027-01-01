use crate::utility::{drawing_utility::shell_icon, window_utility::process_path};
use skia_safe::EncodedImageFormat;
use std::{
    ffi::c_void,
    mem::size_of,
    path::PathBuf,
    ptr::null_mut,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{
                BI_RGB, BITMAPINFO, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
                DeleteDC, DeleteObject, GetWindowDC, HALFTONE, HBITMAP, HDC, HGDIOBJ, ReleaseDC,
                SRCCOPY, SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
            },
        },
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            Threading::{AttachThreadInput, GetCurrentThreadId},
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindow,
            GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
            GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PW_RENDERFULLCONTENT,
            SW_RESTORE, SetForegroundWindow, ShowWindow, SwitchToThisWindow, WS_EX_APPWINDOW,
            WS_EX_TOOLWINDOW,
        },
    },
    core::BOOL,
};

const THUMBNAIL_MAX_WIDTH: f32 = 640.;
const THUMBNAIL_MAX_HEIGHT: f32 = 420.;

#[derive(Clone)]
pub(super) struct WindowEntry {
    pub hwnd: HWND,
    pub title: String,
    pub process: Option<PathBuf>,
    pub aspect: f32,
}

pub(super) struct RawImage {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

pub(super) enum CaptureRequest {
    Thumbnail { hwnd: isize, requested_at: Instant },
    Icon { path: PathBuf },
}

pub(super) enum CaptureResult {
    Thumbnail {
        hwnd: isize,
        requested_at: Instant,
        image: Option<RawImage>,
    },
    Icon {
        path: PathBuf,
        png: Option<Vec<u8>>,
    },
}

#[allow(deprecated)]
pub(super) fn start_worker() -> (Sender<CaptureRequest>, Receiver<CaptureResult>) {
    let (jobs, job_rx) = mpsc::channel::<CaptureRequest>();
    let (results, result_rx) = mpsc::channel::<CaptureResult>();
    let _ = thread::Builder::new()
        .name("Grass-StageCapture".into())
        .spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            for request in job_rx {
                let result = match request {
                    CaptureRequest::Thumbnail { hwnd, requested_at } => CaptureResult::Thumbnail {
                        hwnd,
                        requested_at,
                        image: capture_thumbnail(HWND(hwnd as *mut c_void)),
                    },
                    CaptureRequest::Icon { path } => {
                        let png = shell_icon(path.as_os_str())
                            .and_then(|image| image.encode_to_data(EncodedImageFormat::PNG))
                            .map(|data| data.as_bytes().to_vec());
                        CaptureResult::Icon { path, png }
                    }
                };
                if results.send(result).is_err() {
                    break;
                }
            }
            if com {
                unsafe { CoUninitialize() };
            }
        });
    (jobs, result_rx)
}

struct EnumContext {
    foreground: HWND,
    process_id: u32,
    limit: usize,
    windows: Vec<WindowEntry>,
}

pub(super) fn background_windows(limit: usize) -> Vec<WindowEntry> {
    if limit == 0 {
        return Vec::new();
    }
    let mut context = EnumContext {
        foreground: unsafe { GetForegroundWindow() },
        process_id: std::process::id(),
        limit,
        windows: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_window),
            LPARAM((&raw mut context).cast::<c_void>() as isize),
        );
    }
    context.windows
}

unsafe extern "system" fn enum_window(hwnd: HWND, lp: LPARAM) -> BOOL {
    unsafe {
        let context = &mut *(lp.0 as *mut EnumContext);
        if context.windows.len() >= context.limit {
            return BOOL(0);
        }
        if hwnd.is_invalid() || hwnd == context.foreground || !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut process_id = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
        if process_id == 0 || process_id == context.process_id {
            return BOOL(1);
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex_style & WS_EX_TOOLWINDOW.0 != 0 {
            return BOOL(1);
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid())
            && ex_style & WS_EX_APPWINDOW.0 == 0
        {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }
        let mut class_buffer = [0u16; 96];
        let class_len = GetClassNameW(hwnd, &mut class_buffer).max(0) as usize;
        let class = String::from_utf16_lossy(&class_buffer[..class_len]);
        if matches!(
            class.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "ApplicationManager_ImmersiveShellWindow"
                | "MultitaskingViewFrame"
                | "ForegroundStaging"
                | "XamlExplorerHostIslandWindow"
        ) {
            return BOOL(1);
        }
        let title_len = GetWindowTextLengthW(hwnd);
        if title_len <= 0 {
            return BOOL(1);
        }
        let mut title_buffer = vec![0u16; title_len as usize + 1];
        let title_len = GetWindowTextW(hwnd, &mut title_buffer).max(0) as usize;
        let title = String::from_utf16_lossy(&title_buffer[..title_len]);
        let title = title.trim().to_owned();
        if title.is_empty() {
            return BOOL(1);
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err()
            || rect.right - rect.left < 40
            || rect.bottom - rect.top < 24
        {
            return BOOL(1);
        }
        let width = (rect.right - rect.left) as f32;
        let height = (rect.bottom - rect.top).max(1) as f32;
        context.windows.push(WindowEntry {
            hwnd,
            title,
            process: process_path(hwnd),
            aspect: (width / height).clamp(1.0, 1.85),
        });
        BOOL(1)
    }
}

pub(super) fn activate_window(hwnd: HWND) {
    unsafe {
        if hwnd.is_invalid() || !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let foreground = GetForegroundWindow();
        let current = GetCurrentThreadId();
        let target = GetWindowThreadProcessId(hwnd, None);
        let foreground_thread = if foreground.is_invalid() {
            0
        } else {
            GetWindowThreadProcessId(foreground, None)
        };
        let mut attached_foreground = false;
        let mut attached_target = false;
        if foreground_thread != 0 && foreground_thread != current {
            attached_foreground = AttachThreadInput(current, foreground_thread, true).as_bool();
        }
        if target != 0 && target != current && target != foreground_thread {
            attached_target = AttachThreadInput(current, target, true).as_bool();
        }
        let _ = SetForegroundWindow(hwnd);
        if GetForegroundWindow() != hwnd {
            SwitchToThisWindow(hwnd, true);
        }
        if attached_target {
            let _ = AttachThreadInput(current, target, false);
        }
        if attached_foreground {
            let _ = AttachThreadInput(current, foreground_thread, false);
        }
    }
}

struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut c_void,
    width: i32,
    height: i32,
}

impl Dib {
    unsafe fn new(width: i32, height: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize =
                size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB.0;
            let mut bits = null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(_) => {
                    let _ = DeleteDC(dc);
                    return None;
                }
            };
            let previous = SelectObject(dc, HGDIOBJ(bitmap.0));
            Some(Self {
                dc,
                bitmap,
                previous,
                bits,
                width,
                height,
            })
        }
    }

    fn pixels(&self) -> Option<Vec<u8>> {
        if self.bits.is_null() || self.width <= 0 || self.height <= 0 {
            return None;
        }
        let len = (self.width as usize)
            .checked_mul(self.height as usize)?
            .checked_mul(4)?;
        let bytes = unsafe { std::slice::from_raw_parts(self.bits.cast::<u8>(), len) };
        let mut pixels = bytes.to_vec();
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        Some(pixels)
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

fn capture_thumbnail(hwnd: HWND) -> Option<RawImage> {
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return None;
        }
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if !(40..=10000).contains(&width) || !(24..=10000).contains(&height) {
            return None;
        }
        let scale = (THUMBNAIL_MAX_WIDTH / width as f32)
            .min(THUMBNAIL_MAX_HEIGHT / height as f32)
            .min(1.);
        let thumb_width = (width as f32 * scale).round().max(1.) as i32;
        let thumb_height = (height as f32 * scale).round().max(1.) as i32;
        let source = Dib::new(width, height)?;
        let target = Dib::new(thumb_width, thumb_height)?;
        let printed =
            PrintWindow(hwnd, source.dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        if !printed {
            let window_dc = GetWindowDC(Some(hwnd));
            if window_dc.is_invalid() {
                return None;
            }
            let copied = BitBlt(
                source.dc,
                0,
                0,
                width,
                height,
                Some(window_dc),
                0,
                0,
                SRCCOPY,
            )
            .is_ok();
            let _ = ReleaseDC(Some(hwnd), window_dc);
            if !copied {
                return None;
            }
        }
        SetStretchBltMode(target.dc, HALFTONE);
        let _ = SetBrushOrgEx(target.dc, 0, 0, None);
        if !StretchBlt(
            target.dc,
            0,
            0,
            thumb_width,
            thumb_height,
            Some(source.dc),
            0,
            0,
            width,
            height,
            SRCCOPY,
        )
        .as_bool()
        {
            return None;
        }
        let pixels = target.pixels()?;
        Some(RawImage {
            width: thumb_width,
            height: thumb_height,
            pixels,
        })
    }
}
