use crate::modules::events::Listeners;
use crate::modules::{Category, Module, ModuleBase, ModuleLifecycle, ModulesManager, Render2D};
use skia_safe::Rect;
use std::cell::OnceCell;

pub struct ArrayList {
    pub(in crate::modules) base: ModuleBase,
    rows: OnceCell<Vec<(Module, f32)>>,
}

impl ArrayList {
    pub fn new() -> Self {
        let base = ModuleBase::new("ArrayList", Category::App, true, None);
        Self {
            base,
            rows: Default::default(),
        }
    }

    fn draw(&self, e: &Render2D, modules: &ModulesManager) {
        let (d, width, accent) = (e.drawing, e.width, e.accent);
        let rows = self.rows.get_or_init(|| {
            let mut rows: Vec<_> = Module::ALL
                .into_iter()
                .filter(|&id| id != Module::ArrayList)
                .map(|id| (id, d.text(modules[id].name, 0., 0., 15., 0, 0.) + 20.))
                .collect();
            rows.sort_by(|a, b| b.1.total_cmp(&a.1));
            rows
        });
        let mut y = 18.;
        for &(id, w) in rows {
            let module = &modules[id];
            if !module.is_enabled() {
                continue;
            }
            let bounds = Rect::from_xywh(width - w - 12., y, w, 28.);
            e.component(Module::ArrayList, id as usize, bounds, || {
                d.round(bounds, 0., accent & 0xc8ffffff);
                d.text(module.name, width - 22., y + 14., 15., 0xff19191c, 1.);
            });
            y += 28.;
        }
    }
}

impl ModuleLifecycle for ArrayList {
    fn listeners(&self) -> Listeners {
        Listeners {
            hud: Some(|m, e| m.arrayList.draw(e, m)),
            ..Default::default()
        }
    }
}
