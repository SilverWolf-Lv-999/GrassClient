use super::{DynamicIsLand, Entry, LINE_HEIGHT, Lines, ListLayout, ROW_HEIGHT, VIEW_HEIGHT};
use crate::utility::drawing_utility::{Drawing, Fonts, blend, ink};
use skia_safe::{FilterMode, Rect};

impl Entry {
    fn lines(&self, fonts: &Fonts) -> &Lines {
        self.lines.get_or_init(|| {
            let (title, _) = fonts.fit_line(&self.card.title, 17., 194., true);
            let mut body = Vec::new();
            let mut remaining = self.card.body.as_str();
            let mut truncated = None;
            while !remaining.is_empty() {
                let (line, rest) = fonts.fit_line(remaining, 14., 242., false);
                if rest.len() >= remaining.len() {
                    break;
                }
                if body.len() == 1 && !rest.is_empty() {
                    truncated = fonts.fit_line(remaining, 14., 242., true).0;
                }
                body.extend(line);
                remaining = rest;
            }
            Lines {
                title,
                truncated,
                body,
            }
        })
    }
}

impl DynamicIsLand {
    pub(in super::super) fn draw_inbox(&self, d: &Drawing, face: Rect, accent: u32) {
        let inbox = &self.inbox;
        let canvas = d.canvas;
        if inbox.cards.is_empty() {
            d.icon("\u{ea8f}", 82., 43., 34., accent);
            let (title, hint) = match inbox.ready {
                _ if !self.noti.get() => ("通知未开启", "在 DynamicIsLand 中开启 noti"),
                Some(true) => ("暂无通知", "新消息会显示在这里"),
                Some(false) => ("无法读取通知", "请检查 Windows 通知访问权限"),
                None => ("通知", "正在连接 Windows 通知…"),
            };
            d.text(title, 118., 32., 17., 0xfffafaff, 0.);
            d.text(hint, 118., 57., 14., 0xffb6b6c3, 0.);
            return;
        }
        let layout = inbox.layout.get_or_init(|| {
            let mut rows = vec![0.];
            let mut stops = vec![0.];
            let mut top = 0.;
            for entry in &inbox.cards {
                let extra = entry.lines(d.fonts).body.len().saturating_sub(2);
                top += ROW_HEIGHT + LINE_HEIGHT * extra as f32;
                rows.push(top);
                let bottom = top - VIEW_HEIGHT;
                let start = *stops.last().unwrap();
                if bottom > start {
                    let count = ((bottom - start) / ROW_HEIGHT).round().max(1.) as usize;
                    for step in 1..=count {
                        stops.push(start + (bottom - start) * step as f32 / count as f32);
                    }
                }
            }
            ListLayout { rows, stops }
        });
        let rows = &layout.rows;
        let list = inbox.list.position;
        let pager = &inbox.pager;
        let viewport = Rect::new(54., 5., face.right - 54., face.bottom - 27.);
        canvas.save();
        canvas.clip_rect(viewport, None, true);
        if list < 0.5 {
            let preview = Rect::new(54., 5., face.right - 54., 81.);
            for index in pager.position.floor() as usize..=pager.position.ceil() as usize {
                let distance = (index as f32 - pager.position).abs();
                let alpha = (1. - 2. * list).max(0.) * (1. - distance * distance);
                if alpha < 1. {
                    canvas.save_layer_alpha_f(preview, alpha);
                } else {
                    canvas.save();
                }
                canvas.concat(&pager.transform(preview, index));
                inbox.cards[index].draw(d, accent, false);
                canvas.restore();
            }
        }
        if list > 0.3 {
            if list < 1. {
                canvas.save_layer_alpha_f(viewport, (list - 0.3) / 0.7);
            }
            d.text("通知中心", 60., 25., 17., 0xfffafaff, 0.);
            d.text(
                &format!("共 {} 条", inbox.cards.len()),
                face.right - 60.,
                25.,
                13.,
                0xffb6b6c3,
                1.,
            );
            let height = (face.bottom - 70.).min(VIEW_HEIGHT);
            let offset = layout.offset(inbox.listScroll.visual_position());
            let first = rows.partition_point(|&top| top <= offset).saturating_sub(1);
            canvas.save();
            canvas.clip_rect(
                Rect::from_xywh(54., 38., face.width() - 108., height),
                None,
                true,
            );
            for (index, entry) in inbox.cards.iter().enumerate().skip(first) {
                let top = rows[index] - offset;
                if top >= height {
                    break;
                }
                canvas.save();
                canvas.translate((0., 38. + top));
                if index > 0 {
                    d.line((118., 0.), (360., 0.), 1., 0x20ffffff);
                }
                entry.draw(d, accent, true);
                canvas.restore();
            }
            if inbox.height() > VIEW_HEIGHT {
                let size = (VIEW_HEIGHT * VIEW_HEIGHT / inbox.height()).max(18.);
                let y = offset * (VIEW_HEIGHT - size) / (inbox.height() - VIEW_HEIGHT);
                d.round(
                    Rect::from_xywh(face.right - 56., 38. + y, 2., size),
                    1.,
                    0x66ffffff,
                );
            }
            canvas.restore();
            if list < 1. {
                canvas.restore();
            }
        }
        canvas.restore();
        let y = face.bottom - 16.;
        if list < 1. {
            d.text(
                &format!(
                    "{} / {}",
                    pager.position.round() as usize + 1,
                    inbox.cards.len()
                ),
                62.,
                y,
                12.,
                blend(0xffb6b6c3, 0x00b6b6c3, list),
                0.,
            );
        }
        d.text(
            if list > 0.5 { "收起" } else { "展开" },
            face.right - 78.,
            y,
            12.,
            0xffd0d0da,
            1.,
        );
        let rise = 2. * (1. - 2. * inbox.list.visual_position());
        for dx in [-4., 4.] {
            d.line(
                (face.right - 67. + dx, y - rise),
                (face.right - 67., y + rise),
                1.5,
                0xffd0d0da,
            );
        }
    }
}

impl Entry {
    fn draw(&self, d: &Drawing, accent: u32, full: bool) {
        let art = Rect::from_xywh(58., 19., 48., 48.);
        if let Some(icon) = &self.card.icon {
            d.canvas.draw_image_rect_with_sampling_options(
                icon,
                None,
                art,
                FilterMode::Linear,
                &ink(0xffffffff),
            );
        } else {
            d.icon("\u{ea8f}", art.center_x(), art.center_y(), 34., accent);
        }
        let lines = self.lines(d.fonts);
        let top = if lines.body.len() > 1 { 23. } else { 32. };
        if let Some(blob) = &lines.title {
            d.canvas
                .draw_text_blob(blob, (118., top + 6.), &ink(0xfffafaff));
        }
        d.text(&self.card.time, 360., top, 13., 0xffb6b6c3, 1.);
        let count = if full { lines.body.len() } else { 2 };
        let color = ink(0xffd4d4dd);
        for (i, line) in lines.body.iter().take(count).enumerate() {
            let line = if !full && i == 1 {
                lines.truncated.as_ref().unwrap_or(line)
            } else {
                line
            };
            d.canvas
                .draw_text_blob(line, (118., top + 29. + i as f32 * LINE_HEIGHT), &color);
        }
    }
}
