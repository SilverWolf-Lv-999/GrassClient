mod codex;
mod draw;
#[cfg(test)]
mod tests;

use crate::utility::{animation_utility::Pager, drawing_utility::Fonts};
use skia_safe::{Contains, Point, Rect};
use std::{
    sync::mpsc::{Receiver, Sender},
    time::Instant,
};

use crate::common::prompt::{Answer, Form, Request};

enum Event {
    Show(Request),
    Remove(u64),
    Failed(u64),
}

struct Bubble {
    request: Request,
    split: Pager,
    scroll: Pager,
    layout: Option<draw::Layout>,
    selected: Option<usize>,
    text: String,
    sending: bool,
    failed: bool,
    retired: bool,
}

#[derive(Default)]
pub struct Bubbles {
    items: Vec<Bubble>,
    source: Option<(Receiver<Event>, Sender<()>)>,
    active: Option<u64>,
    unfold: Pager,
    pub editing: bool,
    bounds: [Rect; 4],
}

impl Bubbles {
    pub fn listen(&mut self) {
        self.source.get_or_insert_with(codex::listen);
    }

    pub fn enter(&mut self, text: String) {
        if self.editing
            && !text.trim().is_empty()
            && let Some(b) = self
                .items
                .iter_mut()
                .find(|b| Some(b.request.id) == self.active && !b.retired && !b.sending)
        {
            b.text = text;
            b.submit();
            self.editing = false;
        }
    }

    pub(crate) fn add(&mut self, request: Request) -> bool {
        if self.items.len() >= 3
            && let Some(index) = self.items.iter().position(|b| b.retired)
        {
            if self.active == Some(self.items[index].request.id) {
                self.active = None;
                self.unfold.settle(0);
            }
            self.items.remove(index);
        }
        if self.items.len() >= 3 || self.items.iter().any(|b| b.request.id == request.id) {
            return false;
        }
        self.items.push(Bubble {
            request,
            split: Pager::default(),
            scroll: Pager::default(),
            layout: None,
            selected: None,
            text: String::new(),
            sending: false,
            failed: false,
            retired: false,
        });
        true
    }

    pub(super) fn advance(&mut self, compact: bool, now: Instant, dirty: &mut bool) -> bool {
        while let Some(event) = self.source.as_ref().and_then(|s| s.0.try_recv().ok()) {
            match event {
                Event::Show(request) => {
                    self.add(request);
                }
                Event::Remove(id) => {
                    if let Some(b) = self.items.iter_mut().find(|b| b.request.id == id) {
                        b.retired = true;
                    }
                    if self.active == Some(id) {
                        self.close();
                    }
                }
                Event::Failed(id) => {
                    if let Some(b) = self.items.iter_mut().find(|b| b.request.id == id) {
                        b.failed = true;
                        b.sending = false;
                    }
                }
            }
            *dirty = true;
        }
        if !compact {
            self.close();
        }
        let mut moving = false;
        for b in &mut self.items {
            b.split.index = usize::from(compact && !b.retired);
            for p in [&mut b.split, &mut b.scroll] {
                let old = p.visual_position();
                moving |= p.advance(now);
                *dirty |= old != p.visual_position();
            }
        }
        let old = self.unfold.visual_position();
        moving |= self.unfold.advance(now);
        *dirty |= old != self.unfold.visual_position();
        if self.unfold.index == 0 && self.unfold.visual_position() == 0. {
            self.active = None;
        }
        self.items.retain(|b| {
            !b.retired || b.split.visual_position() != 0. || Some(b.request.id) == self.active
        });
        moving
    }

    pub(super) fn width(&self, face: Rect) -> f32 {
        self.items
            .iter()
            .map(|b| (face.height().min(46.) + 9.) * b.scale())
            .sum()
    }

