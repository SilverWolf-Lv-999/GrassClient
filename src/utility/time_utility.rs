use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Default)]
pub struct Clock {
    pub text: String,
    display: Option<(u16, u16, Option<u16>, bool)>,
}

impl Clock {
    pub fn update(&mut self, seconds: bool, hour24: bool, redraw: &mut bool) -> u32 {
        let now = unsafe { GetLocalTime() };
        let mut wait = 1000 - u32::from(now.wMilliseconds);
        if !seconds {
            wait += 1000 * 59_u32.saturating_sub(u32::from(now.wSecond));
        }
        let display = (
            now.wHour,
            now.wMinute,
            seconds.then_some(now.wSecond),
            hour24,
        );
        if self.display != Some(display) {
            self.display = Some(display);
            let hour = if hour24 {
                now.wHour
            } else {
                (now.wHour + 11) % 12 + 1
            };
            self.text = format!("{hour:02}:{:02}", now.wMinute);
            if seconds {
                self.text.push_str(&format!(":{:02}", now.wSecond));
            }
            if !hour24 {
                self.text
                    .push_str(if now.wHour < 12 { " AM" } else { " PM" });
            }
            *redraw = true;
        }
        wait
    }
}
