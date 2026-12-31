use super::{DynamicIsLand, Lyrics};
use crate::{
    modules::render::lyrics::{Command, Sheet},
    utility::{
        animation_utility::Pager,
        drawing_utility::{Drawing, blend, ink, load_icon},
    },
};
use skia_safe::{BlurStyle, Color4f, FilterMode, Image, MaskFilter, Path, Point, RRect, Rect};
use std::{
    cell::{OnceCell, RefCell},
    collections::HashMap,
    sync::Arc,
    time::Instant,
};

mod caption;
mod playlist;

#[derive(Default)]
#[allow(non_snake_case)]
pub(super) struct MusicPage {
    icons: OnceCell<[Path; 6]>,
    pub queueOpen: bool,
    pub scroll: Pager,
    pub scrollCount: usize,
    pub line: Pager,
    pub backdrop: Option<Image>,
    active: Option<usize>,
    sheet: Option<Arc<Sheet>>,
    rows: RefCell<HashMap<usize, caption::Row>>,
    subtitle: RefCell<Option<caption::Subtitle>>,
}

fn time(ms: i64) -> String {
    let seconds = ms.max(0) / 1000;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn controls(face: Rect) -> (Rect, [Point; 5]) {
    let bar = Rect::from_xywh(face.left + 92., 107., face.width() - 184., 6.);
    let buttons =
        std::array::from_fn(|i| Point::new(face.center_x() + (i as f32 - 2.) * 100., 166.));
    (bar, buttons)
}

impl MusicPage {
    pub fn sync(&mut self, lyrics: &Lyrics) -> bool {
        self.scrollCount = lyrics.queue.len().saturating_sub(9) + 1;
        if self.scroll.index >= self.scrollCount
            || self.scroll.position > (self.scrollCount - 1) as f32
        {
            self.scroll.settle(self.scrollCount - 1);
        }
        if self.queueOpen {
            return false;
        }
        let Some(track) = &lyrics.track else {
            self.sheet = None;
            self.subtitle.take();
            self.active = None;
            return false;
        };
        let active = lyrics.current_line().map(|line| line.index);
        let changed = active != self.active;
        self.active = active;
        let lines = track.sheet.lines();
        let target = active.unwrap_or_else(|| {
            let now = track.time(Instant::now()) + lyrics.offset.get() as i64;
            lines.partition_point(|l| l.start <= now).saturating_sub(1)
        });
        if self
            .sheet
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, &track.sheet))
        {
            self.sheet = Some(track.sheet.clone());
            self.rows.get_mut().clear();
            self.subtitle.take();
            self.line.settle(target);
        } else if self.line.index.abs_diff(target) > 2 {
            self.line.settle(target);
        } else {
            self.line.index = target;
        }
        changed
    }

    pub fn click(&mut self, face: Rect, point: Point, lyrics: &Lyrics) -> bool {
        if self.queueOpen {
            if (point - Point::new(39., 43.)).length() < 24. {
                self.queueOpen = false;
            } else {
                return false;
            }
            return true;
        }
        let (bar, buttons) = controls(face);
        let command = if (point.y - bar.center_y()).abs() <= 13.
            && (bar.left - 6. ..=bar.right + 6.).contains(&point.x)
        {
            let duration = lyrics.track.as_ref().map_or(0, |t| t.duration);
            if duration <= 0 {
                return true;
            }
            let progress = ((point.x - bar.left) / bar.width()).clamp(0., 1.);
            Command::Seek((progress * duration as f32).round() as i64)
        } else {
            match buttons
                .iter()
                .enumerate()
                .position(|(i, &p)| (point - p).length() <= if i == 2 { 32. } else { 24. })
            {
                Some(0) => Command::Repeat,
                Some(1) => Command::Previous,
                Some(2) => Command::Toggle,
                Some(3) => Command::Next,
                Some(4) => {
                    self.queueOpen = true;
                    let first = lyrics
                        .track
                        .as_ref()
                        .and_then(|t| lyrics.queue.iter().position(|s| s.id == t.id))
                        .unwrap_or(0)
                        .saturating_sub(4);
                    self.scroll
                        .settle(first.min(lyrics.queue.len().saturating_sub(9)));
                    self.scroll.wheel = 0;
                    return true;
                }
                _ => return false,
            }
        };
        if let Some(tx) = &lyrics.commands {
            let _ = tx.send(command);
        }
        true
    }
}