    pub fn layout(&mut self, face: Rect, fonts: &Fonts) -> [Rect; 4] {
        self.bounds = Default::default();
        let mut right = face.right - self.width(face) * 0.5;
        for (index, b) in self.items.iter_mut().enumerate() {
            let t = b.scale();
            let size = face.height().min(46.) * t;
            right += size + 9. * t;
            if size > 0.5 {
                self.bounds[index] = Rect::from_xywh(
                    right - size - (1. - t) * face.height().min(46.) * 0.56,
                    face.center_y() - size * 0.5,
                    size,
                    size,
                );
            }
            let open = self.unfold.visual_position().max(0.);
            if Some(b.request.id) == self.active && open > 0. {
                let layout = b
                    .layout
                    .get_or_insert_with(|| draw::Layout::new(&b.request.form, fonts));
                let w = 384. * (0.78 + 0.22 * open);
                let x = (right - w + 12.)
                    .max(face.center_x() - 305.)
                    .min(face.center_x() + 305. - w);
                self.bounds[3] = Rect::from_xywh(x, face.bottom + 9., w, layout.height() * open);
            }
        }
        self.bounds
    }

    pub fn close(&mut self) {
        self.unfold.index = 0;
        self.editing = false;
    }

    pub fn hit(&mut self, point: Point, click: bool) -> bool {
        let Some(index) = self
            .bounds
            .iter()
            .position(|r| !r.is_empty() && r.with_outset((1., 1.)).contains(point))
        else {
            return false;
        };
        if !click {
            return true;
        }
        self.editing = false;
        if index < 3 {
            let b = &self.items[index];
            if !b.retired {
                let id = b.request.id;
                if self.active == Some(id) && self.unfold.index == 1 {
                    self.close();
                } else {
                    if self.active.is_some() && self.active != Some(id) {
                        self.unfold.settle(0);
                    }
                    self.active = Some(id);
                    self.unfold.index = 1;
                }
            }
            return true;
        }
        let panel = self.bounds[3];
        let Some(b) = self
            .items
            .iter_mut()
            .find(|b| Some(b.request.id) == self.active && !b.retired)
        else {
            return true;
        };
        if self.unfold.index == 0 || self.unfold.position < 0.97 {
            return true;
        }
        let layout = b.layout.as_ref().unwrap();
        if point.y < panel.top + 42. && point.x > panel.right - 46. {
            self.close();
        } else if !b.sending {
            if layout.submit(panel).contains(point) {
                b.submit();
            } else if layout.input(panel).contains(point) {
                self.editing = true;
                b.selected = None;
            } else if layout.body(panel).contains(point) {
                let y = point.y - layout.body(panel).top + b.scroll.visual_position() * 24.;
                if let Some(i) = layout
                    .rows
                    .iter()
                    .position(|row| y >= row.top && y < row.bottom)
                {
                    b.selected = Some(i);
                    b.failed = false;
                }
            }
        }
        true
    }

    pub fn input(&mut self) -> Option<(Rect, &mut String)> {
        if !self.editing {
            return None;
        }
        let b = self
            .items
            .iter_mut()
            .find(|b| Some(b.request.id) == self.active)?;
        Some((b.layout.as_ref()?.input(self.bounds[3]), &mut b.text))
    }

    pub fn scroll(&mut self, delta: i16) -> bool {
        if self.unfold.index == 0 {
            return false;
        }
        if let Some(b) = self
            .items
            .iter_mut()
            .find(|b| Some(b.request.id) == self.active)
            && let Some(layout) = &b.layout
        {
            b.scroll.scroll(-i32::from(delta), layout.steps());
        }
        true
    }
}

impl Bubble {
    fn scale(&self) -> f32 {
        self.split.visual_position().max(0.)
    }

    fn submit(&mut self) {
        let request = &self.request;
        let answer = if let Some(i) = self.selected {
            Answer::Choice(i)
        } else if !self.text.trim().is_empty() {
            Answer::Text(self.text.clone())
        } else {
            return;
        };
        self.sending = request.reply.send((request.id, answer)).is_ok();
        self.failed = !self.sending;
    }
}
