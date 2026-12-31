use crate::modules::{
    Category, Module, ModuleBase, ModuleEvent, ModuleLifecycle, Render2D, events::Listeners,
};
use skia_safe::{Contains, Point, Rect};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Instant,
};
use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};

struct Region {
    bounds: Rect,
    hovered: bool,
    progress: f32,
    updated: Instant,
}

pub struct HideRender {
    pub(in crate::modules) base: ModuleBase,
    cursor: Option<Point>,
    animating: Cell<bool>,
    regions: RefCell<HashMap<(Module, usize), Region>>,
}

impl HideRender {
    pub fn new() -> Self {
        Self {
            base: ModuleBase::new("HideRender", Category::Render, false, None),
            cursor: None,
            animating: Cell::new(false),
            regions: Default::default(),
        }
    }

    pub(in crate::modules) fn finish(&self, now: Instant) {
        self.regions
            .borrow_mut()
            .retain(|_, region| region.updated == now);
    }
}

impl ModuleLifecycle for HideRender {
    fn listeners(&self) -> Listeners {
        Listeners {
            tick: Some(|m, e| {
                let hide = &mut m.hideRender;
                let mut pos = POINT::default();
                let cursor = unsafe { GetCursorPos(&mut pos) }
                    .ok()
                    .map(|_| Point::new(pos.x as f32, pos.y as f32));
                let moved = cursor != hide.cursor;
                hide.cursor = cursor;
                *e.redraw |=
                    hide.animating.replace(false)
                        || (moved
                            && hide.regions.get_mut().values().any(|r| {
                                r.hovered != cursor.is_some_and(|p| r.bounds.contains(p))
                            }));
                16
            }),
            ..Default::default()
        }
    }

    fn on_disable(&mut self) -> ModuleEvent {
        self.regions.get_mut().clear();
        self.animating.set(false);
        self.cursor = None;
        ModuleEvent::RedrawHud
    }
}

impl Render2D<'_> {
    pub(in crate::modules) fn component(
        &self,
        id: Module,
        part: usize,
        bounds: Rect,
        draw: impl FnOnce(),
    ) {
        if !self.hide.is_enabled() {
            return draw();
        }
        let canvas = self.drawing.canvas;
        let screen = canvas.local_to_device_as_3x3().map_rect(bounds).0;
        let hovered = self.hide.cursor.is_some_and(|p| screen.contains(p));
        let progress = {
            let mut regions = self.hide.regions.borrow_mut();
            let region = regions.entry((id, part)).or_insert(Region {
                bounds: screen,
                hovered,
                progress: 0.,
                updated: self.now,
            });
            let step = self.now.duration_since(region.updated).as_secs_f32() / 0.16;
            region.progress =
                (region.progress + if region.hovered { step } else { -step }).clamp(0., 1.);
            region.updated = self.now;
            region.bounds = screen;
            region.hovered = hovered;
            region.progress
        };
        if progress != hovered as u8 as f32 {
            self.hide.animating.set(true);
        }
        if progress == 0. {
            return draw();
        }
        let alpha = 1. - 0.7 * progress * progress * (3. - 2. * progress);
        canvas.save_layer_alpha_f(bounds.with_outset((4., 4.)), alpha);
        draw();
        canvas.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        modules::ModulesManager,
        utility::drawing_utility::{Drawing, Fonts},
    };
    use std::time::Duration;

    #[test]
    fn hover_fades_only_the_target_at_device_scale() {
        let mut modules = ModulesManager::default();
        modules.set_enabled(Module::Mouse, true);
        modules.set_enabled(Module::HideRender, true);
        let fonts = Fonts::load().unwrap();
        let mut surface = skia_safe::surfaces::raster_n32_premul((800, 480)).unwrap();
        surface.canvas().scale((2., 2.));
        let start = Instant::now();
        let mut frame = |m: &mut ModulesManager, ms, cursor| {
            m.hideRender.cursor = cursor;
            let canvas = surface.canvas();
            canvas.clear(skia_safe::Color::TRANSPARENT);
            m.post_render(Render2D {
                drawing: &Drawing {
                    canvas,
                    fonts: &fonts,
                },
                width: 400.,
                height: 240.,
                accent: 0xffffffff,
                hide: &m.hideRender,
                now: start + Duration::from_millis(ms),
            });
            let pixels = surface.peek_pixels().unwrap();
            [60, 198].map(|x| pixels.get_color((x, 420)).a())
        };
        let cursor = Some(Point::new(60., 420.));
        let [full, right] = frame(&mut modules, 0, cursor);
        assert!(full > 0 && full == right);
        let [mid, other] = frame(&mut modules, 80, cursor);
        assert!(mid < full && mid > full / 2 && other == right);
        let [low, other] = frame(&mut modules, 160, cursor);
        assert!((low as f32 - full as f32 * 0.3).abs() < 1. && other == right);
        assert_eq!(frame(&mut modules, 200, None), [low, right]);
        assert_eq!(frame(&mut modules, 280, None), [mid, right]);
        assert_eq!(frame(&mut modules, 360, None), [full, right]);
        modules.set_enabled(Module::HideRender, false);
        assert!(modules.hideRender.regions.borrow().is_empty());
        assert_eq!(frame(&mut modules, 600, cursor), [full, right]);
    }
}
