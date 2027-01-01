use crate::modules::events::Listeners;
use crate::modules::{Category, Module, ModuleBase, ModuleLifecycle, ModulesManager, Render2D};
use skia_safe::Rect;
use std::cell::OnceCell;

const TOP: f32 = 18.;
const RIGHT_MARGIN: f32 = 12.;
const ROW_HEIGHT: f32 = 30.;
const FONT_SIZE: f32 = 22.;
const PADDING_X: f32 = 9.;
const BACKDROP: u32 = 0x8c000000;
const FOREGROUND: u32 = 0xffffffff;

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
        let (d, width) = (e.drawing, e.width);
        let rows = self.rows.get_or_init(|| {
            let mut rows: Vec<_> = Module::ALL
                .into_iter()
                .filter(|&id| id != Module::ArrayList)
                .map(|id| {
                    (
                        id,
                        d.text(modules[id].name, 0., 0., FONT_SIZE, 0, 0.) + PADDING_X * 2.,
                    )
                })
                .collect();
            rows.sort_by(|a, b| b.1.total_cmp(&a.1));
            rows
        });
        let mut y = TOP;
        for &(id, w) in rows {
            let module = &modules[id];
            if !module.is_enabled() {
                continue;
            }
            let bounds = Rect::from_xywh(width - w - RIGHT_MARGIN, y, w, ROW_HEIGHT);
            e.component(Module::ArrayList, id as usize, bounds, || {
                d.round(bounds, 2., BACKDROP);
                d.text(
                    module.name,
                    width - RIGHT_MARGIN - PADDING_X,
                    y + ROW_HEIGHT / 2.,
                    FONT_SIZE,
                    FOREGROUND,
                    1.,
                );
            });
            y += ROW_HEIGHT;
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
