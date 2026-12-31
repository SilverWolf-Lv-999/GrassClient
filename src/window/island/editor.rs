use anyhow::Result;
use skia_safe::Rect;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

#[derive(Default)]
pub struct Editor {
    pub hwnd: HWND,
    font: HFONT,
}

impl Editor {
    pub fn hide(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
                let _ = DeleteObject(self.font.into());
            }
            self.hwnd = HWND::default();
        }
    }

    pub fn text(&self) -> String {
        unsafe {
            let mut chars = vec![0; GetWindowTextLengthW(self.hwnd) as usize + 1];
            let len = GetWindowTextW(self.hwnd, &mut chars);
            String::from_utf16_lossy(&chars[..len as usize])
        }
    }

    pub fn update(
        &mut self,
        parent: HWND,
        input: Option<(Rect, &mut String)>,
        left: f32,
        scale: f32,
    ) -> Result<()> {
        let Some((rect, text)) = input else {
            self.hide();
            return Ok(());
        };
        unsafe {
            let first = self.hwnd.is_invalid();
            if first {
                self.hwnd = CreateWindowExW(
                    WS_EX_LAYERED,
                    w!("EDIT"),
                    &HSTRING::from(text.as_str()),
                    WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                    0,
                    0,
                    1,
                    1,
                    Some(parent),
                    None,
                    None,
                    None,
                )?;
                SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA)?;
                self.font = CreateFontW(
                    -(14. * scale).round() as i32,
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    w!("Microsoft YaHei UI"),
                );
                SendMessageW(
                    self.hwnd,
                    WM_SETFONT,
                    Some(WPARAM(self.font.0 as usize)),
                    None,
                );
            }
            SetWindowPos(
                self.hwnd,
                None,
                ((rect.left - left + 10.) * scale).round() as i32,
                ((rect.center_y() - 10.) * scale).round() as i32,
                ((rect.width() - 20.) * scale).round() as i32,
                (22. * scale).ceil() as i32,
                SWP_SHOWWINDOW | SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
            if first {
                let _ = SetForegroundWindow(parent);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        Ok(())
    }
}
