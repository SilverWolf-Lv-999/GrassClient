use crate::modules::events::Listeners;
use crate::modules::{Category, ModuleBase, ModuleLifecycle};
use crate::utility::{drawing_utility::Drawing, input_utility::poll_keys};
use skia_safe::Rect;

pub struct Mouse {
    pub(in crate::modules) base: ModuleBase,
    buttons: [bool; 2],
}

impl Mouse {
    pub fn new(input: &super::InputStyle) -> Self {
        let mut base = ModuleBase::new("Mouse", Category::Render, false, None);
        input.register(&mut base.settings);
        Self {
            base,
            buttons: Default::default(),
        }
    }

    fn tick(&mut self) -> bool {
        poll_keys(&mut self.buttons, [1, 2])
    }

    fn draw(&self, d: &Drawing, base: u32, accent: u32) {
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

impl ModuleLifecycle for Mouse {
    fn listeners(&self) -> Listeners {
        Listeners {
            tick: Some(|m, e| {
                *e.redraw |= m.mouse.tick();
                16
            }),
            hud: Some(|m, e| {
                m.input
                    .draw(e, |base| m.mouse.draw(e.drawing, base, e.accent))
            }),
            ..Default::default()
        }
    }
}
