use crate::modules::events::Listeners;
use crate::modules::{Category, ModuleBase, ModuleLifecycle};
use crate::utility::{drawing_utility::Drawing, input_utility::poll_keys};
use skia_safe::Rect;

pub struct Keystrokes {
    pub(in crate::modules) base: ModuleBase,
    keys: [bool; 4],
}

impl Keystrokes {
    pub fn new(input: &super::InputStyle) -> Self {
        let mut base = ModuleBase::new("Keystrokes", Category::Render, false, None);
        input.register(&mut base.settings);
        Self {
            base,
            keys: Default::default(),
        }
    }

    fn tick(&mut self) -> bool {
        poll_keys(&mut self.keys, [87, 65, 83, 68])
    }

    fn draw(&self, d: &Drawing, mouse: bool, base: u32, accent: u32) {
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

impl ModuleLifecycle for Keystrokes {
    fn listeners(&self) -> Listeners {
        Listeners {
            tick: Some(|m, e| {
                *e.redraw |= m.keystrokes.tick();
                16
            }),
            hud: Some(|m, e| {
                m.input.draw(e, |base| {
                    m.keystrokes
                        .draw(e.drawing, m.mouse.is_enabled(), base, e.accent)
                })
            }),
            ..Default::default()
        }
    }
}
