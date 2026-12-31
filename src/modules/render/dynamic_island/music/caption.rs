use super::{Drawing, Lyrics, MusicPage, Rect, ink};
use crate::modules::render::lyrics::LyricStatus;
use skia_safe::TextBlob;
use std::time::Instant;

pub(super) struct Row {
    blob: TextBlob,
    width: f32,
    edges: Vec<f32>,
}

pub(super) struct Subtitle {
    title: TextBlob,
    artist: Option<TextBlob>,
    info: Option<TextBlob>,
}

impl MusicPage {
    pub(super) fn draw_caption(&self, d: &Drawing, lyrics: &Lyrics, face: Rect) {
        let Some(track) = &lyrics.track else {
            d.text("暂无播放", face.left, 39., 22., 0xfffaf8f8, 0.);
            d.text("网易云音乐", face.left, 71., 17., 0xb3ffffff, 0.);
            return;
        };
        let canvas = d.canvas;
        let lines = self.sheet.as_ref().map_or(&[][..], |sheet| sheet.lines());
        let mut subtitle = self.subtitle.borrow_mut();
        if subtitle.is_none() {
            let info = if track.artist.is_empty() {
                track.title.to_string()
            } else {
                format!("{} - {}", track.title, track.artist)
            };
            let Some(title) = d.fonts.fit_line(&track.title, 22., face.width(), true).0 else {
                return;
            };
            *subtitle = Some(Subtitle {
                title,
                artist: d.fonts.fit_line(&track.artist, 16., face.width(), true).0,
                info: d.fonts.fit_line(&info, 17., face.width(), true).0,
            });
        }
        let subtitle = subtitle.as_ref().unwrap();
        if lines.is_empty() {
            canvas.draw_text_blob(&subtitle.title, (face.left, 46.), &ink(0xfffaf8f8));
            let status = match track.status {
                LyricStatus::Loading => "歌词加载中…",
                LyricStatus::Retrying => "歌词加载失败，将重试",
                LyricStatus::Missing => "暂无歌词",
                LyricStatus::Ready => "",
            };
            let w = d.text(status, face.right, 70., 14., 0x99ffffff, 1.);
            if let Some(blob) = &subtitle.artist {
                canvas.save();
                canvas.clip_rect(
                    Rect {
                        right: face.right - w - 12.,
                        ..face
                    },
                    None,
                    true,
                );
                canvas.draw_text_blob(blob, (face.left, 75.), &ink(0xcaffffff));
                canvas.restore();
            }
            return;
        }
        if let Some(blob) = &subtitle.info {
            canvas.draw_text_blob(blob, (face.left, 76.), &ink(0xbffff7f1));
        }
        let time = track.time(Instant::now()) + lyrics.offset.get() as i64;
        let position = self.line.visual_position();
        let mut cache = self.rows.borrow_mut();
        if cache.len() > 6 {
            cache.retain(|&i, _| i.abs_diff(self.line.index) <= 2);
        }
        canvas.save();
        canvas.clip_rect(
            Rect {
                top: 17.,
                bottom: 58.,
                ..face
            },
            None,
            true,
        );
        for index in (position.floor() as usize)..=(position.ceil() as usize).min(lines.len() - 1) {
            let line = &lines[index];
            let delta = index as f32 - position;
            let opacity = (1. - delta.abs()).clamp(0., 1.);
            if opacity <= 0. || line.text.is_empty() {
                continue;
            }
            let row = cache.entry(index).or_insert_with(|| {
                let (blob, width) = d.fonts.styled_blob(&line.text, 22., true).unwrap();
                let mut x = 0.;
                let edges = line
                    .words
                    .iter()
                    .map(|word| {
                        x += d
                            .fonts
                            .styled_blob(&word.text, 22., true)
                            .map_or(0., |(_, w)| w);
                        x
                    })
                    .collect();
                Row { blob, width, edges }
            });
            let word = line.words.partition_point(|w| w.start <= time);
            let edge = if word == 0 {
                0.
            } else {
                let current = &line.words[word - 1];
                let start = if word == 1 { 0. } else { row.edges[word - 2] };
                let fraction =
                    ((time - current.start) as f32 / current.duration.max(1) as f32).clamp(0., 1.);
                start + (row.edges[word - 1] - start) * fraction
            };
            let scale = (face.width() / row.width).clamp(0.84, 1.) * (0.94 + opacity * 0.06);
            let scroll = (edge * scale - face.width() * 0.58)
                .clamp(0., (row.width * scale - face.width()).max(0.));
            let x = face.left - scroll;
            let y = 46. + 36. * delta;
            canvas.save();
            canvas.translate((x, y));
            canvas.scale((scale, scale));
            canvas.draw_text_blob(
                &row.blob,
                (0., 0.),
                &ink(((opacity * 150.) as u32) << 24 | 0xfff4ed),
            );
            if edge > 0. {
                canvas.clip_rect(Rect::from_xywh(-2., -30., edge + 2., 42.), None, true);
                canvas.draw_text_blob(
                    &row.blob,
                    (0., 0.),
                    &ink(((opacity * 255.) as u32) << 24 | 0xffcf8d),
                );
            }
            canvas.restore();
        }
        canvas.restore();
    }
}
