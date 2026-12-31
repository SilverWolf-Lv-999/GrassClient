use crate::common::value::{BooleanValue, ModeValue, NumberValue};
use crate::modules::events::Listeners;
use crate::modules::render::spectrum;
use crate::modules::{Category, Module, ModuleBase, ModuleEvent, ModuleLifecycle, Render2D};
use skia_safe::{Data, FilterMode, Image, Paint, Rect};
use std::cell::OnceCell;
use std::sync::{Arc, Mutex};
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
    levels: Option<Arc<Mutex<[f32; 7]>>>,
    stretch: f32,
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
            levels: None,
            stretch: 0.,
            text: String::new(),
            lastDisplay: None,
            base,
        }
    }

    fn tick(&mut self, redraw: &mut bool) -> u32 {
        if self.mode.get() == "icon" {
            let [bass, low, lower_mid, mid, upper_mid, high, treble] = *self
                .levels
                .get_or_insert_with(spectrum::start)
                .lock()
                .unwrap();
            let energy = bass * 0.38
                + low * 0.26
                + lower_mid * 0.13
                + mid * 0.09
                + upper_mid * 0.06
                + high * 0.05
                + treble * 0.03;
            let stretch = ((energy * 1.25).min(0.875) * 512.).round() / 512.;
            if self.stretch != stretch {
                self.stretch = stretch;
                *redraw = true;
            }
            return if stretch == 0. { 50 } else { 16 };
        }
        self.levels = None;
        self.stretch = 0.;
        if !self.clock.get() {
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

    fn draw(&self, e: &Render2D) {
        let d = e.drawing;
        if self.mode.get() == "icon" {
            let icon = self.icon.get_or_init(|| {
                Image::from_encoded(Data::new_copy(include_bytes!("../../../assets/grass.ico")))
                    .expect("Invalid embedded grass.ico")
            });
            let size = self.size.get();
            let top = (size * 0.875).max(18.);
            let bounds = Rect::new(18., top - size * self.stretch, 18. + size, top + size);
            e.component(Module::Watermark, 0, bounds, || {
                d.canvas.draw_image_rect_with_sampling_options(
                    icon,
                    None,
                    bounds,
                    FilterMode::Linear,
                    &Paint::default(),
                );
            });
            return;
        }
        let bounds = Rect::from_xywh(18., 18., 130., 38.);
        e.component(Module::Watermark, 0, bounds, || {
            d.round(bounds, 12., 0xd00c0d10);
            d.text("Grass Client", 83., 37., 18., 0xffffffff, 0.5);
        });
        if self.clock.get() && !self.text.is_empty() {
            let w = d.text(&self.text, 0., 0., 16., 0, 0.) + 32.;
            let bounds = Rect::from_xywh(156., 18., w, 38.);
            e.component(Module::Watermark, 1, bounds, || {
                d.round(bounds, 12., 0xd00c0d10);
                d.text(&self.text, 156. + w / 2., 37., 16., 0xfffafafd, 0.5);
            });
        }
    }
}

impl ModuleLifecycle for Watermark {
    fn on_disable(&mut self) -> ModuleEvent {
        self.levels = None;
        self.stretch = 0.;
        ModuleEvent::RedrawHud
    }

    fn listeners(&self) -> Listeners {
        Listeners {
            tick: Some(|m, e| m.watermark.tick(e.redraw)),
            hud: Some(|m, e| m.watermark.draw(e)),
            ..Default::default()
        }
    }
}

#[test]
fn icon_follows_frequency_and_returns_to_rest() {
    let mut watermark = Watermark::new();
    watermark.mode.set("icon");
    let levels = Arc::new(Mutex::new([0.; 7]));
    watermark.levels = Some(levels.clone());
    let mut redraw = false;
    levels.lock().unwrap()[6] = 1.;
    assert_eq!(watermark.tick(&mut redraw), 16);
    let treble = watermark.stretch;
    assert!(redraw && treble > 0.);
    *levels.lock().unwrap() = [1., 0., 0., 0., 0., 0., 0.];
    watermark.tick(&mut redraw);
    assert!(watermark.stretch > treble);
    *levels.lock().unwrap() = [0.3; 7];
    watermark.tick(&mut redraw);
    assert_eq!(watermark.stretch * 48., 18.);
    *levels.lock().unwrap() = [1.; 7];
    watermark.tick(&mut redraw);
    assert_eq!(watermark.stretch * 48., 42.);
    *levels.lock().unwrap() = [0.; 7];
    redraw = false;
    assert_eq!(watermark.tick(&mut redraw), 50);
    assert!(redraw && watermark.stretch == 0.);
    redraw = false;
    watermark.tick(&mut redraw);
    assert!(!redraw);
}
