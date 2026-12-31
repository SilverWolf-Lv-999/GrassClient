use crate::common::value::{BooleanValue, ModeValue, NumberValue};
use crate::modules::events::Listeners;
use crate::modules::render::spectrum;
use crate::modules::{Category, Module, ModuleBase, ModuleEvent, ModuleLifecycle, Render2D};
use crate::utility::time_utility::Clock;
use skia_safe::Rect;
use std::sync::{Arc, Mutex};

#[allow(non_snake_case)]
pub struct Watermark {
    pub(in crate::modules) base: ModuleBase,
    pub mode: ModeValue,
    pub clock: BooleanValue,
    pub seconds: BooleanValue,
    pub hour24: BooleanValue,
    pub size: NumberValue,
    levels: Option<Arc<Mutex<[f32; 7]>>>,
    stretch: f32,
    display: Clock,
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
            levels: None,
            stretch: 0.,
            display: Clock::default(),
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
        self.display
            .update(self.seconds.get(), self.hour24.get(), redraw)
    }

    fn draw(&self, e: &Render2D) {
        let d = e.drawing;
        if self.mode.get() == "icon" {
            let size = self.size.get();
            let top = (size * 0.875).max(18.);
            let bounds = Rect::new(18., top - size * self.stretch, 18. + size, top + size);
            e.component(Module::Watermark, 0, bounds, || {
                d.grass_icon(bounds);
            });
            return;
        }
        let bounds = Rect::from_xywh(18., 18., 130., 38.);
        e.component(Module::Watermark, 0, bounds, || {
            d.round(bounds, 12., 0xd00c0d10);
            d.text("Grass Client", 83., 37., 18., 0xffffffff, 0.5);
        });
        if self.clock.get() && !self.display.text.is_empty() {
            let w = d.text(&self.display.text, 0., 0., 16., 0, 0.) + 32.;
            let bounds = Rect::from_xywh(156., 18., w, 38.);
            e.component(Module::Watermark, 1, bounds, || {
                d.round(bounds, 12., 0xd00c0d10);
                d.text(&self.display.text, 156. + w / 2., 37., 16., 0xfffafafd, 0.5);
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
