use super::{Bubbles, Form};
use crate::utility::drawing_utility::{Drawing, Fonts, ink};
use skia_safe::{FilterMode, RRect, Rect, TextBlob};

pub(super) struct Layout {
    lines: Vec<(TextBlob, f32, Option<usize>)>,
    pub rows: Vec<Rect>,
    height: f32,
    input: bool,
}

impl Layout {
    pub fn new(form: &Form, fonts: &Fonts) -> Self {
        let mut lines = Vec::new();
        let mut rows = Vec::new();
        let mut top = 0.;
        for (index, text) in std::iter::once(&form.question)
            .chain(&form.choices)
            .enumerate()
        {
            let choice = index.checked_sub(1);
            let (size, width, pad) = if index == 0 {
                (16., 340., 2.)
            } else {
                (14., 302., 8.)
            };
            let start = top;
            top += pad;
            for line in text.lines() {
                let mut rest = line;
                while !rest.is_empty() {
                    let (blob, tail) = fonts.fit_line(rest, size, width, false);
                    if rest.len() == tail.len() {
                        break;
                    }
                    if let Some(blob) = blob {
                        lines.push((blob, top + 16., choice));
                    }
                    rest = tail;
                    top += 21.;
                }
            }
            top += pad;
            if choice.is_some() {
                rows.push(Rect::new(0., start, 0., top));
            }
            top += if index == 0 { 12. } else { 6. };
        }
        Self {
            lines,
            rows,
            height: top,
            input: form.placeholder.is_some(),
        }
    }

    pub fn steps(&self) -> usize {
        1 + ((self.height - 324.).max(0.) / 24.).ceil() as usize
    }

    pub fn height(&self) -> f32 {
        self.height.min(324.) + 110.
    }

    pub fn body(&self, panel: Rect) -> Rect {
        Rect::new(
            panel.left + 16.,
            panel.top + 46.,
            panel.right - 16.,
            panel.bottom - 64.,
        )
    }

    pub fn submit(&self, panel: Rect) -> Rect {
        Rect::from_xywh(panel.right - 86., panel.bottom - 52., 70., 36.)
    }

    pub fn input(&self, panel: Rect) -> Rect {
        if !self.input {
            return Rect::default();
        }
        Rect::new(
            panel.left + 16.,
            panel.bottom - 52.,
            panel.right - 94.,
            panel.bottom - 16.,
        )
    }
}

impl Bubbles {
    pub fn draw(&self, d: &Drawing) {
        let canvas = d.canvas;
        for (b, bounds) in self.items.iter().zip(&self.bounds) {
            let active = Some(b.request.id) == self.active;
            let icon = |x: f32, y: f32, size: f32| {
                if let Some(image) = &b.request.icon {
                    canvas.draw_image_rect_with_sampling_options(
                        image,
                        None,
                        Rect::from_xywh(x - size * 0.5, y - size * 0.5, size, size),
                        FilterMode::Linear,
                        &ink(0xffffffff),
                    );
                } else {
                    d.icon("\u{e11b}", x, y, size * 0.8, 0xffe3ecff);
                }
            };
            if !bounds.is_empty() {
                let r = bounds.height() * 0.5;
                d.round(*bounds, r, if active { 0xff263246 } else { 0xff0d0d11 });
                icon(bounds.center_x(), bounds.center_y(), r * 1.26);
            }
            let panel = self.bounds[3];
            if !active || panel.is_empty() {
                continue;
            }
            let layout = b.layout.as_ref().unwrap();
            let form = &b.request.form;
            let radius = 22_f32.min(panel.height() * 0.5);
            d.gradient(
                panel,
                radius,
                true,
                &[0xff1b1d24u32.into(), 0xff101115u32.into()],
            );
            canvas.save();
            canvas.clip_rrect(RRect::new_rect_xy(panel, radius, radius), None, true);
            icon(panel.left + 27., panel.top + 24., 20.);
            d.text(
                &b.request.app,
                panel.left + 44.,
                panel.top + 24.,
                14.,
                0xffdee3ee,
                0.,
            );
            if b.failed {
                d.text(
                    "未发送，请在原窗口核对",
                    panel.right - 48.,
                    panel.top + 24.,
                    12.,
                    0xffffba92,
                    1.,
                );
            }
            d.icon(
                "\u{e711}",
                panel.right - 26.,
                panel.top + 24.,
                12.,
                0xffb9bcc8,
            );
            let body = layout.body(panel);
            if !body.is_empty() {
                canvas.save();
                canvas.clip_rect(body, None, true);
                let offset = b.scroll.visual_position() * 24.;
                let y = body.top - offset;
                for (i, row) in layout.rows.iter().enumerate() {
                    let rect = Rect::new(body.left, y + row.top, body.right, y + row.bottom);
                    let selected = b.selected == Some(i);
                    d.round(rect, 11., if selected { 0xff263d54 } else { 0xff25272e });
                    let center = (rect.left + 18., rect.center_y());
                    canvas.draw_circle(
                        center,
                        7.,
                        &ink(if selected { 0xff9dceff } else { 0xff737580 }),
                    );
                    canvas.draw_circle(center, 5.5, &ink(0xff20232a));
                    if selected {
                        canvas.draw_circle(center, 3.5, &ink(0xff9dceff));
                    }
                }
                for (blob, base, choice) in &layout.lines {
                    let (x, color) = if choice.is_some() {
                        (34., 0xffe0e5ee)
                    } else {
                        (4., 0xfffafaff)
                    };
                    canvas.draw_text_blob(blob, (body.left + x, y + base), &ink(color));
                }
                canvas.restore();
                if layout.steps() > 1 {
                    let h = body.height().powi(2) / layout.height;
                    let top = body.top
                        + offset / ((layout.steps() - 1) as f32 * 24.) * (body.height() - h);
                    d.round(Rect::from_xywh(body.right + 6., top, 2., h), 1., 0x77ffffff);
                }
                if let Some(placeholder) = &form.placeholder {
                    let box_rect = layout.input(panel);
                    d.round(
                        box_rect,
                        11.,
                        if self.editing { 0xff273547 } else { 0xff24262d },
                    );
                    if !self.editing {
                        let (label, color) = if b.text.is_empty() || b.selected.is_some() {
                            (placeholder, 0xff999da9)
                        } else {
                            (&b.text, 0xfff5f6fa)
                        };
                        if let (Some(blob), _) =
                            d.fonts.fit_line(label, 14., box_rect.width() - 22., true)
                        {
                            canvas.draw_text_blob(
                                blob,
                                (box_rect.left + 11., box_rect.center_y() + 5.),
                                &ink(color),
                            );
                        }
                    }
                }
                let submit = layout.submit(panel);
                let ready = !b.sending && (b.selected.is_some() || !b.text.trim().is_empty());
                d.round(submit, 11., if ready { 0xffc0ddff } else { 0xff30333c });
                d.text(
                    if b.sending { "…" } else { &form.submit },
                    submit.center_x(),
                    submit.center_y(),
                    14.,
                    if ready { 0xff142032 } else { 0xffa9acb7 },
                    0.5,
                );
            }
            canvas.restore();
        }
    }
}
