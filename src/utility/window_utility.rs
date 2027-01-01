use std::path::PathBuf;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND},
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    },
    core::PWSTR,
};

pub fn process_path(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return None;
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
            return None;
        }
        let path = String::from_utf16_lossy(&path[..size as usize]);
        Some(PathBuf::from(path))
    }
}

pub fn process_name(hwnd: HWND) -> Option<String> {
    let path = process_path(hwnd)?;
    Some(path.file_name()?.to_str()?.to_ascii_lowercase())
}
