use super::{DynamicIsLand, Page, notifications, pages::NOTICES};
use crate::utility::animation_utility::Pager;
mod draw;
use skia_safe::{Image, Rect, TextBlob};
use std::{
    cell::OnceCell,
    collections::VecDeque,
    time::{Duration, Instant},
};

const ROW_HEIGHT: f32 = 82.;
const VIEW_HEIGHT: f32 = ROW_HEIGHT * 6.;
const LINE_HEIGHT: f32 = 19.;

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

struct Lines {
    title: Option<TextBlob>,
    truncated: Option<TextBlob>,
    body: Vec<TextBlob>,
}

struct Entry {
    card: Card,
    lines: OnceCell<Lines>,
}

struct ListLayout {
    rows: Vec<f32>,
    stops: Vec<f32>,
}

impl ListLayout {
    fn offset(&self, position: f32) -> f32 {
        if self.stops.len() == 1 {
            return 0.;
        }
        let index = (position.floor() as usize).min(self.stops.len() - 2);
        let fraction = (position - index as f32).clamp(-0.1, 1.1);
        self.stops[index] + fraction * (self.stops[index + 1] - self.stops[index])
    }
}

#[derive(Default)]
#[allow(non_snake_case)]
pub(super) struct Inbox {
    pub source: Option<notifications::Source>,
    pub pager: Pager,
    pub list: Pager,
    layout: OnceCell<ListLayout>,
    pub listScroll: Pager,
    pub returnIndex: Option<usize>,
    pub until: Option<Instant>,
    cards: VecDeque<Entry>,
    pub hovering: bool,
    ready: Option<bool>,
}

impl DynamicIsLand {
    pub fn listening(&self) -> bool {
        self.noti.get() && self.inbox.ready == Some(true)
    }

    pub fn double_click(&mut self) {
        if self.flip.visible == Page::Expanded && self.pages.index == 0 && self.player.queueOpen {
            self.player.queueOpen = false;
            return;
        }
        if self.hovered
            && self.manual
            && self.flip.visible != Page::Expanded
            && self.inbox.returnIndex.is_none()
        {
            return;
        }
        if let Some(index) = self.inbox.returnIndex {
            self.pages.index = index;
            self.manual = true;
        } else {
            self.manual = !self.manual;
        }
        self.expandedUntil = None;
        self.inbox.dismiss();
        self.pages.wheel = 0;
        self.dirty = true;
    }

    pub(super) fn toggle_notices(&mut self, y: f32) -> bool {
        if self.inbox.cards.is_empty() {
            return false;
        }
        self.manual = true;
        self.inbox.dismiss();
        self.player.queueOpen = false;
        let inbox = &mut self.inbox;
        if inbox.list.index == 0 {
            let offset = inbox.layout.get().map_or(0, |layout| {
                let top = layout.rows[inbox.pager.index];
                let bottom = layout.rows[inbox.pager.index + 1];
                let target = (bottom - VIEW_HEIGHT).clamp(0., top);
                layout
                    .stops
                    .partition_point(|&offset| offset < target)
                    .min(layout.stops.len() - 1)
            });
            inbox.listScroll.settle(offset);
            inbox.list.index = 1;
        } else {
            if let Some(layout) = inbox.layout.get() {
                let row_y = y - 38. + layout.offset(inbox.listScroll.visual_position());
                if y >= 38. && y < 38. + inbox.height().min(VIEW_HEIGHT) {
                    let index = layout
                        .rows
                        .partition_point(|&top| top <= row_y)
                        .saturating_sub(1);
                    inbox.pager.settle(index.min(inbox.cards.len() - 1));
                }
            }
            inbox.list.index = 0;
        }
        true
    }

    pub fn scroll(&mut self, delta: i16) {
        let delta = -i32::from(delta);
        if self.shelf.dragging {
            return;
        }
        if self.pages.index == NOTICES
            && (self.manual || self.inbox.returnIndex.is_some())
            && !self.inbox.cards.is_empty()
        {
            let inbox = &mut self.inbox;
            if inbox.list.index == 1 {
                let count = inbox.layout.get().map_or(1, |layout| layout.stops.len());
                inbox.listScroll.scroll(delta, count);
            } else {
                inbox.pager.scroll(delta, inbox.cards.len());
            }
            return;
        }
        if self.manual
            && self.flip.visible == Page::Expanded
            && self.pages.index == 1
            && self.shelf.scroll_files(delta)
        {
            return;
        }
        self.scroll_horizontal(delta);
    }

