use std::{
    cell::Cell,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW},
        System::{
            Com::*,
            Ole::*,
            SystemServices::MODIFIERKEYS_FLAGS,
            Threading::{
                GetCurrentThreadId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Input::KeyboardAndMouse::*,
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{AgileReference, HSTRING, Interface, PWSTR, Ref, Result, implement},
};

thread_local! {
    static SOURCE: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

unsafe extern "system" fn capture(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_CAPTUREEND {
        if SOURCE.get() == hwnd {
            SOURCE.set(HWND::default());
        }
        return;
    }
    unsafe {
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class) as usize;
        if !class[..n]
            .iter()
            .copied()
            .eq("CLIPBRDWNDCLASS".encode_utf16())
        {
            return;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return;
        };
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            Default::default(),
            PWSTR(path.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        if result.is_ok()
            && String::from_utf16_lossy(&path[..len as usize])
                .rsplit('\\')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"))
        {
            SOURCE.set(hwnd);
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}

#[derive(Default)]
struct State {
    over: AtomicBool,
    outgoing: AtomicBool,
    paths: Mutex<Vec<PathBuf>>,
}

#[implement(IDropTarget, Agile = false)]
struct Target {
    hwnd: usize,
    state: Arc<State>,
    helper: Option<AgileReference<IDropTargetHelper>>,
}

const FILES: FORMATETC = FORMATETC {
    cfFormat: CF_HDROP.0,
    ptd: std::ptr::null_mut(),
    dwAspect: DVASPECT_CONTENT.0,
    lindex: -1,
    tymed: TYMED_HGLOBAL.0 as u32,
};

fn allowed(effect: DROPEFFECT, files: bool) -> DROPEFFECT {
    if !files {
        DROPEFFECT_NONE
    } else if effect.contains(DROPEFFECT_LINK) {
        DROPEFFECT_LINK
    } else {
        effect & DROPEFFECT_COPY
    }
}

fn read_files(data: &IDataObject) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    unsafe {
        let Ok(mut medium) = data.GetData(&FILES) else {
            return paths;
        };
        if medium.tymed == TYMED_HGLOBAL.0 as u32 {
            let drop = HDROP(medium.u.hGlobal.0);
            let count = DragQueryFileW(drop, u32::MAX, None);
            let mut buffer = Vec::new();
            for i in 0..count {
                let size = DragQueryFileW(drop, i, None);
                buffer.resize(size as usize + 1, 0);
                if size > 0 && DragQueryFileW(drop, i, Some(&mut buffer)) == size {
                    let path = PathBuf::from(OsString::from_wide(&buffer[..size as usize]));
                    if path.is_absolute() && path.symlink_metadata().is_ok() {
                        paths.push(path);
                    }
                }
            }
        }
        ReleaseStgMedium(&mut medium);
    }
    paths
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let data = data.ok()?;
        unsafe {
            let accepted = !self.state.outgoing.load(Relaxed) && data.QueryGetData(&FILES) == S_OK;
            *effect = allowed(*effect, accepted);
            self.state.over.store(*effect != DROPEFFECT_NONE, Relaxed);
            if let Some(helper) = self.helper.as_ref().and_then(|h| h.resolve().ok()) {
                let _ = helper.DragEnter(
                    HWND(self.hwnd as _),
                    data,
                    &POINT { x: pt.x, y: pt.y },
                    *effect,
                );
            }
            let _ = PostMessageW(Some(HWND(self.hwnd as _)), WM_NULL, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *effect = allowed(*effect, self.state.over.load(Relaxed));
            if let Some(helper) = self.helper.as_ref().and_then(|h| h.resolve().ok()) {
                let _ = helper.DragOver(&POINT { x: pt.x, y: pt.y }, *effect);
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.state.over.store(false, Relaxed);
        unsafe {
            if let Some(helper) = self.helper.as_ref().and_then(|h| h.resolve().ok()) {
                let _ = helper.DragLeave();
            }
            let _ = PostMessageW(Some(HWND(self.hwnd as _)), WM_NULL, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let data = data.ok()?;
        unsafe {
            *effect = allowed(
                *effect,
                self.state.over.swap(false, Relaxed) && !self.state.outgoing.load(Relaxed),
            );
            if *effect != DROPEFFECT_NONE {
                let paths = read_files(data);
                if paths.is_empty() {
                    *effect = DROPEFFECT_NONE;
                } else {
                    self.state.paths.lock().unwrap().extend(paths);
                }
            }
            if let Some(helper) = self.helper.as_ref().and_then(|h| h.resolve().ok()) {
                let _ = helper.Drop(data, &POINT { x: pt.x, y: pt.y }, *effect);
            }
            let _ = PostMessageW(Some(HWND(self.hwnd as _)), WM_NULL, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }
}

fn shell_data(path: &Path) -> Result<IDataObject> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        let helper: Result<IDragSourceHelper> =
            CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER);
        if let Ok(helper) = helper
            && let Ok(factory) = item.cast::<IShellItemImageFactory>()
            && let Ok(bitmap) = factory
                .GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_INCACHEONLY)
                .or_else(|_| factory.GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_ICONONLY))
        {
            let mut info = BITMAP::default();
            GetObjectW(
                bitmap.into(),
                size_of::<BITMAP>() as i32,
                Some((&raw mut info).cast()),
            );
            let size = SIZE {
                cx: info.bmWidth,
                cy: info.bmHeight,
            };
            let image = SHDRAGIMAGE {
                sizeDragImage: size,
                ptOffset: POINT {
                    x: size.cx / 2,
                    y: size.cy / 2,
                },
                hbmpDragImage: bitmap,
                crColorKey: COLORREF(u32::MAX),
            };
            if helper.InitializeFromBitmap(&image, &data).is_err() {
                let _ = DeleteObject(bitmap.into());
            }
        }
        Ok(data)
    }
}

pub(super) struct Transfer {
    hwnd: HWND,
    hook: HWINEVENTHOOK,
    state: Arc<State>,
    pending: Option<(POINT, PathBuf)>,
    active: bool,
}

impl Transfer {
    pub fn register(hwnd: HWND) -> Result<Self> {
        unsafe {
            OleInitialize(None)?;
            let state = Arc::new(State::default());
            let target: IDropTarget = Target {
                hwnd: hwnd.0 as usize,
                state: state.clone(),
                helper: CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)
                    .and_then(|h| AgileReference::new(&h))
                    .ok(),
            }
            .into();
            let result = RegisterDragDrop(hwnd, &target);
            drop(target);
            if let Err(error) = result {
                OleUninitialize();
                return Err(error);
            }
            let hook = SetWinEventHook(
                EVENT_SYSTEM_CAPTURESTART,
                EVENT_SYSTEM_CAPTUREEND,
                None,
                Some(capture),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            Ok(Self {
                hwnd,
                state,
                hook,
                pending: None,
                active: false,
            })
        }
    }

    pub fn poll(&mut self, ui: &mut super::Ui) -> bool {
        let paths = std::mem::take(&mut *self.state.paths.lock().unwrap());
        let over = self.state.over.load(Relaxed);
        if !SOURCE.get().is_invalid()
            && (!paths.is_empty()
                || unsafe {
                    GetAsyncKeyState(VK_LBUTTON.0.into()) >= 0
                        && GetAsyncKeyState(VK_RBUTTON.0.into()) >= 0
                })
        {
            SOURCE.set(HWND::default());
        }
        let active = over || !SOURCE.get().is_invalid();
        let finished = !active && (self.active || !paths.is_empty());
        self.active = active;
        ui.modules.island.file_drag(active, over, paths);
        if finished {
            self.refresh_pointer(ui);
        }
        active
    }

    fn refresh_pointer(&self, ui: &mut super::Ui) {
        unsafe {
            let mut pt = POINT::default();
            let hovered = GetCursorPos(&mut pt).is_ok() && WindowFromPoint(pt) == self.hwnd;
            if hovered {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    ..Default::default()
                });
            }
            ui.modules.island.pointer(hovered, false);
        }
    }

    pub fn mouse(&mut self, ui: &mut super::Ui, message: u32) {
        unsafe {
            let mut pt = POINT::default();
            if let Some(path) = ui.modules.island.take_drag_file() {
                if GetCursorPos(&mut pt).is_ok() {
                    SetCapture(self.hwnd);
                    self.pending = Some((pt, path));
                }
                return;
            }
            let Some((start, _)) = &self.pending else {
                return;
            };
            if GetCapture() != self.hwnd
                || message == WM_LBUTTONUP
                || GetAsyncKeyState(VK_LBUTTON.0.into()) >= 0
            {
                self.pending = None;
                if GetCapture() == self.hwnd {
                    let _ = ReleaseCapture();
                }
                self.refresh_pointer(ui);
                return;
            }
            if !matches!(message, WM_MOUSEMOVE | crate::window::WM_MOUSELEAVE)
                || GetCursorPos(&mut pt).is_err()
                || ((pt.x - start.x).abs() < GetSystemMetrics(SM_CXDRAG)
                    && (pt.y - start.y).abs() < GetSystemMetrics(SM_CYDRAG))
            {
                return;
            }
            let (_, path) = self.pending.take().unwrap();
            let _ = ReleaseCapture();
            let mut moved = false;
            if let Ok(data) = shell_data(&path)
                && GetAsyncKeyState(VK_LBUTTON.0.into()) < 0
            {
                self.state.outgoing.store(true, Relaxed);
                moved = SHDoDragDrop(
                    Some(self.hwnd),
                    &data,
                    None,
                    DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
                )
                .is_ok_and(|effect| effect.contains(DROPEFFECT_MOVE));
                self.state.outgoing.store(false, Relaxed);
            }
            if moved
                || path
                    .symlink_metadata()
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
            {
                ui.modules.island.forget_file(&path);
            }
            self.refresh_pointer(ui);
        }
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
            if !self.hook.is_invalid() {
                let _ = UnhookWinEvent(self.hook);
            }
            SOURCE.set(HWND::default());
            let _ = RevokeDragDrop(self.hwnd);
            OleUninitialize();
        }
    }
}

#[cfg(test)]
#[test]
fn shell_file_and_folder_roundtrip() -> anyhow::Result<()> {
    use windows::Win32::System::{
        DataExchange::RegisterClipboardFormatW,
        SystemServices::{MK_CONTROL, MK_LBUTTON, MK_SHIFT},
    };
    let root = tempfile::tempdir()?;
    let file = root.path().join("笔记.txt");
    let folder = root.path().join("资料");
    let dest = root.path().join("目标");
    std::fs::write(&file, "GrassClient")?;
    std::fs::create_dir(&folder)?;
    std::fs::create_dir(&dest)?;
    unsafe {
        OleInitialize(None)?;
        let state = Arc::new(State::default());
        let target: IDropTarget = Target {
            hwnd: 0,
            state: state.clone(),
            helper: None,
        }
        .into();
        let all = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
        let pt = POINTL::default();
        for path in [&file, &folder] {
            let data = shell_data(path)?;
            let shell = FORMATETC {
                cfFormat: RegisterClipboardFormatW(CFSTR_SHELLIDLIST) as u16,
                ..FILES
            };
            assert_eq!(data.QueryGetData(&shell), S_OK);
            let mut effect = DROPEFFECT_MOVE;
            target.DragEnter(&data, MK_LBUTTON, pt, &mut effect)?;
            assert_eq!(effect, DROPEFFECT_NONE);
            target.DragLeave()?;
            effect = all;
            target.DragEnter(&data, MK_LBUTTON, pt, &mut effect)?;
            assert!(state.over.load(Relaxed));
            assert_eq!(effect, DROPEFFECT_LINK);
            target.DragOver(MK_LBUTTON, pt, &mut effect)?;
            target.Drop(&data, Default::default(), pt, &mut effect)?;
            assert!(!state.over.load(Relaxed));
            let paths = std::mem::take(&mut *state.paths.lock().unwrap());
            assert_eq!(paths.len(), 1);
            assert_eq!(paths[0].canonicalize()?, path.canonicalize()?);
            assert!(path.exists());
            state.outgoing.store(true, Relaxed);
            effect = all;
            target.DragEnter(&data, MK_LBUTTON, pt, &mut effect)?;
            assert_eq!(effect, DROPEFFECT_NONE);
            target.DragLeave()?;
            state.outgoing.store(false, Relaxed);
        }
        drop(target);
        assert_eq!(std::fs::read_to_string(&file)?, "GrassClient");
        let destination: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(dest.as_os_str()), None)?;
        let receiver: IDropTarget = destination.BindToHandler(None, &BHID_SFUIObject)?;
        for (path, key) in [(&file, MODIFIERKEYS_FLAGS::default()), (&folder, MK_SHIFT)] {
            let data = shell_data(path)?;
            let mut effect = all;
            receiver.DragEnter(&data, MK_LBUTTON | key, pt, &mut effect)?;
            assert!(effect.contains(DROPEFFECT_MOVE));
            receiver.Drop(&data, key, pt, &mut effect)?;
            assert!(dest.join(path.file_name().unwrap()).exists());
            assert!(!path.exists());
        }
        let copy = root.path().join("复制.txt");
        std::fs::write(&copy, "copy")?;
        let data = shell_data(&copy)?;
        let mut effect = all;
        receiver.DragEnter(&data, MK_LBUTTON | MK_CONTROL, pt, &mut effect)?;
        assert_eq!(effect, DROPEFFECT_COPY);
        receiver.Drop(&data, MK_CONTROL, pt, &mut effect)?;
        assert_eq!(std::fs::read(&copy)?, std::fs::read(dest.join("复制.txt"))?);
        drop(data);
        drop(receiver);
        drop(destination);
        OleUninitialize();
    }
    Ok(())
}
