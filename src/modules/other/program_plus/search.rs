use crate::utility::window_utility::process_name;
use std::{
    fs::OpenOptions,
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::*,
    },
};

pub(super) struct Hook {
    handle: HWINEVENTHOOK,
    path: PathBuf,
    restore: bool,
}

impl Hook {
    pub fn install() -> Result<Self, &'static str> {
        #[cfg(not(test))]
        let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LocalAppData")?)
            .join(r"Microsoft\PowerToys\PowerToys Run\settings.json");
        #[cfg(test)]
        let path = PathBuf::new();
        let handle = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(activated),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if handle.is_invalid() {
            return Err("PowerToys Run hook failed");
        }
        Ok(Self {
            handle,
            path,
            restore: false,
        })
    }

    pub fn enable_pinyin(&mut self) -> Result<(), &'static str> {
        self.restore |= set_pinyin(&self.path, true).map_err(|_| "Check PowerToys Run settings")?;
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), &'static str> {
        if self.restore {
            set_pinyin(&self.path, false)
                .map_err(|_| "Could not restore PowerToys Run settings")?;
            self.restore = false;
        }
        Ok(())
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.handle);
        }
        let _ = self.stop();
    }
}

unsafe extern "system" fn activated(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if !hwnd.is_invalid() && process_name(hwnd).as_deref() == Some("powertoys.powerlauncher.exe") {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP + 4, WPARAM(0), LPARAM(0));
        }
    }
}

fn set_pinyin(path: &Path, enabled: bool) -> io::Result<bool> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(path)?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    let current = json["properties"]["use_pinyin"]
        .as_bool()
        .ok_or(io::ErrorKind::InvalidData)?;
    if current == enabled {
        return Ok(false);
    }
    let pattern = regex::Regex::new(r#""use_pinyin"\s*:\s*(true|false)"#).unwrap();
    let mut matches = pattern.captures_iter(&text);
    let value = matches
        .next()
        .and_then(|m| m.get(1))
        .ok_or(io::ErrorKind::InvalidData)?;
    if matches.next().is_some() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    file.seek(SeekFrom::Start(value.start() as u64))?;
    if enabled {
        file.write_all(b"true ")?;
    } else {
        file.write_all(b"false")?;
        let tail = &text[value.end()..];
        if !tail.starts_with(' ') {
            file.write_all(tail.as_bytes())?;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn hook_restores_only_its_own_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let original = r#"{"properties":{"use_pinyin":false,"theme":1}}"#;
        fs::write(&path, original).unwrap();
        let mut hook = Hook::install().unwrap();
        hook.path = path.clone();
        hook.enable_pinyin().unwrap();
        hook.enable_pinyin().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            original.replace("false", "true ")
        );
        hook.stop().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        hook.enable_pinyin().unwrap();
        fs::write(&path, r#"{"properties":{"use_pinyin":true,"theme":2}}"#).unwrap();
        drop(hook);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            original.replace("1", "2")
        );
    }

    #[test]
    fn existing_pinyin_and_invalid_settings_are_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut hook = Hook::install().unwrap();
        hook.path = path.clone();
        for text in [
            "\u{feff}{\"properties\":{\"use_pinyin\":true}}",
            r#"{"properties":{"use_pinyin":"false"}}"#,
            r#"{"properties":{}}"#,
            "{",
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(hook.enable_pinyin().is_ok(), text.contains("true"));
            hook.stop().unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }
}
