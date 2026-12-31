use crate::modules::events::Listeners;
use crate::modules::{Category, ModuleBase, ModuleEvent, ModuleLifecycle};
mod cover;
mod inbox;
mod notifications;
mod spectrum;
#[cfg(test)]
mod tests;

use super::Lyrics;
use crate::common::value::BooleanValue;
use crate::utility::{
    animation_utility::{Direction, Flip, horizontal_face},
    drawing_utility::{Drawing, ink},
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
    Notice,
}

impl Page {
    fn size(self) -> (f32, f32) {
        match self {
            Self::Music => (360., 46.),
            Self::Idle => (170., 36.),
            Self::Notice => (448., 92.),
        }
    }
}

pub struct DynamicIsLand {
    pub(in crate::modules) base: ModuleBase,
    pub noti: BooleanValue,
    inbox: inbox::Inbox,
    pub dirty: bool,
    pub hovered: bool,
    pub pressed: bool,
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
            inbox: Default::default(),
            base,
            dirty: Default::default(),
            hovered: Default::default(),
            pressed: Default::default(),
            title: Default::default(),
            url: Default::default(),
            cover: Default::default(),
            levels: Default::default(),
            bars: Default::default(),
            flip: Default::default(),
            label: Default::default(),
        }
    }

    pub(super) fn showing_notifications(&self) -> bool {
        self.flip.visible == Page::Notice
    }

    pub fn tick(&mut self, lyrics: &Lyrics, now: Instant) -> bool {
        let playing = lyrics.playing();
        let base = if playing.is_some() {
            Page::Music
        } else {
            Page::Idle
        };
        let target = if self.noti.get() && self.inbox.update(now, self.hovered, &mut self.dirty) {
            Page::Notice
        } else {
            if !self.noti.get() && self.inbox.source.is_some() {
                self.inbox = Default::default();
                self.flip
                    .flip_to(base, now, Duration::ZERO, Direction::Left);
                self.dirty = true;
            }
            base
        };
        let (turn, ms) = match (self.flip.visible, target) {
            (_, Page::Notice) => (Direction::Right, 380),
            (Page::Notice, _) => (Direction::Left, 380),
            _ => (Direction::Left, 440),
        };
        let turning = self
            .flip
            .flip_to(target, now, Duration::from_millis(ms), turn);
        let previous = self.inbox.pager.position;
        let paging = self.inbox.pager.advance(self.inbox.index, now);
        let moving = turning || paging;
        self.dirty |= turning || previous != self.inbox.pager.position;
        let Some(track) = playing else {
            self.levels = None;
            return moving;
        };
        self.bars = *self
            .levels
            .get_or_insert_with(spectrum::start)
            .lock()
            .unwrap();
        if self
            .title
            .as_ref()
            .is_none_or(|title| !Arc::ptr_eq(title, &track.title))
            || self.url != track.cover
        {
            self.title = Some(track.title.clone());
            self.url = track.cover.clone();
            self.cover = cover::load(track.properties.clone(), self.url.clone());
        }
        moving
    }

    pub fn frame(&self, width: f32) -> (Rect, Matrix) {
        let (base, t) = self.flip.blend(Page::Notice);
        let (w, h) = base.size();
        let (expanded_width, expanded_height) = Page::Notice.size();
        let lift = 4. * t * (1. - t);
        let w = w + (expanded_width - w) * t + 12. * lift;
        let h = h + (expanded_height - h) * t + 5. * lift;
        let face = Rect::from_xywh((width - w) * 0.5, 30., w, h);
        let transform = if t > 0. {
            Matrix::translate((6. * lift, -lift))
        } else {
            self.flip.transform(face)
        };
        (face, transform)
    }

    fn draw(&self, d: &Drawing, bounds: Rect, lyrics: &Lyrics, accent: u32) {
        let (base, t) = self.flip.blend(Page::Notice);
        for i in (1..=self.depth()).rev() {
            let (rect, radius) = self.layer(bounds, i);
            d.round(rect, radius, if i == 1 { 0xff19191e } else { 0xff101014 });
        }
        let (_, radius) = self.layer(bounds, 0);
        let shade = |from: u32, to: u32| {
            let a = Color4f::from(from);
            let b = Color4f::from(to);
            let mix = |x: f32, y: f32| x + (y - x) * t;
            Color4f::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), 1.)
        };
        d.gradient(
            bounds,
            radius,
            true,
            &[shade(0xff101014, 0xff292930), shade(0xff08080a, 0xff1d1d23)],
        );
        if self.hovered && t < 1. {
            let alpha = if self.pressed { 34. } else { 14. };
            d.round(bounds, radius, (((1. - t) * alpha) as u32) << 24 | 0xffffff);
        }
        let canvas = d.canvas;
        if t == 0. {
            if base == Page::Music {
                self.draw_music(d, bounds, lyrics, accent);
            }
            return;
        }
        canvas.save();
        canvas.clip_rrect(RRect::new_rect_xy(bounds, radius, radius), None, true);
        if t == 1. {
            self.draw_inbox(d, bounds, accent);
            canvas.restore();
            return;
        }
        for (page, offset) in [(base, t), (Page::Notice, t - 1.)] {
            let opacity = (1. - offset * offset).powi(3);
            if page == Page::Idle || opacity < 1. / 255. {
                continue;
            }
            let (w, h) = page.size();
            let face = Rect::from_wh(w, h);
            let inset = (bounds.height() - h).max(0.) * 0.5;
            let panel = bounds.with_inset((0., inset));
            canvas.save_layer_alpha_f(bounds, opacity);
            canvas.concat(&horizontal_face(face, panel, offset));
            canvas.clip_rect(face, None, false);
            if page == Page::Notice {
                self.draw_inbox(d, face, accent);
            } else {
                self.draw_music(d, face, lyrics, accent);
            }
            canvas.restore();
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
                if m.island.tick(&m.lyrics, e.now) {
                    1
                } else {
                    u32::MAX
                }
            }),
            island: Some(|m, e| m.island.draw(e.drawing, e.bounds, &m.lyrics, e.accent)),
            ..Default::default()
        }
    }

    fn on_disable(&mut self) -> ModuleEvent {
        self.inbox = Default::default();
        self.dirty = false;
        self.hovered = false;
        self.pressed = false;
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
