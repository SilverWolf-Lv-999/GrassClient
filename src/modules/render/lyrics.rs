use crate::modules::{Category, ModuleBase, ModuleLifecycle};
use crate::modules::{
    Module, ModulesManager, Render2D,
    events::{ClientTick, Listeners},
};
mod catalog;
mod lines;
mod media;
mod source;
#[cfg(test)]
mod tests;

use crate::common::value::{BooleanValue, ColorValue, NumberValue};
use crate::utility::drawing_utility::ink;
pub(super) use lines::Sheet;
pub(super) use media::Command;
use skia_safe::{BlurStyle, MaskFilter, TextBlob};
pub(super) use source::LyricStatus;
use source::{Snapshot, Track};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};

pub struct Lyrics {
    pub(in crate::modules) base: ModuleBase,
    pub color: ColorValue,
    pub size: NumberValue,
    pub offset: NumberValue,
    pub translation: BooleanValue,
    pub glow: BooleanValue,
    shared: Option<Arc<Mutex<Snapshot>>>,
    pub(super) commands: Option<mpsc::Sender<Command>>,
    pub(super) queue: Arc<[catalog::Song]>,
    pub(super) track: Option<Track>,
    layout: RefCell<Option<Layout>>,
}

struct Layout {
    index: usize,
    words: Vec<(TextBlob, f32, usize, f32)>,
    rows: Vec<f32>,
    widest: f32,
    translation: Option<(TextBlob, f32)>,
}

pub(super) struct CurrentLine<'a> {
    pub index: usize,
    sheet: &'a lines::Sheet,
    pub line: &'a lines::Line,
    pub time: i64,
    pub end: i64,
}

impl Lyrics {
    pub fn new() -> Self {
        let mut base = ModuleBase::new("Lyrics", Category::Render, false, None);
        let settings = &mut base.settings;
        Self {
            color: settings.register("LyricsColor", "Color", ColorValue::new(0xfff1f7ff)),
            size: settings.register(
                "LyricsSize",
                "Text size",
                NumberValue::new(100., 50.0..=200., 5., "%"),
            ),
            offset: settings.register(
                "LyricsOffset",
                "Time offset",
                NumberValue::new(0., -10000.0..=10000., 50., " ms"),
            ),
            translation: settings.register(
                "LyricsTranslation",
                "Translation",
                BooleanValue::new(false),
            ),
            glow: settings.register("LyricsGlow", "Glow", BooleanValue::new(false)),
            shared: None,
            commands: None,
            queue: Arc::default(),
            track: None,
            layout: RefCell::default(),
            base,
        }
    }

    pub(super) fn sync_tracking(modules: &mut ModulesManager) {
        let active = modules.lyrics.is_enabled() || modules.island.is_enabled();
        modules.lyrics.set_tracking(active);
        modules
            .events
            .set_tick(Module::Lyrics, active.then_some(Self::on_tick));
    }

    fn on_tick(modules: &mut ModulesManager, event: &mut ClientTick) -> u32 {
        let mut changed = false;
        let island = modules.island.is_enabled();
        let queue = modules.lyrics.queue.as_ptr();
        let id = modules.lyrics.track.as_ref().map(|t| t.id);
        let wait = modules.lyrics.tick(&mut changed, island);
        *event.redraw |= changed && modules.lyrics.is_enabled();
        let list_changed = queue != modules.lyrics.queue.as_ptr()
            || id != modules.lyrics.track.as_ref().map(|t| t.id);
        modules.island.dirty |= changed && island && modules.island.showing_music(list_changed);
        wait
    }

    fn set_tracking(&mut self, enabled: bool) {
        if enabled == self.shared.is_some() {
            return;
        }
        self.track = None;
        self.queue = Arc::default();
        self.commands = None;
        self.layout.take();
        self.shared = enabled.then(|| {
            let target = Arc::new(Mutex::new(Snapshot::default()));
            let (tx, rx) = mpsc::channel();
            self.commands = Some(tx);
            if !cfg!(test) {
                source::start(Arc::downgrade(&target), rx)
            }
            target
        });
    }

    fn tick(&mut self, redraw: &mut bool, island: bool) -> u32 {
        let Some(shared) = &self.shared else {
            return u32::MAX;
        };
        let snapshot = shared.lock().unwrap();
        if island && !Arc::ptr_eq(&self.queue, &snapshot.queue) {
            self.queue = snapshot.queue.clone();
            *redraw = true;
        }
        let next = snapshot.track.clone().filter(|track| {
            island || !track.sheet.timed.is_empty() || !track.sheet.original.is_empty()
        });
        drop(snapshot);
        let playing = next.as_ref().is_some_and(|track| track.playing);
        match (&self.track, &next) {
            (Some(old), Some(new)) if Arc::ptr_eq(&old.sheet, &new.sheet) => {
                *redraw |= playing
                    || old.playing != new.playing
                    || old.position != new.position
                    || old.status != new.status
                    || old.repeat != new.repeat
                    || old.id != new.id
                    || old.duration != new.duration;
            }
            (None, None) => {}
            _ => {
                self.layout.take();
                *redraw = true
            }
        }
        self.track = next;
        if playing { 16 } else { 100 }
    }

    pub(super) fn playing(&self) -> Option<&Track> {
        self.track.as_ref().filter(|track| track.playing)
    }