    pub(super) fn notice_weight(&self) -> f32 {
        self.flip.blend(Page::Expanded).1 * self.panel.turn.blend((NOTICES, false)).1
    }

    pub fn depth(&self) -> usize {
        if self.notice_weight() > 0. && self.inbox.list.position < 1. {
            self.inbox.cards.len().saturating_sub(1).min(2)
        } else {
            0
        }
    }

    pub fn layer(&self, face: Rect, depth: usize) -> (Rect, f32) {
        let offset = depth as f32 * self.notice_weight() * (1. - self.inbox.list.position);
        let rect = face
            .with_inset((12. * offset, 2. * offset))
            .with_offset((0., 10. * offset));
        let radius = (rect.height() * 0.5)
            .min(12. + rect.height() * 0.25)
            .min(54.);
        (rect, radius)
    }

    pub(super) fn update_inbox(&mut self, now: Instant) -> bool {
        let preview = if self.noti.get() {
            self.inbox.update(
                now,
                self.hovered,
                self.manual.then_some(self.pages.index),
                self.shelf.dragging,
                &mut self.dirty,
            )
        } else {
            if self.inbox.source.is_some() {
                self.inbox = Inbox {
                    returnIndex: self.inbox.returnIndex,
                    ..Default::default()
                };
                self.dirty = true;
            }
            false
        };
        if preview && self.inbox.returnIndex.is_none() {
            self.inbox.returnIndex = Some(self.pages.index);
            self.pages.wheel = 0;
            if self.flip.blend(Page::Expanded).1 == 0. {
                self.select_hidden_page(NOTICES);
            } else {
                self.pages.index = NOTICES;
            }
        } else if !preview
            && self.manual
            && let Some(index) = self.inbox.returnIndex.take()
        {
            self.pages.index = index;
        }
        preview
    }
}

impl Inbox {
    pub(super) fn dismiss(&mut self) {
        self.hovering = false;
        self.until = None;
        self.returnIndex = None;
        self.pager.wheel = 0;
        self.listScroll.wheel = 0;
    }

    fn height(&self) -> f32 {
        self.layout
            .get()
            .and_then(|layout| layout.rows.last())
            .copied()
            .unwrap_or(self.cards.len() as f32 * ROW_HEIGHT)
    }

    pub(super) fn extra_height(&self) -> f32 {
        if self.list.index == 0 {
            0.
        } else {
            self.height().min(VIEW_HEIGHT) - 38.
        }
    }

    fn update(
        &mut self,
        now: Instant,
        hovered: bool,
        manual: Option<usize>,
        dragging: bool,
        dirty: &mut bool,
    ) -> bool {
        self.until = self.until.filter(|&end| now < end);
        let hovered = hovered && !dragging && (self.hovering || self.until.is_some());
        if hovered != self.hovering {
            self.hovering = hovered;
            self.until = (!hovered).then(|| now + Duration::from_millis(1300));
            self.pager.wheel = 0;
        }
        let source = self.source.get_or_insert_with(notifications::listen);
        for event in source.events.try_iter() {
            *dirty = true;
            match event {
                Event::Access(ready) => {
                    self.ready = Some(ready);
                    if !ready {
                        self.cards.clear();
                        self.layout.take();
                        self.pager.settle(0);
                        self.list.settle(0);
                        self.listScroll.settle(0);
                        self.until = None;
                    }
                }
                Event::Message(card) => {
                    let opening =
                        !(dragging || hovered || self.until.is_some() || manual == Some(NOTICES));
                    if self.cards.len() == 32 {
                        let visible = self.pager.position.floor() as usize
                            ..=self.pager.position.ceil() as usize;
                        let mut remove = 0;
                        while remove == self.pager.index || visible.contains(&remove) {
                            remove += 1;
                        }
                        self.cards.remove(remove);
                        if self.pager.index > remove {
                            self.pager.index -= 1;
                        }
                        if self.pager.position > remove as f32 {
                            self.pager.position -= 1.;
                        }
                    }
                    if opening {
                        self.pager.settle(self.cards.len());
                        self.listScroll.settle(0);
                        self.until = Some(now + Duration::from_secs(2));
                        self.pager.wheel = 0;
                    }
                    self.layout.take();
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
