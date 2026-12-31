use crate::modules::events::Listeners;
use crate::modules::{Category, ModuleBase, ModuleEvent, ModuleLifecycle};
mod cover;
mod inbox;
mod music;
mod notifications;
mod pages;
mod prompts;
mod shelf;
pub(in crate::modules) mod spectrum;
#[cfg(test)]
mod tests;

use super::Lyrics;
use crate::common::value::BooleanValue;
use crate::utility::{
    animation_utility::{Direction, Flip, Pager},
    drawing_utility::{Drawing, ink},
    time_utility::Clock,
};
use skia_safe::{Color4f, FilterMode, Image, Matrix, RRect, Rect, TextBlob};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

struct Caption {
    text: String,
    blob: TextBlob,
    width: f32,
    progress: f32,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
enum Page {
    #[default]
    Idle,
    Music,
    Expanded,
}

#[allow(non_snake_case)]
pub struct DynamicIsLand {
    pub(in crate::modules) base: ModuleBase,
    pub noti: BooleanValue,
    clock: Clock,
    inbox: inbox::Inbox,
    pages: Pager,
    panel: pages::PanelSize,
    player: music::MusicPage,
    shelf: shelf::Shelf,
    pub bubbles: prompts::Bubbles,
    pub dirty: bool,
    pub hovered: bool,
    pub pressed: bool,
    manual: bool,
    expandedUntil: Option<Instant>,
    title: Option<Arc<str>>,
    url: Option<Arc<str>>,
    cover: Arc<OnceLock<Image>>,
    levels: Option<Arc<Mutex<[f32; 7]>>>,
    bars: [f32; 7],
    flip: Flip<Page>,
    label: RefCell<Option<Caption>>,
}

impl DynamicIsLand {
    pub fn new() -> Self {
        let mut base = ModuleBase::new("DynamicIsLand", Category::Render, false, None);
        Self {
            noti: base
                .settings
                .register("DynamicIsLandNoti", "noti", BooleanValue::new(false)),
            clock: Clock::default(),
            inbox: Default::default(),
            pages: Default::default(),
            panel: Default::default(),
            player: Default::default(),
            shelf: Default::default(),
            base,
            bubbles: Default::default(),
            dirty: Default::default(),
            hovered: Default::default(),
            pressed: Default::default(),
            manual: false,
            expandedUntil: None,
            title: Default::default(),
            url: Default::default(),
            cover: Default::default(),
            levels: Default::default(),
            bars: Default::default(),
            flip: Default::default(),
            label: Default::default(),
        }
    }

    pub(super) fn showing_music(&self, list_changed: bool) -> bool {
        self.flip.visible == Page::Music
            || (self.flip.visible == Page::Expanded
                && self.panel.turn.visible.0 == 0
                && (list_changed || !self.panel.turn.visible.1))
    }

    pub fn pointer(&mut self, hovered: bool, pressed: bool) {
        self.dirty |= (self.hovered, self.pressed) != (hovered, pressed);
        if hovered
            && !self.hovered
            && !self.manual
            && !self.shelf.dragging
            && self.inbox.until.is_none()
            && !self.inbox.hovering
        {
            self.select_page(0);
        }
        self.hovered = hovered;
        self.pressed = pressed;
        if hovered {
            self.expandedUntil = None;
        } else {
            self.pages.wheel = 0;
            self.player.scroll.wheel = 0;
            self.shelf.scroll.wheel = 0;
            self.inbox.pager.wheel = 0;
            self.inbox.listScroll.wheel = 0;
        }
    }