    pub(super) fn current_line(&self) -> Option<CurrentLine<'_>> {
        let track = self.track.as_ref()?;
        let time = track.time(Instant::now()) + self.offset.get() as i64;
        if time < 0 || (track.duration > 0 && time >= track.duration) {
            return None;
        }
        let sheet = &track.sheet;
        let timed = !sheet.timed.is_empty();
        let lines = sheet.lines();
        let index = lines::current(lines, time)?;
        let line = &lines[index];
        let mut end = line.end + if timed { 350 } else { 0 };
        if let Some(next) = lines.get(index + 1) {
            end = end.min(next.start)
        }
        if track.duration > 0 {
            end = end.min(track.duration)
        }
        (time < end && !line.words.is_empty()).then_some(CurrentLine {
            index,
            sheet,
            line,
            time,
            end,
        })
    }

    fn draw(&self, e: &Render2D) {
        let (d, width, height) = (e.drawing, e.width, e.height);
        let color = self.color.get();
        let opacity = (color >> 24) as f32 / 255.;
        if opacity == 0. {
            return;
        }
        let Some(CurrentLine {
            index,
            sheet,
            line,
            time,
            end,
        }) = self.current_line()
        else {
            return;
        };
        let timed = !sheet.timed.is_empty();

        let mut cache = self.layout.borrow_mut();
        if cache.as_ref().is_none_or(|layout| layout.index != index) {
            let mut rows = vec![0.];
            let mut words = Vec::with_capacity(line.words.len());
            let mut widest = 1_f32;
            for word in &line.words {
                let Some((blob, w)) = d.fonts.text_blob(&word.text, 36.) else {
                    return;
                };
                let w = w * 0.25;
                let last = rows[rows.len() - 1];
                if last > 0. && last + w > 104. {
                    rows.push(0.)
                }
                let row = rows.len() - 1;
                words.push((blob, w, row, rows[row] + w * 0.5));
                rows[row] += w;
                widest = widest.max(rows[row]);
            }
            let translation = sheet
                .translation(line)
                .and_then(|s| d.fonts.text_blob(s, 36.));
            *cache = Some(Layout {
                index,
                words,
                rows,
                widest,
                translation,
            });
        }
        let layout = cache.as_ref().unwrap();
        let block = layout.rows.len() as f32 * 13.;
        let scale = (height * self.size.get() / 22000.)
            .min(width * 0.44 / layout.widest)
            .min(height * 0.44 / block);
        let (x, y) = [(0.71, 0.38), (0.29, 0.38), (0.50, 0.66)][index % 3];
        let fade = ((end - time) as f32 / (280_f32.min((end - line.start) as f32 * 0.25))).min(1.);
        let rgb = color & 0xffffff;
        let halo = if self.glow.get() {
            MaskFilter::blur(BlurStyle::Normal, 5.5, true)
        } else {
            None
        };
        let canvas = d.canvas;
        let paint = |blob: &TextBlob, w: f32, alpha: f32| {
            let alpha = alpha * opacity;
            if let Some(filter) = &halo {
                let mut glow = ink(((alpha * 0.92) as u32) << 24 | rgb);
                glow.set_mask_filter(filter.clone());
                canvas.draw_text_blob(blob, (-w * 0.5, 12.), &glow);
            }
            canvas.draw_text_blob(
                blob,
                (-w * 0.5 + 1.5, 13.5),
                &ink(((alpha * 0.65) as u32) << 24),
            );
            canvas.draw_text_blob(blob, (-w * 0.5, 12.), &ink((alpha as u32) << 24 | rgb));
        };
        canvas.save();
        canvas.translate((x * width, y * height - block * scale * 0.5));
        canvas.scale((scale, scale));
        let translation = layout
            .translation
            .as_ref()
            .filter(|_| self.translation.get() && fade > 0.025)
            .map(|(blob, w)| (blob, *w, 0.16_f32.min(width * 0.48 / (scale * w))));
        let half = layout
            .widest
            .max(translation.map_or(0., |(_, w, small)| w * small))
            * 0.5;
        let bottom = block + translation.map_or(0., |(_, _, small)| 1. + 40. * small);
        e.component(
            Module::Lyrics,
            0,
            skia_safe::Rect::new(-half, 0., half, bottom),
            || {
                let single = line.words.len() == 1;
                for (word, (blob, w, row, center)) in line.words.iter().zip(&layout.words) {
                    let age = (time - word.start) as f32;
                    if age < 0. {
                        break;
                    }
                    let duration = word.duration as f32;
                    let progress = (age / (duration * 0.48).clamp(45., 115.)).min(1.);
                    let accent = if timed {
                        (duration / 900.).min(1.)
                    } else {
                        (duration / 850.).min(0.45)
                    };
                    let tail = (1. - (age - duration).max(0.) / 300.).max(0.);
                    let pop = 0.75
                        + 0.25 * progress
                        + (0.22 + accent * 0.17) * (std::f32::consts::PI * progress).sin()
                        + accent * tail * progress * if single { 0.8 } else { 0.08 };
                    let alpha =
                        255. * fade * (0.68 + progress * 1.2).min(1.) * (0.78 + 0.22 * tail);
                    if alpha < 4. {
                        continue;
                    }
                    let stretch = if single {
                        pop
                    } else {
                        pop.min(1. + 3. / w.max(1.))
                    };
                    canvas.save();
                    canvas.translate((
                        center - layout.rows[*row] * 0.5,
                        *row as f32 * 13. + 4. + 3. * (1. - progress) - accent * tail,
                    ));
                    canvas.scale((stretch * 0.25, pop * 0.25));
                    paint(blob, w * 4., alpha);
                    canvas.restore();
                }
                if let Some((blob, w, small)) = translation {
                    canvas.translate((0., block + 1. + 16. * small));
                    canvas.scale((small, small));
                    paint(blob, w, 200. * fade);
                }
            },
        );
        canvas.restore();
    }
}

impl ModuleLifecycle for Lyrics {
    fn listeners(&self) -> Listeners {
        Listeners {
            state_changed: Some(Self::sync_tracking),
            hud: Some(|m, e| m.lyrics.draw(e)),
            ..Default::default()
        }
    }
}
