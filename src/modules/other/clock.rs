use crate::common::value::{BooleanValue, Settings};
use crate::utility::drawing_utility::Drawing;
use skia_safe::Rect;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[allow(non_snake_case)]
pub struct Clock {
    pub seconds: BooleanValue,
    pub hour24: BooleanValue,
    text: String,
    lastDisplay: Option<(u16, u16, Option<u16>, bool)>,
}

impl Clock {
    pub fn new(settings: &mut Settings) -> Self {
        Self {
            seconds: settings.register("ClockSeconds", "Show seconds", BooleanValue::new(true)),
            hour24: settings.register("Clock24Hour", "24-hour clock", BooleanValue::new(true)),
            text: String::new(),
            lastDisplay: None,
        }
    }

    pub fn tick(&mut self, redraw: &mut bool) -> u32 {
        let seconds = self.seconds.get();
        let hour24 = self.hour24.get();
        let now = unsafe { GetLocalTime() };
        let mut wait = 1000 - now.wMilliseconds as u32;
        if !seconds {
            wait += 1000 * 59_u32.saturating_sub(now.wSecond as u32);
        }
        let display = (
            now.wHour,
            now.wMinute,
            seconds.then_some(now.wSecond),
            hour24,
        );
        if self.lastDisplay == Some(display) {
            return wait;
        }
        self.lastDisplay = Some(display);
        let hour = if hour24 {
            now.wHour
        } else {
            (now.wHour + 11) % 12 + 1
        };
        let mut text = format!("{hour:02}:{:02}", now.wMinute);
        if seconds {
            text.push_str(&format!(":{:02}", now.wSecond));
        }
        if !hour24 {
            text.push_str(if now.wHour < 12 { " AM" } else { " PM" });
        }
        if text != self.text {
            self.text = text;
            *redraw = true;
        }
        wait
    }

    pub fn draw(&self, d: &Drawing, x: f32) {
        let w = d.text(&self.text, 0., 0., 16., 0, 0.) + 32.;
        d.round(Rect::from_xywh(x, 18., w, 38.), 12., 0xd00c0d10);
        d.text(&self.text, x + w / 2., 37., 16., 0xfffafafd, 0.5);
    }
}