impl DynamicIsLand {
    pub(super) fn draw_player(&self, d: &Drawing, face: Rect, lyrics: &Lyrics, accent: u32) {
        if self.panel.turn.visible.1 {
            self.player.draw_queue(d, lyrics, accent);
        } else {
            self.draw_track(d, face, lyrics, accent);
        }
    }

    fn draw_track(&self, d: &Drawing, face: Rect, lyrics: &Lyrics, accent: u32) {
        let canvas = d.canvas;
        let icons = self.player.icons.get_or_init(|| {
            [
                include_str!("../../../../assets/icons/music.path"),
                include_str!("../../../../assets/icons/previous.path"),
                include_str!("../../../../assets/icons/play.path"),
                include_str!("../../../../assets/icons/pause.path"),
                include_str!("../../../../assets/icons/next.path"),
                include_str!("../../../../assets/icons/queue.path"),
            ]
            .map(load_icon)
        });
        let track = lyrics.track.as_ref();
        let (bar, buttons) = controls(face);
        let art = Rect::from_xywh(32., 21., 66., 66.);
        if let Some(image) = self.cover.get().filter(|_| track.is_some()) {
            canvas.save();
            canvas.clip_rrect(RRect::new_rect_xy(art, 15., 15.), None, true);
            canvas.draw_image_rect_with_sampling_options(
                image,
                None,
                art,
                FilterMode::Linear,
                &ink(0xffffffff),
            );
            canvas.restore();
        } else {
            d.round(art, 15., 0x18ffffff);
            d.symbol(&icons[0], art.center_x(), art.center_y(), 36., 0xaaffffff);
        }
        let badge = Rect::from_xywh(face.right - 73., 24., 40., 40.);
        d.gradient(
            badge,
            11.,
            true,
            &[Color4f::from(0xffff354cu32), Color4f::from(0xffdb0127u32)],
        );
        d.symbol(
            &icons[0],
            badge.center_x(),
            badge.center_y(),
            24.,
            0xffffffff,
        );
        self.player.draw_caption(
            d,
            lyrics,
            Rect::from_xywh(115., 21., badge.left - 133., 66.),
        );

        let duration = track.map_or(0, |t| t.duration.max(0));
        let elapsed = track.map_or(0, |t| t.time(Instant::now()).max(0));
        let elapsed = if duration > 0 {
            elapsed.min(duration)
        } else {
            elapsed
        };
        let progress = if duration > 0 {
            elapsed as f32 / duration as f32
        } else {
            0.
        };
        let x = bar.left + progress * bar.width();
        d.round(bar, 3., 0x36ffffff);
        if progress > 0. {
            d.gradient(
                Rect { right: x, ..bar },
                3.,
                false,
                &[Color4f::from(0xffa7b7ceu32), Color4f::from(0xfffcfaffu32)],
            );
            let mut glow = ink(0xbafff7f7);
            glow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 5., true));
            canvas.draw_oval(
                Rect::from_xywh(x - 18., bar.center_y() - 4., 32., 8.),
                &glow,
            );
            d.line(
                (x - 7., bar.center_y()),
                (x - 2., bar.center_y()),
                5.5,
                0xffffffff,
            );
        }
        d.text(
            &time(elapsed),
            bar.left - 12.,
            bar.center_y() - 1.,
            16.,
            0xcafff9f6,
            1.,
        );
        d.text(
            &time(duration),
            bar.right + 12.,
            bar.center_y() - 1.,
            16.,
            0xcafff9f6,
            0.,
        );
        let playing = track.is_some_and(|t| t.playing);
        let repeat = track.is_some_and(|t| t.repeat);
        let color = if track.is_some() {
            0xffffffff
        } else {
            0x70ffffff
        };
        canvas.draw_circle(buttons[2], 32., &ink(0x28ffffff));
        for (index, icon, size) in [
            (1, 1, 22.),
            (2, if playing { 3 } else { 2 }, 22.),
            (3, 4, 22.),
            (4, 5, 22.),
        ] {
            let p = buttons[index];
            d.symbol(
                &icons[icon],
                p.x + if icon == 2 { 1.5 } else { 0. },
                p.y,
                size,
                if index == 4 { 0xeaffffff } else { color },
            );
        }
        let p = buttons[0];
        let tint = blend(0xffffcf8f, accent, 0.16);
        d.icon(
            "\u{e8ed}",
            p.x,
            p.y,
            24.,
            if repeat { tint } else { 0x99ffffff },
        );
        if repeat {
            canvas.draw_circle((p.x, p.y + 18.), 2., &ink(tint));
        }
    }
}
