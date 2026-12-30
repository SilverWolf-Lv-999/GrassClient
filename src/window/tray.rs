use anyhow::{Result, ensure};
use std::sync::OnceLock;
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub const TRAY_EVENT: u32 = WM_APP + 1;
pub const TRAY_ACTION: u32 = WM_APP + 2;
pub static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

pub struct Tray(NOTIFYICONDATAW);

impl Tray {
    pub fn new(hwnd: HWND, icon: HICON) -> Result<Self> {
        TASKBAR_CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY_EVENT,
            hIcon: icon,
            ..Default::default()
        };
        for (dst, ch) in data.szTip.iter_mut().zip("Grass Client".encode_utf16()) {
            *dst = ch;
        }
        let tray = Self(data);
        ensure!(tray.show(), "Could not add the Grass Client tray icon");
        Ok(tray)
    }

    pub fn show(&self) -> bool {
        unsafe { Shell_NotifyIconW(NIM_ADD, &self.0).as_bool() }
    }

    pub fn menu(&self, visible: bool) -> Result<i32> {
        unsafe {
            let mut pos = POINT::default();
            GetCursorPos(&mut pos)?;
            let menu = CreatePopupMenu()?;
            let result = (|| {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    1,
                    if visible {
                        w!("Hide ClickGUI")
                    } else {
                        w!("Open ClickGUI")
                    },
                )?;
                AppendMenuW(menu, MF_STRING, 2, w!("Exit Grass Client"))?;
                let _ = SetForegroundWindow(self.0.hWnd);
                Ok(TrackPopupMenu(
                    menu,
                    TPM_RIGHTBUTTON | TPM_RETURNCMD,
                    pos.x,
                    pos.y,
                    None,
                    self.0.hWnd,
                    None,
                )
                .0)
            })();
            let _ = DestroyMenu(menu);
            result
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.0);
        }
    }
}
