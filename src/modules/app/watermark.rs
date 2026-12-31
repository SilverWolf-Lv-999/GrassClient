use crate::common::value::{BooleanValue, ModeValue, NumberValue};
use crate::modules::events::Listeners;
use crate::modules::{Category, ModuleBase, ModuleLifecycle};
use crate::utility::drawing_utility::Drawing;
use skia_safe::{Data, FilterMode, Image, Paint, Rect};
use std::cell::OnceCell;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[allow(non_snake_case)]
pub struct Watermark {
    pub(in crate::modules) base: ModuleBase,
    pub mode: ModeValue,
    pub clock: BooleanValue,
    pub seconds: BooleanValue,
    pub hour24: BooleanValue,
    pub size: NumberValue,
    icon: OnceCell<Image>,
    text: String,
    lastDisplay: Option<(u16, u16, Option<u16>, bool)>,
}

impl Watermark {
    pub fn new() -> Self {
        let mut base = ModuleBase::new("Watermark", Category::App, true, None);
        let settings = &mut base.settings;
        let mode = settings.register("WatermarkMode", "Mode", ModeValue::new(&["text", "icon"]));
        let text = {
            let mode = mode.clone();
            move || mode.get() == "text"
        };
        let clock = settings.register_if(
            "WatermarkClock",
            "Clock",
            BooleanValue::new(true),
            text.clone(),
        );
        let show_clock = {
            let clock = clock.clone();
            move || text() && clock.get()
        };
        Self {
            seconds: settings.register_if(
                "ClockSeconds",
                "Show seconds",
                BooleanValue::new(true),
                show_clock.clone(),
            ),
            hour24: settings.register_if(
                "Clock24Hour",
                "24-hour clock",
                BooleanValue::new(true),
                show_clock,
            ),
            size: settings.register_if(
                "WatermarkSize",
                "Size",
                NumberValue::new(48., 16.0..=256., 1., " px"),
                {
                    let mode = mode.clone();
                    move || mode.get() == "icon"
                },
            ),
            mode,
            clock,
            icon: OnceCell::new(),
            text: String::new(),
            lastDisplay: None,
            base,
        }
    }

    fn tick(&mut self, redraw: &mut bool) -> u32 {
        if self.mode.get() != "text" || !self.clock.get() {
            return u32::MAX;
        }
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

    fn draw(&self, d: &Drawing) {
        if self.mode.get() == "icon" {
            let icon = self.icon.get_or_init(|| {
                Image::from_encoded(Data::new_copy(include_bytes!("../../../assets/grass.ico")))
                    .expect("Invalid embedded grass.ico")
            });
            let size = self.size.get();
            d.canvas.draw_image_rect_with_sampling_options(
                icon,
                None,
                Rect::from_xywh(18., 18., size, size),
                FilterMode::Linear,
                &Paint::default(),
            );
            return;
        }
        d.round(Rect::from_xywh(18., 18., 130., 38.), 12., 0xd00c0d10);
        d.text("Grass Client", 83., 37., 18., 0xffffffff, 0.5);
        if self.clock.get() && !self.text.is_empty() {
            let w = d.text(&self.text, 0., 0., 16., 0, 0.) + 32.;
            d.round(Rect::from_xywh(156., 18., w, 38.), 12., 0xd00c0d10);
            d.text(&self.text, 156. + w / 2., 37., 16., 0xfffafafd, 0.5);
        }
    }
}

impl ModuleLifecycle for Watermark {
    fn listeners(&self) -> Listeners {
        Listeners {
            tick: Some(|m, e| m.watermark.tick(e.redraw)),
            hud: Some(|m, e| m.watermark.draw(e.drawing)),
            ..Default::default()
        }
    }
}
