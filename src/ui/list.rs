use super::{Action, Settings, Ui, Value, motion::Controls};
use crate::common::value::ListValue;
use crate::utility::drawing_utility::{Drawing, blend};
use skia_safe::Rect;
use std::rc::Rc;

pub(super) struct Editor {
    value: ListValue,
    page: usize,
    index: usize,
    pub draft: Option<Rc<Settings>>,
}

impl Editor {
    pub fn new(value: ListValue) -> Self {
        Self {
            value,
            page: 0,
            index: 0,
            draft: None,
        }
    }

    pub fn activate(&mut self, action: Action) -> Result<bool, &'static str> {
        let count = self.value.rows().len();
        match action {
            Action::ListPage(page) => self.page = page.min(count.saturating_sub(1) / 5),
            Action::EditItem(index) if index.is_none_or(|index| index < count) => {
                self.index = index.unwrap_or(count);
                self.draft = Some(Rc::new(self.value.draft(index)));
            }
            Action::RemoveItem(index) => {
                self.value.update(index, None)?;
                self.page = self.page.min(count.saturating_sub(2) / 5);
                return Ok(true);
            }
            Action::SaveItem if self.draft.is_some() => {
                self.value.update(self.index, self.draft.clone())?;
                self.page = self.index / 5;
                self.draft = None;
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }

    pub fn draw(&self, d: &Drawing, controls: &mut Controls, accent: u32, error: Option<&str>) {
        let rows = self.value.rows();
        let pages = rows.len().div_ceil(5).max(1);
        let mut button = |x, width, action, label: &str, primary| {
            let rect = Rect::from_xywh(x, 506., width, 38.);
            let state = controls.button(rect, action, false);
            d.round(
                rect,
                11.,
                blend(
                    if primary { accent } else { 0x86000000 },
                    0x66ffffff,
                    0.4 * state.hover,
                ),
            );
            d.text(
                label,
                rect.center_x(),
                525.,
                15.,
                if primary { 0xff121218 } else { 0xffeeeeef },
                0.5,
            );
        };
        if let Some(error) = error {
            d.text(error, 166., 480., 14., 0xffffa9a9, 0.);
        }
        if self.draft.is_some() {
            button(640., 106., Action::CancelItem, "Cancel", false);
            button(756., 110., Action::SaveItem, "Save", true);
            return;
        }
        button(756., 110., Action::EditItem(None), "+ Add", true);
        if self.page > 0 {
            button(166., 70., Action::ListPage(self.page - 1), "Prev", false);
        }
        if self.page + 1 < pages {
            button(320., 70., Action::ListPage(self.page + 1), "Next", false);
        }
        if rows.is_empty() {
            d.text("No items yet", 515., 278., 18., 0xffeeeeef, 0.5);
            d.text(
                "Choose + Add to create the first item.",
                515.,
                310.,
                15.,
                0xffb9b9c0,
                0.5,
            );
            return;
        }
        d.text(
            &format!("{} / {pages}", self.page + 1),
            278.,
            525.,
            14.,
            0xffb9b9c0,
            0.5,
        );
        for (index, row) in rows.iter().enumerate().skip(self.page * 5).take(5) {
            let mid = 143. + (index % 5) as f32 * 70.;
            let bounds = Rect::from_xywh(150., mid - 31., 653., 62.);
            let state = controls.button(bounds, Action::EditItem(Some(index)), false);
            d.round(bounds, 12., blend(0x00ffffff, 0x18ffffff, state.hover));
            let mut parts = row.visible().map(|setting| match &setting.value {
                Value::String(v) => v.get(),
                Value::Mode(v) => v.get().to_owned(),
                Value::Number(v) => v.to_string(),
                Value::Boolean(v) => v.get().to_string(),
                Value::Color(v) => format!("#{:08X}", v.get()),
                Value::Bind(v) => v
                    .get()
                    .map(crate::utility::input_utility::key_name)
                    .unwrap_or_default(),
                Value::List(v) => format!("{} items", v.rows().len()),
            });
            let first = parts.next().unwrap_or_default();
            let rest = parts.collect::<Vec<_>>().join("   ·   ");
            d.canvas.save();
            d.canvas
                .clip_rect(Rect::from_xywh(165., mid - 30., 584., 60.), None, true);
            d.text(&first, 166., mid - 11., 15., 0xfff5f5f8, 0.);
            d.text(&rest, 166., mid + 11., 14., 0xffb9b9c0, 0.);
            d.canvas.restore();
            d.icon("\u{e70f}", 780., mid, 15., accent);
            let remove = Rect::from_xywh(819., mid - 20., 43., 40.);
            let state = controls.button(remove, Action::RemoveItem(index), false);
            d.round(remove, 10., blend(0x13ff7777, 0x44ff7777, state.hover));
            d.icon("\u{e74d}", 840., mid, 15., 0xffffa9a9);
        }
    }
}

impl Ui {
    pub fn input_text(&mut self, c: char) {
        let Some(Value::String(value)) = self
            .editing
            .and_then(|key| self.settings()?.get(key))
            .cloned()
        else {
            return;
        };
        self.dirty = true;
        let mut text = value.get();
        let old = text.clone();
        match c {
            '\r' => {
                self.editing = None;
                return;
            }
            '\u{1}' => {
                self.selectAll = true;
                self.caret = text.len();
                return;
            }
            '\u{8}' | '\u{7f}' if self.selectAll => {
                text.clear();
                self.caret = 0;
            }
            '\u{8}' if self.caret > 0 => {
                self.caret = text[..self.caret].char_indices().next_back().unwrap().0;
                text.remove(self.caret);
            }
            '\u{7f}' if self.caret < text.len() => {
                text.remove(self.caret);
            }
            c if !c.is_control() || c == '\u{16}' => {
                let input = if c == '\u{16}' {
                    let Some(s) = crate::utility::input_utility::clipboard_text() else {
                        return;
                    };
                    s.trim().replace(['\r', '\n'], "")
                } else {
                    c.to_string()
                };
                if self.selectAll {
                    text.clear();
                    self.caret = 0;
                }
                text.insert_str(self.caret, &input);
                self.caret += input.len();
            }
            _ => return,
        }
        self.selectAll = false;
        if old != text {
            value.set(text);
            self.configChanged |= self.list.is_none();
            self.bindError = None;
        }
    }

    pub fn text_key(&mut self, key: u16) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let Some(Value::String(value)) = self.editing.and_then(|key| self.settings()?.get(key))
        else {
            return false;
        };
        let text = value.get();
        match VIRTUAL_KEY(key) {
            VK_HOME => self.caret = 0,
            VK_END => self.caret = text.len(),
            VK_LEFT => {
                self.caret = text[..self.caret]
                    .char_indices()
                    .next_back()
                    .map_or(0, |(i, _)| i)
            }
            VK_RIGHT => self.caret += text[self.caret..].chars().next().map_or(0, char::len_utf8),
            VK_DELETE => self.input_text('\u{7f}'),
            VK_ESCAPE => self.editing = None,
            VK_TAB => {
                let fields = self
                    .settings()
                    .unwrap()
                    .visible()
                    .filter(|s| matches!(s.value, Value::String(_)))
                    .map(|s| s.key)
                    .collect::<Vec<_>>();
                if let Some(index) = fields.iter().position(|k| Some(*k) == self.editing) {
                    self.activate(Action::Text(fields[(index + 1) % fields.len()]));
                }
            }
            _ => return false,
        }
        self.selectAll = false;
        self.dirty = true;
        true
    }
}