    pub fn tick(&mut self, lyrics: &Lyrics, now: Instant) -> bool {
        if self.hovered || self.shelf.dragging {
            self.expandedUntil = None;
        } else if self.manual {
            let deadline = self
                .expandedUntil
                .get_or_insert_with(|| now + Duration::from_millis(1500));
            if now >= *deadline {
                self.manual = false;
                self.expandedUntil = None;
            }
        }
        let playing = lyrics.playing();
        let preview = self.update_inbox(now);
        let expanded = self.manual || preview;
        let target = if expanded {
            Page::Expanded
        } else if playing.is_some() {
            Page::Music
        } else {
            Page::Idle
        };
        let duration = if self.inbox.returnIndex.is_some() {
            380
        } else {
            420
        };
        let (turn, ms) = match (self.flip.visible, target) {
            (_, Page::Expanded) => (Direction::Right, duration),
            (Page::Expanded, _) => (Direction::Left, duration),
            _ => (Direction::Left, 440),
        };
        let turning = self
            .flip
            .flip_to(target, now, Duration::from_millis(ms), turn);
        if target != Page::Expanded {
            self.pages.wheel = 0;
        }
        let mut moving = turning;
        moving |= self.bubbles.advance(
            !expanded && self.flip.visible != Page::Expanded,
            now,
            &mut self.dirty,
        );
        self.dirty |= turning;
        if !expanded && self.flip.blend(Page::Expanded).1 == 0. {
            self.player.queueOpen = false;
            self.inbox.list.settle(0);
            self.inbox.listScroll.settle(0);
            if let Some(index) = self.inbox.returnIndex.take() {
                self.select_hidden_page(index);
            }
        }
        if (expanded || self.flip.blend(Page::Expanded).1 > 0.)
            && (self.pages.index == 0 || self.pages.position < 1.)
        {
            self.dirty |= self.player.sync(lyrics);
        }
        self.shelf.hover.index = if self.hovered && !self.shelf.dragging {
            1 + usize::from(self.pressed)
        } else {
            0
        };
        if self.flip.blend(Page::Expanded).1 == 0.
            || (self.pages.index != 1 && (self.pages.position - 1.).abs() >= 1.)
        {
            self.shelf.hover.settle(self.shelf.hover.index);
        }
        for pager in [
            &mut self.inbox.pager,
            &mut self.inbox.list,
            &mut self.inbox.listScroll,
            &mut self.pages,
            &mut self.player.scroll,
            &mut self.player.line,
            &mut self.shelf.scroll,
            &mut self.shelf.hover,
            &mut self.shelf.highlight,
        ] {
            let previous = pager.visual_position();
            moving |= pager.advance(now);
            self.dirty |= previous != pager.visual_position();
        }
        let extra = if self.pages.index == pages::NOTICES {
            self.inbox.extra_height()
        } else {
            0.
        };
        let panel = (
            self.pages.index,
            self.pages.index == 0 && self.player.queueOpen,
        );
        let duration = if self.flip.visible == Page::Expanded {
            Duration::from_millis(300)
        } else {
            Duration::ZERO
        };
        let turning = self.panel.turn.turn_to(panel, now, duration);
        moving |= turning;
        self.dirty |= turning;
        moving |= self.panel.advance(self.pages.index, extra, now);
        if self.flip.visible == Page::Expanded && self.pages.index == 1 {
            self.dirty |= self.shelf.update_icons();
        }
        if playing.is_none() {
            self.levels = None;
        } else {
            self.bars = *self
                .levels
                .get_or_insert_with(spectrum::start)
                .lock()
                .unwrap();
        }
        let Some(track) = &lyrics.track else {
            return moving;
        };
        if self
            .title
            .as_ref()
            .is_none_or(|title| !Arc::ptr_eq(title, &track.title))
            || self.url != track.cover
        {
            self.title = Some(track.title.clone());
            self.url = track.cover.clone();
            self.cover = cover::load(track.properties.clone(), self.url.clone());
            self.player.backdrop = None;
        }
        if self.player.backdrop.is_none()
            && let Some(image) = self.cover.get()
        {
            self.player.backdrop = Some(cover::backdrop(image).unwrap_or_else(|| image.clone()));
            self.dirty |= self.showing_music(true);
        }
        moving
    }

