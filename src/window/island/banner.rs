use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::*,
        },
    },
    core::PWSTR,
};

pub(super) struct Hook([HWINEVENTHOOK; 2]);

impl Hook {
    pub fn install() -> Self {
        Self(
            [EVENT_OBJECT_SHOW, EVENT_OBJECT_NAMECHANGE].map(|event| unsafe {
                SetWinEventHook(
                    event,
                    event,
                    None,
                    Some(shown),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            }),
        )
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        for hook in self.0 {
            if !hook.is_invalid() {
                unsafe {
                    let _ = UnhookWinEvent(hook);
                }
            }
        }
    }
}

unsafe extern "system" fn shown(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != 0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    unsafe {
        let mut buffer = [0u16; 128];
        let count = GetClassNameW(hwnd, &mut buffer) as usize;
        let class = String::from_utf16_lossy(&buffer[..count]);
        if !matches!(
            class.as_str(),
            "Windows.UI.Core.CoreWindow"
                | "Xaml_WindowedPopupClass"
                | "ToastWindow"
                | "ToastNotificationWindow"
        ) {
            return;
        }
        if GetAncestor(hwnd, GA_ROOT) != hwnd {
            return;
        }
        let count = GetWindowTextW(hwnd, &mut buffer) as usize;
        let title = String::from_utf16_lossy(&buffer[..count]);
        let named = matches!(
            title.as_str(),
            "新通知"
                | "新通知。"
                | "新的通知"
                | "新增通知"
                | "New notification"
                | "New Notification"
                | "New notification."
        );
        if !named && !class.starts_with("Toast") {
            if !title.is_empty() && title != "DesktopWindowXamlSource" {
                return;
            }
            let mut rect = RECT::default();
            let mut work = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err()
                || SystemParametersInfoW(
                    SPI_GETWORKAREA,
                    0,
                    Some((&raw mut work).cast()),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
                )
                .is_err()
            {
                return;
            }
            let unit = 96. / GetDpiForWindow(hwnd).max(1) as f32;
            if !(340.0..=420.0).contains(&((rect.right - rect.left) as f32 * unit))
                || !(55.0..=480.0).contains(&((rect.bottom - rect.top) as f32 * unit))
                || (work.right - rect.right).abs() as f32 * unit > 32.
                || (work.bottom - rect.bottom).abs() as f32 * unit > 48.
            {
                return;
            }
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return;
        };
        let mut path = [0u16; 1024];
        let mut size = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            Default::default(),
            PWSTR(path.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        if result.is_err() {
            return;
        }
        let path = String::from_utf16_lossy(&path[..size as usize]).to_ascii_lowercase();
        let host = path.rsplit('\\').next().unwrap_or_default();
        if matches!(host, "shellexperiencehost.exe" | "shellhost.exe")
            || (named || class.starts_with("Toast"))
                && matches!(host, "explorer.exe" | "sihost.exe")
        {
            let _ = ShowWindowAsync(hwnd, SW_HIDE);
        }
    }
}

#[cfg(test)]
#[test]
fn shell_event_hooks_register() {
    let hook = Hook::install();
    assert!(hook.0.iter().all(|h| !h.is_invalid()));
}
