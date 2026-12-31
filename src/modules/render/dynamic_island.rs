use crate::modules::events::Listeners;
use crate::modules::{Category, ModuleBase, ModuleEvent, ModuleLifecycle};
mod cover;
mod spectrum;

use super::Lyrics;
use crate::utility::{
    animation_utility::Flip,
    drawing_utility::{Drawing, ink},
};
use skia_safe::{FilterMode, Image, Matrix, RRect, Rect, TextBlob};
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

pub struct DynamicIsLand {
    pub(in crate::modules) base: ModuleBase,
    pub dirty: bool,
    pub hovered: bool,
    pub pressed: bool,
    title: Option<Arc<str>>,
    url: Option<Arc<str>>,
    cover: Arc<OnceLock<Image>>,
    levels: Option<Arc<Mutex<[f32; 7]>>>,
    bars: [f32; 7],
    flip: Flip<bool>,
    label: RefCell<Option<Caption>>,
}

impl DynamicIsLand {
    pub fn new() -> Self {
        let base = ModuleBase::new("DynamicIsLand", Category::Render, false, None);
        Self {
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

    pub fn tick(&mut self, lyrics: &Lyrics, now: Instant) -> bool {
        let playing = lyrics.playing();
        let moving = self
            .flip
            .flip_to(playing.is_some(), now, Duration::from_millis(440));
        self.dirty |= moving;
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
        let (w, h) = if self.flip.visible {
            (360., 46.)
        } else {
            (170., 36.)
        };
        let face = Rect::from_xywh((width - w) * 0.5, 30., w, h);
        (face, self.flip.transform(face))
    }

    fn draw(&self, d: &Drawing, bounds: Rect, lyrics: &Lyrics, accent: u32) {
        let radius = bounds.height() * 0.5;
        d.gradient(
            bounds,
            radius,
            true,
            &[0xff101014.into(), 0xff08080a.into()],
        );
        if self.hovered {
            d.round(
                bounds,
                radius,
                if self.pressed { 0x22ffffff } else { 0x0effffff },
            );
        }
        if !self.flip.visible {
            return;
        }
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
                    8
                } else {
                    u32::MAX
                }
            }),
            island: Some(|m, e| m.island.draw(e.drawing, e.bounds, &m.lyrics, e.accent)),
            ..Default::default()
        }
    }

    fn on_disable(&mut self) -> ModuleEvent {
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
