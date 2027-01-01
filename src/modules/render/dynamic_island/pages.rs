use super::{DynamicIsLand, Lyrics, Page};
use crate::utility::{
    animation_utility::{Flip, spring_step},
    drawing_utility::{Drawing, blend, ink},
};
use skia_safe::{Contains, Point, Rect};
use std::time::Instant;

pub(super) const NOTICES: usize = 2;
pub(super) const EXPANDED_SCALE: f32 = 0.85;

struct Subpage {
    label: &'static str,
    width: f32,
    height: f32,
}

const PAGES: [Subpage; 3] = [
    Subpage {
        label: "音乐",
        width: 528.,
        height: 220.,
    },
    Subpage {
        label: "文件暂存区",
        width: 552.,
        height: 164.,
    },
    Subpage {
        label: "通知",
        width: 420.,
        height: 108.,
    },
];

pub(super) struct PanelSize {
    pub(super) turn: Flip<(usize, bool)>,
    target: [f32; 2],
    current: [f32; 2],
    velocity: [f32; 2],
    travel: [f32; 2],
    last: Option<Instant>,
}

impl Default for PanelSize {
    fn default() -> Self {
        Self {
            turn: Default::default(),
            target: [PAGES[0].width, PAGES[0].height],
            current: [PAGES[0].width, PAGES[0].height],
            velocity: [0.; 2],
            travel: [1.; 2],
            last: None,
        }
    }
}

impl PanelSize {
    pub(super) fn advance(&mut self, index: usize, extra: f32, now: Instant) -> bool {
        let page = &PAGES[index];
        let target = [page.width, page.height + extra];
        if self.last.is_none() && self.target == target {
            return false;
        }
        let elapsed = self
            .last
            .map_or(0., |last| now.saturating_duration_since(last).as_secs_f32());
        let mut moving = false;
        for (axis, goal) in target.into_iter().enumerate() {
            let offset = self.current[axis] - goal;
            if goal != self.target[axis] {
                self.travel[axis] = offset.abs().max(self.velocity[axis].abs() / 8.).max(1.);
            }
            let unit = self.travel[axis];
            let mut velocity = self.velocity[axis] / unit;
            if let Some(next) = spring_step(offset / unit, &mut velocity, 0., elapsed) {
                self.current[axis] = goal + next * unit;
                self.velocity[axis] = velocity * unit;
                moving = true;
            } else {
                self.current[axis] = goal;
                self.velocity[axis] = 0.;
            }
        }
        self.target = target;
        self.last = moving.then_some(now);
        moving
    }
}

fn arrows(face: Rect) -> [(isize, Point); 2] {
    [-1, 1].map(|direction| {
        let margin = (36. - (face.height() - 164.).max(0.) * 0.36).max(16.);
        let x = face.center_x() + direction as f32 * (face.width() * 0.5 - margin);
        (direction, Point::new(x, face.center_y()))
    })
}

impl DynamicIsLand {
    pub(super) fn select_hidden_page(&mut self, index: usize) {
        self.pages.settle(index);
        let size = [PAGES[index].width, PAGES[index].height];
        self.panel = PanelSize {
            current: size,
            target: size,
            ..Default::default()
        };
        self.panel.turn.visible = (index, false);
    }

    fn page_layout(&self, face: Rect) -> (Rect, f32) {
        let (index, queue) = self.panel.turn.visible;
        let page = &PAGES[index];
        let height = match index {
            0 if queue => 576.,
            NOTICES if self.inbox.list.index != 0 || self.inbox.list.position > 0. => {
                (face.height() / EXPANDED_SCALE).max(page.height)
            }
            _ => page.height,
        };
        let scale = (face.height() / height).min(face.width() / page.width);
        (Rect::from_wh(page.width, height), scale)
    }

    pub fn stage(&self, face: Rect) -> Rect {
        const EXTENT: (f32, f32) = {
            let mut width = 660_f32;
            let mut height = 576_f32 * 1.1 + 50.;
            let mut i = 0;
            while i < PAGES.len() {
                width = width.max(PAGES[i].width * 1.15 + 24.);
                height = height.max(PAGES[i].height * 1.1 + 50.);
                i += 1;
            }
            (width, height)
        };
        Rect::from_xywh(face.center_x() - EXTENT.0 * 0.5, 0., EXTENT.0, EXTENT.1)
    }

