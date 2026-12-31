use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

pub fn clipboard_text() -> Option<String> {
    use windows::Win32::{
        Foundation::HGLOBAL,
        System::{DataExchange::*, Memory::*},
    };
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(13).ok().and_then(|handle| {
            let memory = HGLOBAL(handle.0);
            let length = GlobalSize(memory) / 2;
            let ptr = GlobalLock(memory).cast::<u16>();
            if ptr.is_null() {
                return None;
            }
            let slice = std::slice::from_raw_parts(ptr, length);
            let end = slice.iter().position(|&c| c == 0).unwrap_or(length);
            let text = String::from_utf16_lossy(&slice[..end]);
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

pub fn poll_keys<const N: usize>(keys: &mut [bool; N], codes: [i32; N]) -> bool {
    let mut changed = false;
    for (key, code) in keys.iter_mut().zip(codes) {
        let down = unsafe { GetAsyncKeyState(code) } < 0;
        changed |= *key != down;
        *key = down;
    }
    changed
}

pub fn message_key(key: u16, flags: isize) -> u16 {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let extended = flags & (1 << 24) != 0;
    match VIRTUAL_KEY(key) {
        VK_SHIFT | VK_PROCESSKEY => match (flags >> 16) & 0x7f {
            0x36 => VK_RSHIFT.0,
            0x2a => VK_LSHIFT.0,
            _ if unsafe { GetAsyncKeyState(VK_RSHIFT.0.into()) } < 0 => VK_RSHIFT.0,
            _ if key == VK_PROCESSKEY.0 => key,
            _ => VK_LSHIFT.0,
        },
        VK_CONTROL => {
            if extended {
                VK_RCONTROL.0
            } else {
                VK_LCONTROL.0
            }
        }
        VK_MENU => {
            if extended {
                VK_RMENU.0
            } else {
                VK_LMENU.0
            }
        }
        _ => key,
    }
}

pub fn key_name(key: u16) -> String {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    match VIRTUAL_KEY(key) {
        VK_RSHIFT => "Right Shift",
        VK_LSHIFT => "Left Shift",
        VK_SHIFT => "Shift",
        VK_RCONTROL => "Right Ctrl",
        VK_LCONTROL => "Left Ctrl",
        VK_CONTROL => "Ctrl",
        VK_RMENU => "Right Alt",
        VK_LMENU => "Left Alt",
        VK_MENU => "Alt",
        VK_INSERT => "Insert",
        VK_BACK => "Backspace",
        VK_TAB => "Tab",
        VK_RETURN => "Enter",
        VK_SPACE => "Space",
        VK_PAUSE => "Pause",
        VK_CAPITAL => "Caps Lock",
        VK_HOME => "Home",
        VK_END => "End",
        VK_LEFT => "Left",
        VK_RIGHT => "Right",
        VK_UP => "Up",
        VK_DOWN => "Down",
        VK_PRIOR => "Page Up",
        VK_NEXT => "Page Down",
        VK_LWIN => "Left Win",
        VK_RWIN => "Right Win",
        VK_NUMLOCK => "Num Lock",
        VK_SCROLL => "Scroll Lock",
        VK_SNAPSHOT => "Print Screen",
        VK_APPS => "Menu",
        VK_MULTIPLY => "Num *",
        VK_ADD => "Num +",
        VK_SUBTRACT => "Num -",
        VK_DIVIDE => "Num /",
        VK_DECIMAL => "Num .",
        _ => {
            return match key {
                0x30..=0x39 | 0x41..=0x5a => (key as u8 as char).to_string(),
                0x60..=0x69 => format!("Num {}", key - 0x60),
                0x70..=0x87 => format!("F{}", key - 0x6f),
                _ => {
                    let mut text = [0u16; 64];
                    let len = unsafe {
                        let scan = MapVirtualKeyW(key.into(), MAPVK_VK_TO_VSC_EX);
                        let extended = u32::from(scan & 0xff00 == 0xe000);
                        GetKeyNameTextW(
                            (((scan & 0xff) << 16) | (extended << 24)) as i32,
                            &mut text,
                        )
                    };
                    if len > 0 && text[..len as usize].iter().all(|&c| c < 128) {
                        String::from_utf16_lossy(&text[..len as usize])
                    } else {
                        format!("VK {key:02X}")
                    }
                }
            };
        }
    }
    .to_owned()
}
