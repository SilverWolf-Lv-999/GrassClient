mod crosshair;
mod dynamic_island;
mod hide_render;
mod keystrokes;
mod lyrics;
mod mouse;
mod notifcation;

pub use crosshair::Crosshair;
pub(super) use dynamic_island::{DynamicIsLand, spectrum};
pub(crate) use hide_render::HideRender;
pub(super) use keystrokes::Keystrokes;
pub use lyrics::Lyrics;
pub(super) use mouse::Mouse;
pub use notifcation::Notifcation;

use crate::common::value::{NumberValue, Settings};

pub struct InputStyle {
    pub scale: NumberValue,
    pub opacity: NumberValue,
}

impl InputStyle {
    pub fn new() -> Self {
        Self {
            scale: NumberValue::new(100., 60.0..=150., 1., "%"),
            opacity: NumberValue::new(65., 0.0..=100., 1., "%"),
        }
    }

    fn draw(&self, event: &crate::modules::Render2D, draw: impl FnOnce(u32)) {
        let scale = self.scale.get() / 100.;
        let base = ((self.opacity.get() * 2.55).round() as u32) << 24 | 0x0c0d10;
        let canvas = event.drawing.canvas;
        canvas.save();
        canvas.translate((18., event.height - 18.));
        canvas.scale((scale, scale));
        draw(base);
        canvas.restore();
    }

    pub fn register(&self, settings: &mut Settings) {
        settings.register("InputScale", "Keyboard and mouse scale", self.scale.clone());
        settings.register("InputOpacity", "Background opacity", self.opacity.clone());
    }
}