    pub(super) fn page_size(&self, page: Page) -> (f32, f32) {
        match page {
            Page::Music => (360., 46.),
            Page::Idle => (170., 36.),
            Page::Expanded => {
                let [w, h] = self.panel.current;
                let (_, queue) = self.panel.turn.blend((0, true));
                (
                    w * EXPANDED_SCALE,
                    (h + (576. - PAGES[0].height) * queue) * EXPANDED_SCALE,
                )
            }
        }
    }

    pub(super) fn select_page(&mut self, index: usize) {
        if self.flip.blend(Page::Expanded).1 == 0. {
            self.select_hidden_page(index);
        } else {
            self.pages.index = index;
        }
        self.manual = true;
        self.inbox.dismiss();
        self.inbox.list.index = 0;
        self.player.queueOpen = false;
    }

    pub fn scroll_horizontal(&mut self, delta: i32) -> bool {
        if (!self.manual && self.inbox.returnIndex.is_none()) || self.shelf.dragging {
            return false;
        }
        if self.pages.index == 0 && self.player.queueOpen {
            self.player.scroll.scroll(delta, self.player.scrollCount);
        } else {
            let index = self.pages.index;
            self.pages.scroll(delta, PAGES.len());
            if index != self.pages.index {
                self.select_page(self.pages.index);
            }
        }
        true
    }

    pub fn click_page(&mut self, face: Rect, point: Point, lyrics: &Lyrics) -> bool {
        if self.flip.visible != Page::Expanded || self.shelf.dragging {
            return false;
        }
        let index = self.pages.index;
        let (visible, queue) = self.panel.turn.visible;
        if visible == index && (index != 0 || queue == self.player.queueOpen) {
            let (local, scale) = self.page_layout(face);
            let mapped = (point - face.center()) * (1. / scale) + local.center();
            let handled = match index {
                0 => self.player.click(local, mapped, lyrics),
                1 => self.shelf.click(mapped),
                _ => local.with_inset((58., 0.)).contains(mapped) && self.toggle_notices(mapped.y),
            };
            if handled {
                self.dirty = true;
                return true;
            }
        }
        if queue || (index == 0 && self.player.queueOpen) {
            return false;
        }
        for (direction, center) in arrows(face) {
            if (point - center).length() <= 22. {
                self.pages.wheel = 0;
                let next = index.saturating_add_signed(direction).min(PAGES.len() - 1);
                if next != index {
                    self.select_page(next);
                }
                return true;
            }
        }
        false
    }

    pub(super) fn draw_pages(&self, d: &Drawing, face: Rect, lyrics: &Lyrics, accent: u32) {
        let position = self.pages.visual_position();
        let last = (PAGES.len() - 1) as f32;
        let canvas = d.canvas;
        let (index, queue) = self.panel.turn.visible;
        let (local, scale) = self.page_layout(face);
        canvas.save();
        canvas.translate(face.center());
        canvas.scale((scale, scale));
        canvas.translate((-local.center_x(), -local.center_y()));
        match index {
            0 => self.draw_player(d, local, lyrics, accent),
            1 => self.shelf.draw(d, PAGES[1].label, accent),
            _ => self.draw_inbox(d, local, accent),
        }
        canvas.restore();
        if queue {
            return;
        }
        for (direction, center) in arrows(face) {
            let side = direction as f32;
            let strength = if direction < 0 {
                position
            } else {
                last - position
            }
            .clamp(0., 1.);
            let color = blend(0x26ffffff, 0x99ffffff, strength);
            for dy in [-9., 9.] {
                d.line(
                    (center.x - side * 2., center.y + dy),
                    (center.x + side * 3., center.y),
                    2.,
                    color,
                );
            }
        }
        let y = face.bottom - 25. + 14. * (1. - position).max(0.) + 10. * (position - 1.).max(0.);
        let start = face.center_x() - last * 7.;
        for index in 0..PAGES.len() {
            canvas.draw_circle((start + index as f32 * 14., y), 2., &ink(0x45ffffff));
        }
        let x = start + position * 14.;
        d.line(
            (x - 4., y),
            (x + 4., y),
            4.,
            blend(0x99ffffff, accent, position.clamp(0., 1.)),
        );
    }
}
