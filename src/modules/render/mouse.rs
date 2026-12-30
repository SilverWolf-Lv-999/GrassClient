use crate::utility::{drawing_utility::Drawing, input_utility::poll_keys};
use skia_safe::Rect;

#[derive(Default)]
pub struct Mouse {
    buttons: [bool; 2],
}

impl Mouse {
    pub fn tick(&mut self) -> bool {
        poll_keys(&mut self.buttons, [1, 2])
    }

    pub fn draw(&self, d: &Drawing, base: u32, accent: u32) {
        for (i, label) in ["LMB", "RMB"].into_iter().enumerate() {
            d.key(
                label,
                Rect::from_xywh(i as f32 * 69., -36., 65., 36.),
                self.buttons[i],
                base,
                accent,
            );
        }
    }
}
