use crate::utility::{drawing_utility::Drawing, input_utility::poll_keys};
use skia_safe::Rect;

#[derive(Default)]
pub struct Keystrokes {
    keys: [bool; 4],
}

impl Keystrokes {
    pub fn tick(&mut self) -> bool {
        poll_keys(&mut self.keys, [87, 65, 83, 68])
    }

    pub fn draw(&self, d: &Drawing, mouse: bool, base: u32, accent: u32) {
        let dy = if mouse { 40. } else { 0. };
        for (i, label) in ["W", "A", "S", "D"].into_iter().enumerate() {
            let (x, y) = if i == 0 {
                (46., -88.)
            } else {
                ((i - 1) as f32 * 46., -42.)
            };
            d.key(
                label,
                Rect::from_xywh(x, y - dy, 42., 42.),
                self.keys[i],
                base,
                accent,
            );
        }
    }
}