    pub fn frame(&self, width: f32) -> (Rect, Matrix) {
        let (base, t) = self.flip.blend(Page::Expanded);
        let (w, h) = self.page_size(base);
        let (expanded_width, expanded_height) = self.page_size(Page::Expanded);
        let lift = 4. * t * (1. - t);
        let w = w + (expanded_width - w) * t + 12. * lift;
        let h = h + (expanded_height - h) * t + 5. * lift;
        let face = Rect::from_xywh((width - w) * 0.5, 30., w, h);
        let mut transform = if t > 0. {
            self.flip.panel_transform(face)
        } else {
            self.flip.transform(face)
        };
        if self.flip.visible == Page::Expanded {
            transform.pre_concat(&self.panel.turn.panel_transform(face));
        }
        transform.post_translate((-self.bubbles.width(face) * 0.5, 0.));
        (face, transform)
    }

    fn draw(&self, d: &Drawing, bounds: Rect, lyrics: &Lyrics, accent: u32) {
        let (_, t) = self.flip.blend(Page::Expanded);
        let notice = self.notice_weight();
        for i in (1..=self.depth()).rev() {
            let (rect, radius) = self.layer(bounds, i);
            d.round(rect, radius, if i == 1 { 0xff19191e } else { 0xff101014 });
        }
        let (_, radius) = self.layer(bounds, 0);
        let shade = |from: u32, to: u32| {
            let a = Color4f::from(from);
            let b = Color4f::from(to);
            let mix = |x: f32, y: f32| x + (y - x) * notice;
            Color4f::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), 1.)
        };
        d.gradient(
            bounds,
            radius,
            true,
            &[shade(0xff101014, 0xff292930), shade(0xff08080a, 0xff1d1d23)],
        );
        let shelf = t * self.panel.turn.blend((1, false)).1;
        let tint = (t - notice - shelf).max(0.);
        if tint > 0. && lyrics.track.is_some() {
            let canvas = d.canvas;
            canvas.save();
            canvas.clip_rrect(RRect::new_rect_xy(bounds, radius, radius), None, true);
            if let Some(image) = &self.player.backdrop {
                canvas.draw_image_rect_with_sampling_options(
                    image,
                    None,
                    bounds,
                    FilterMode::Linear,
                    &ink(((tint * 118.) as u32) << 24 | 0xffffff),
                );
            }
            let shade = |color| {
                let mut c = Color4f::from(color);
                c.a *= tint;
                c
            };
            d.gradient(
                bounds,
                0.,
                true,
                &[shade(0xb80f0703u32), shade(0x801d0c04), shade(0xa43e2115)],
            );
            canvas.restore();
        }
        let highlight = self.shelf.highlight.visual_position().max(0.);
        let glow = shelf * (16. * highlight + 9. * (highlight - 1.).max(0.));
        if glow > 0. {
            d.round(
                bounds,
                radius,
                (glow.round() as u32) << 24 | (accent & 0xffffff),
            );
        }
        let hover = self.shelf.hover.visual_position().max(0.);
        let alpha = if self.hovered {
            if self.pressed { 34. } else { 14. }
        } else {
            0.
        };
        let alpha = (1. - notice - shelf).max(0.) * alpha * (1. - tint * 0.9)
            + shelf * (14. * hover + 6. * (hover - 1.).max(0.));
        if alpha > 0. {
            d.round(bounds, radius, (alpha.round() as u32) << 24 | 0xffffff);
        }
        let canvas = d.canvas;
        canvas.save();
        canvas.clip_rrect(RRect::new_rect_xy(bounds, radius, radius), None, true);
        match self.flip.visible {
            Page::Idle => {
                let cy = bounds.center_y();
                d.grass_icon(Rect::from_xywh(bounds.left + 13., cy - 8., 14., 14.));
                d.text("Grass Client", bounds.left + 33., cy, 13.5, 0xfff6f6fa, 0.);
                d.text(
                    &self.clock.text,
                    bounds.right - 13.,
                    cy,
                    13.5,
                    0xffd3d3db,
                    1.,
                );
            }
            Page::Music => {
                let (w, h) = self.page_size(Page::Music);
                self.draw_music(
                    d,
                    Rect::from_xywh(
                        bounds.center_x() - w * 0.5,
                        bounds.center_y() - h * 0.5,
                        w,
                        h,
                    ),
                    lyrics,
                    accent,
                );
            }
            Page::Expanded => self.draw_pages(d, bounds, lyrics, accent),
        }
        canvas.restore();
    }

    fn draw_music(&self, d: &Drawing, bounds: Rect, lyrics: &Lyrics, accent: u32) {
        let cy = bounds.center_y();
        let art = Rect::from_xywh(bounds.left + 7., cy - 16., 32., 32.);
        let canvas = d.canvas;
        if let Some(image) = self.cover.get() {
            canvas.save();
            canvas.clip_rrect(RRect::new_rect_xy(art, 10., 10.), None, true);
            canvas.draw_image_rect_with_sampling_options(
                image,
                None,
                art,
                FilterMode::Linear,
                &ink(0xffffffff),
            );
            canvas.restore();
        } else {
            d.round(art, 10., 0xff28282f);
            d.icon("\u{e8d6}", art.center_x(), cy, 16., accent);
        }

        for (i, level) in self.bars.into_iter().enumerate() {
            let x = bounds.right - 40. + i as f32 * 4.5;
            let half = level * 10.;
            d.line((x, cy - half), (x, cy + half), 2.7, accent);
        }

        let mut cache = self.label.borrow_mut();
        if let Some(track) = lyrics.playing() {
            let current = lyrics.current_line();
            let text = current
                .as_ref()
                .map_or(track.title.as_ref(), |c| c.line.text.as_str());
            if cache.as_ref().is_none_or(|label| label.text != text) {
                *cache = d.fonts.text_blob(text, 15.).map(|(blob, width)| Caption {
                    text: text.to_owned(),
                    blob,
                    width,
                    progress: 0.,
                });
            }
            if let Some(label) = cache.as_mut() {
                label.progress = current.as_ref().map_or(0., |c| {
                    (c.time - c.line.start) as f32 / (c.end - c.line.start) as f32
                });
            }
        }
        let Some(label) = cache.as_ref() else {
            return;
        };
        let space = bounds.width() - 102.;
        canvas.save();
        canvas.clip_rect(
            Rect::from_xywh(bounds.center_x() - space * 0.5, cy - 15., space, 30.),
            None,
            false,
        );
        let mut x = bounds.center_x() - label.width * 0.5;
        if label.width > space {
            x += (label.width - space) * (0.5 - ((label.progress - 0.12) / 0.76).clamp(0., 1.));
        }
        canvas.draw_text_blob(&label.blob, (x, cy + 5.), &ink(0xfff6f6fa));
        canvas.restore();
    }
}

