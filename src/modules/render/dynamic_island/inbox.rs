use super::{DynamicIsLand, Page, notifications};
use crate::utility::animation_utility::Pager;
use crate::utility::drawing_utility::{Drawing, ink};
use skia_safe::{FilterMode, Image, RRect, Rect, TextBlob};
use std::{
    cell::OnceCell,
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Card {
    pub title: String,
    pub body: String,
    pub time: String,
    pub icon: Option<Image>,
}

pub(super) enum Event {
    Access(bool),
    Message(Card),
}

struct Entry {
    card: Card,
    lines: OnceCell<[Option<TextBlob>; 3]>,
}

#[derive(Default)]
pub(super) struct Inbox {
    pub source: Option<notifications::Source>,
    pub index: usize,
    pub pager: Pager,
    cards: VecDeque<Entry>,
    until: Option<Instant>,
    hovering: bool,
    wheel: i32,
    ready: Option<bool>,
}

impl DynamicIsLand {
    pub fn listening(&self) -> bool {
        self.noti.get() && self.inbox.ready == Some(true)
    }

    pub fn double_click(&mut self) {
        self.blankFrom =
            if self.blankFrom.is_none() || self.inbox.hovering || self.inbox.until.is_some() {
                Some(self.flip.visible)
            } else {
                None
            };
        self.blankUntil = None;
        self.inbox.hovering = false;
        self.inbox.until = None;
        self.inbox.wheel = 0;
        self.dirty = true;
    }

    pub fn scroll(&mut self, delta: i16) {
        if !self.noti.get()
            || self.inbox.cards.len() < 2
            || (self.blankFrom.is_some() && self.flip.visible != Page::Notice)
        {
            return;
        }
        let inbox = &mut self.inbox;
        inbox.wheel += i32::from(delta);
        let steps = inbox.wheel / 120;
        inbox.wheel %= 120;
        let position = inbox.pager.position;
        let origin = if steps > 0 && inbox.index as f32 > position + 1. {
            position.ceil() as usize
        } else if steps < 0 && (inbox.index as f32) < position - 1. {
            position.floor() as usize
        } else {
            inbox.index
        };
        inbox.index = origin
            .saturating_add_signed(-steps as isize)
            .min(inbox.cards.len() - 1);
    }

    pub fn depth(&self) -> usize {
        if self.flip.blend(Page::Notice).1 > 0. {
            self.inbox.cards.len().saturating_sub(1).min(2)
        } else {
            0
        }
    }

    pub fn layer(&self, face: Rect, depth: usize) -> (Rect, f32) {
        let offset = depth as f32 * self.flip.blend(Page::Notice).1;
        let rect = face
            .with_inset((12. * offset, 2. * offset))
            .with_offset((0., 10. * offset));
        (rect, (rect.height() * 0.5).min(24.))
    }
}

impl Inbox {
    pub(super) fn schedule_close(&mut self, now: Instant) {
        self.until.get_or_insert(now + Duration::from_millis(1300));
    }

    pub fn update(&mut self, now: Instant, hovered: bool, blank: bool, dirty: &mut bool) -> bool {
        self.until = self.until.filter(|&end| now < end);
        let hovered = hovered && (!blank || self.hovering || self.until.is_some());
        if hovered != self.hovering {
            self.hovering = hovered;
            if hovered {
                self.until = None;
            } else {
                self.schedule_close(now);
            }
            self.wheel = 0;
        }
        let source = self.source.get_or_insert_with(notifications::listen);
        for event in source.events.try_iter() {
            *dirty = true;
            match event {
                Event::Access(ready) => {
                    self.ready = Some(ready);
                    if !ready {
                        self.cards.clear();
                        self.pager.settle(0);
                        self.index = 0;
                        self.until = None;
                    }
                }
                Event::Message(card) => {
                    let opening = !hovered && self.until.is_none();
                    if self.cards.len() == 1 {
                        self.cards[0].lines.take();
                    }
                    if self.cards.len() == 32 {
                        let visible = self.pager.position.floor() as usize
                            ..=self.pager.position.ceil() as usize;
                        let mut remove = 0;
                        while remove == self.index || visible.contains(&remove) {
                            remove += 1;
                        }
                        self.cards.remove(remove);
                        if self.index > remove {
                            self.index -= 1;
                        }
                        if self.pager.position > remove as f32 {
                            self.pager.position -= 1.;
                        }
                    }
                    if opening {
                        self.index = self.cards.len();
                        self.pager.settle(self.index);
                        self.until = Some(now + Duration::from_secs(2));
                        self.wheel = 0;
                    }
                    self.cards.push_back(Entry {
                        card,
                        lines: OnceCell::new(),
                    });
                }
            }
        }
        hovered || self.until.is_some()
    }
}

impl DynamicIsLand {
    pub(super) fn draw_inbox(&self, d: &Drawing, face: Rect, accent: u32) {
        let pager = &self.inbox.pager;
        let canvas = d.canvas;
        for index in pager.position.floor() as usize..=pager.position.ceil() as usize {
            let distance = (index as f32 - pager.position).abs();
            canvas.save();
            canvas.concat(&pager.transform(face, index));
            self.draw_card(d, face, index, accent);
            if distance > 0. {
                canvas.draw_rect(face, &ink(((distance * distance * 156.) as u32) << 24));
            }
            canvas.restore();
        }
    }

    fn draw_card(&self, d: &Drawing, face: Rect, index: usize, accent: u32) {
        let x = face.left + 72.;
        let y = face.top;
        let art = Rect::from_xywh(face.left + 16., y + 24., 44., 44.);
        let entry = self.inbox.cards.get(index);
        if let Some(icon) = entry.and_then(|e| e.card.icon.as_ref()) {
            d.canvas.save();
            d.canvas
                .clip_rrect(RRect::new_rect_xy(art, 12., 12.), None, true);
            d.canvas.draw_image_rect_with_sampling_options(
                icon,
                None,
                art,
                FilterMode::Linear,
                &ink(0xffffffff),
            );
            d.canvas.restore();
        } else {
            d.round(art, 12., 0xff35353d);
            d.icon("\u{ea8f}", art.center_x(), art.center_y(), 22., accent);
        }
        let Some(entry) = entry else {
            let text = match self.inbox.ready {
                Some(true) => "暂无新通知",
                Some(false) => "无法读取通知，请检查 Windows 通知访问权限",
                None => "正在连接 Windows 通知",
            };
            if let Some((blob, _)) = d.fonts.text_blob(text, 15.) {
                d.canvas
                    .draw_text_blob(blob, (x, y + 51.), &ink(0xffececf2));
            }
            return;
        };
        let card = &entry.card;
        let multiple = self.inbox.cards.len() > 1;
        let lines = entry.lines.get_or_init(|| {
            let width = if multiple { 307. } else { 355. };
            let (title, _) = d.fonts.fit_line(&card.title, 17., 298., true);
            let (first, rest) = d.fonts.fit_line(&card.body, 14., width, false);
            let (second, _) = d.fonts.fit_line(rest, 14., width, true);
            [title, first, second]
        });
        let offset = if lines[2].is_some() { 0. } else { 8. };
        for (i, line) in lines.iter().enumerate() {
            if let Some(blob) = line {
                let baseline = [30., 54., 74.][i] + offset;
                let color = if i == 0 { 0xfffafaff } else { 0xffd4d4dd };
                d.canvas
                    .draw_text_blob(blob, (x, y + baseline), &ink(color));
            }
        }
        d.text(
            &card.time,
            face.right - 19.,
            y + 24. + offset,
            13.,
            0xffb6b6c3,
            1.,
        );
        if multiple {
            d.text(
                &format!("{}/{}", index + 1, self.inbox.cards.len()),
                face.right - 19.,
                y + 66.,
                12.,
                accent,
                1.,
            );
        }
    }
}
