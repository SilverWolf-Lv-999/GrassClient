use super::{Drawing, Lyrics, MusicPage, Rect, ink, time};

impl MusicPage {
    pub(super) fn draw_queue(&self, d: &Drawing, lyrics: &Lyrics, accent: u32) {
        let canvas = d.canvas;
        for dy in [-8., 8.] {
            d.line((43., 43. + dy), (35., 43.), 2.5, 0xffeeeeff);
        }
        d.text("播放列表", 72., 43., 20., 0xffffffff, 0.);
        d.text(
            &format!("{} 首", lyrics.queue.len()),
            492.,
            43.,
            14.,
            0xffa4a4b0,
            1.,
        );
        d.line((34., 76.), (494., 76.), 1., 0x28ffffff);
        if lyrics.queue.is_empty() {
            d.text("暂无歌曲", 264., 288., 16., 0xff9999a4, 0.5);
            return;
        }
        let current = lyrics.track.as_ref().map(|t| t.id);
        let position = self.scroll.visual_position();
        canvas.save();
        canvas.clip_rect(Rect::from_xywh(18., 85., 492., 459.), None, true);
        for (i, song) in lyrics
            .queue
            .iter()
            .enumerate()
            .skip(position.floor() as usize)
            .take(10)
        {
            let y = 110.5 + (i as f32 - position) * 51.;
            let selected = Some(song.id) == current;
            let color = if selected { accent } else { 0xffeeeef4 };
            if selected {
                d.round(
                    Rect::from_xywh(22., y - 24., 484., 48.),
                    14.,
                    (accent & 0xffffff) | 0x18_000000,
                );
                for (j, h) in [4., 8., 5.].into_iter().enumerate() {
                    let x = 40. + j as f32 * 5.;
                    d.line((x, y - h), (x, y + h), 2.5, accent);
                }
            } else {
                d.text(&(i + 1).to_string(), 45., y, 12., 0xff92929f, 0.5);
            }
            for (text, offset, size, tint) in [
                (&song.title, -3., 15., color),
                (&song.artist, 15., 12., 0xff9b9ba7),
            ] {
                if let (Some(blob), _) = d.fonts.fit_line(text, size, 359., true) {
                    canvas.draw_text_blob(blob, (72., y + offset), &ink(tint));
                }
            }
            d.text(&time(song.duration), 490., y, 13., 0xffb0b0ba, 1.);
        }
        canvas.restore();
        if self.scrollCount > 1 {
            let height = (459. * 9. / lyrics.queue.len() as f32).max(24.);
            let y = 85. + (459. - height) * self.scroll.position / (self.scrollCount - 1) as f32;
            d.round(Rect::from_xywh(514., y, 3., height), 1.5, 0x63ffffff);
        }
    }
}