impl ModuleLifecycle for DynamicIsLand {
    fn listeners(&self) -> Listeners {
        Listeners {
            state_changed: Some(Lyrics::sync_tracking),
            tick: Some(|m, e| {
                let moving = m.island.tick(&m.lyrics, e.now);
                let wait = if m.island.flip.visible == Page::Idle {
                    m.island.clock.update(false, true, &mut m.island.dirty)
                } else {
                    u32::MAX
                };
                if moving {
                    1
                } else if let Some(deadline) = m
                    .island
                    .expandedUntil
                    .into_iter()
                    .chain(m.island.inbox.until)
                    .min()
                {
                    wait.min(deadline.saturating_duration_since(e.now).as_millis().max(1) as u32)
                } else {
                    wait
                }
            }),
            island: Some(|m, e| m.island.draw(e.drawing, e.bounds, &m.lyrics, e.accent)),
            ..Default::default()
        }
    }

    fn on_disable(&mut self) -> ModuleEvent {
        self.inbox = Default::default();
        self.pages = Default::default();
        self.panel = Default::default();
        self.player = Default::default();
        self.shelf = Default::default();
        self.bubbles = Default::default();
        self.dirty = false;
        self.hovered = false;
        self.pressed = false;
        self.manual = false;
        self.expandedUntil = None;
        self.title = None;
        self.url = None;
        self.cover = Default::default();
        self.levels = None;
        self.bars = Default::default();
        self.flip = Default::default();
        self.label.take();
        ModuleEvent::RedrawHud
    }
}
