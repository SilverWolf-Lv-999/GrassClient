mod color_picker;
mod gui;
mod list;
mod motion;

pub use color_picker::ColorPart;
mod icons;

use crate::common::{
    config::{ClientConfig, Preferences},
    value::{BooleanValue, Settings, Value},
};
use crate::modules::{Category, Module, ModuleEvent, ModulesManager, Render2D, RenderIsland};
use icons::Icons;
use skia_safe::{Contains, Matrix, Point, Rect};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Category(Category),
    Ai,
    Theme,
    Profiles,
}

impl Page {
    const ALL: [Self; 8] = [
        Self::Category(Category::App),
        Self::Category(Category::Misc),
        Self::Category(Category::Render),
        Self::Category(Category::Other),
        Self::Category(Category::Web),
        Self::Ai,
        Self::Theme,
        Self::Profiles,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Category(category) => category.name(),
            Self::Ai => "AI",
            Self::Theme => "Theme",
            Self::Profiles => "Profiles",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Tab(Page),
    Toggle(Module),
    Options(Module),
    AutoReplyAccount,
    Back,
    Bind,
    ClearBind,
    Accent(usize),
    Color(&'static str),
    Picker(&'static str, ColorPart),
    Switch(&'static str),
    Select(&'static str, &'static str),
    Slider(&'static str),
    Text(&'static str),
    List(&'static str),
    ListPage(usize),
    EditItem(Option<usize>),
    RemoveItem(usize),
    SaveItem,
    CancelItem,
    Search,
    Input(char),
    Clear,
    Drag,
    Hide,
    Close,
}

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub struct Region {
    pub bounds: Rect,
    pub action: Action,
}

#[allow(non_snake_case)]
pub struct Ui {
    pub visible: bool,
    pub preferences: Preferences,
    pub exitRequested: bool,
    pub searching: bool,
    pub query: String,
    pub editing: Option<&'static str>,
    caret: usize,
    selectAll: bool,
    list: Option<list::Editor>,
    filtered: Vec<Module>,
    controls: motion::Controls,
    pageProgress: f32,
    tabCenter: Option<f32>,
    pub held: Option<Region>,
    dragRatio: f32,
    pub pointer: Point,
    pub dirty: bool,
    pub redrawHud: bool,
    transform: Matrix,
    tab: Page,
    pub detail: Option<Module>,
    pub binding: bool,
    pub configChanged: bool,
    pub bindError: Option<&'static str>,
    pub forceAdminPending: bool,
    pub forceAdminError: Option<String>,
    icons: Icons,
    accent: usize,
    pub modules: ModulesManager,
    transitions: [f32; Module::ALL.len()],
    switches: HashMap<&'static str, (BooleanValue, f32)>,
    tilt: Point,
    lastFrame: Instant,
}

const ACCENTS: [u32; 6] = [
    0xfff5f5f8, 0xffa9edcc, 0xff91c9ff, 0xffc3acff, 0xffffabbe, 0xffffc689,
];

impl Default for Ui {
    fn default() -> Self {
        let modules = ModulesManager::default();
        let transitions = Module::ALL.map(|id| modules[id].is_enabled() as u8 as f32);
        let mut ui = Self {
            visible: false,
            preferences: Preferences::default(),
            exitRequested: false,
            searching: false,
            query: String::new(),
            editing: None,
            caret: 0,
            selectAll: false,
            list: None,
            filtered: Vec::with_capacity(Module::ALL.len()),
            controls: motion::Controls::default(),
            pageProgress: 0.,
            tabCenter: None,
            held: None,
            dragRatio: 0.,
            pointer: Point::new(-1., -1.),
            dirty: true,
            redrawHud: true,
            transform: Matrix::default(),
            tab: Page::Category(Category::Render),
            detail: None,
            binding: false,
            configChanged: false,
            bindError: None,
            forceAdminPending: false,
            forceAdminError: None,
            icons: Icons::default(),
            accent: 0,
            modules,
            transitions,
            switches: HashMap::new(),
            tilt: Point::default(),
            lastFrame: Instant::now(),
        };
        ui.activate(Action::Tab(ui.tab));
        ui.sync_ai();
        ui
    }
}

impl Ui {
    pub fn load_config(&mut self, config: &ClientConfig) {
        config.load(&mut self.modules, &self.preferences);
        self.sync_ai();
        self.transitions = Module::ALL.map(|id| self.modules[id].is_enabled() as u8 as f32);
    }

    fn settings(&self) -> Option<&Settings> {
        if let Some(row) = self
            .list
            .as_ref()
            .and_then(|editor| editor.draft.as_deref())
        {
            return Some(row);
        }
        match (self.detail, self.tab) {
            (Some(module), _) => Some(&self.modules[module].settings),
            (_, Page::Ai) => Some(&self.preferences.ai.settings),
            (_, Page::Theme) => Some(&self.preferences.theme),
            (_, Page::Profiles) => Some(&self.preferences.profiles),
            _ => None,
        }
    }

    fn sync_ai(&mut self) {
        self.modules
            .autoReply
            .sync_config(self.preferences.ai.snapshot());
    }

    pub fn hit(&self) -> Option<Region> {
        let p = self.transform.invert()?.map_point(self.pointer);
        self.controls
            .regions
            .iter()
            .rev()
            .find(|region| region.bounds.contains(p))
            .copied()
    }

    pub fn move_slider(&mut self) {
        let Some(Region { bounds, action }) = self.held else {
            return;
        };
        let point = self.transform.invert().unwrap().map_point(self.pointer);
        let ratio = ((point.x - bounds.left) / bounds.width()).clamp(0., 1.);
        self.dragRatio = ratio;
        self.dirty = true;
        let Some(settings) = self.settings() else {
            return;
        };
        let changed = match action {
            Action::Slider(key) => {
                let Some(Value::Number(number)) = settings.get(key) else {
                    return;
                };
                let old = number.get();
                number.set(number.minimum + ratio * (number.maximum - number.minimum));
                old != number.get()
            }
            Action::Picker(key, part) => {
                let Some(Value::Color(color)) = settings.get(key) else {
                    return;
                };
                let old = color.get();
                let mut hsv = color.hsv();
                match part {
                    ColorPart::Palette => {
                        hsv.s = ratio;
                        hsv.v = 1. - ((point.y - bounds.top) / bounds.height()).clamp(0., 1.);
                        color.set_hsv(hsv);
                    }
                    ColorPart::Hue => {
                        hsv.h = ratio * 360_f32.next_down();
                        color.set_hsv(hsv);
                    }
                    ColorPart::Alpha => color.set_alpha((ratio * 255.).round() as u8),
                }
                old != color.get()
            }
            _ => false,
        };
        if changed && self.list.is_none() {
            self.configChanged = true;
            self.redrawHud |= self.detail.is_some();
        }
    }

    pub fn poll_binds(&mut self, is_down: impl Fn(u16) -> bool) {
        let pressed = self.modules.pressed(is_down);
        if self.binding || (self.visible && (self.searching || self.editing.is_some())) {
            return;
        }
        for id in pressed {
            self.activate(if id == Module::ClickGui && self.visible {
                Action::Hide
            } else {
                Action::Toggle(id)
            });
        }
    }

    pub fn bind_key(&mut self, key: u16) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DELETE, VK_ESCAPE};
        let Some(id) = self.detail else { return };
        self.dirty = true;
        self.bindError = None;
        if key == VK_ESCAPE.0 {
            self.binding = false;
            return;
        }
        let key = (key != VK_DELETE.0).then_some(key);
        match self.modules.set_bind(id, key) {
            Ok(()) => {
                self.binding = false;
                self.configChanged = true;
            }
            Err(error) => self.bindError = Some(error),
        }
    }

    pub fn activate(&mut self, action: Action) {
        self.sync_ai();
        if let Action::Input(c) = action
            && self.editing.is_some()
        {
            self.input_text(c);
            return;
        }
        self.editing = None;
        let previous = (self.tab, self.detail);
        if let Some(control) = self.controls.states.get_mut(&action) {
            control.press = 1.;
        }
        self.binding = action == Action::Bind && self.detail.is_some();
        self.bindError = None;
        self.searching = matches!(action, Action::Search | Action::Clear | Action::Input(_));
        match action {
            Action::Tab(page) => {
                self.tab = page;
                self.detail = None;
                self.query.clear();
            }
            Action::Toggle(module) => match self.modules.toggle(module) {
                ModuleEvent::OpenGui => {
                    if !self.visible {
                        self.pageProgress = 0.;
                    }
                    self.visible = true;
                    self.transitions[module as usize] = 1.;
                }
                ModuleEvent::RedrawHud => {
                    self.redrawHud = true;
                    self.configChanged = true;
                }
            },
            Action::Options(module) => self.detail = Some(module),
            Action::AutoReplyAccount => {
                self.modules.autoReply.toggle_account();
            }
            Action::ClearBind => {
                if self.list.is_none() {
                    self.bind_key(windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE.0)
                }
            }
            Action::Back | Action::CancelItem if self.list.is_some() => {
                if self.list.as_mut().unwrap().draft.take().is_none() {
                    self.list = None;
                }
            }
            Action::Back => self.detail = None,
            Action::Text(key) => {
                if let Some(Value::String(v)) = self.settings().and_then(|s| s.get(key)) {
                    self.caret = v.get().len();
                    self.editing = Some(key);
                    self.selectAll = false;
                }
            }
            Action::List(key) => {
                if let Some(Value::List(v)) = self.settings().and_then(|s| s.get(key)) {
                    self.list = Some(list::Editor::new(v.clone()));
                }
            }
            Action::ListPage(_)
            | Action::EditItem(_)
            | Action::RemoveItem(_)
            | Action::SaveItem => {
                if let Some(editor) = &mut self.list {
                    match editor.activate(action) {
                        Ok(changed) => {
                            self.configChanged |= changed;
                            self.redrawHud |= changed;
                        }
                        Err(message) => self.bindError = Some(message),
                    }
                }
            }
            Action::Close if !self.preferences.keepBackground.get() => self.exitRequested = true,
            Action::Close | Action::Hide => {
                if self.visible {
                    self.modules.feedback(Module::ClickGui, false);
                    self.visible = false;
                }
            }
            Action::Accent(i) => {
                self.accent = i;
                self.redrawHud = true;
            }
            Action::Select(key, option) => {
                if let Some(Value::Mode(mode)) = self.settings().and_then(|s| s.get(key))
                    && mode.set(option)
                    && self.list.is_none()
                {
                    if key == "AIProvider" {
                        self.preferences.ai.apply_provider_default(option);
                    }
                    self.redrawHud |= self.detail.is_some();
                    self.configChanged = true;
                }
            }
            Action::Switch(key) => {
                if let Some(Value::Boolean(value)) = self.settings().and_then(|s| s.get(key)) {
                    let old = value.get();
                    value.set(!old);
                    let value = value.clone();
                    if self.list.is_none() {
                        if key == "PowerToysSearch" {
                            self.modules.programPlus.sync();
                        }
                        if key == "ForceAdmin" {
                            self.forceAdminPending = value.get();
                            self.forceAdminError = None;
                        }
                        self.switches
                            .entry(key)
                            .or_insert((value, old as u8 as f32));
                        self.redrawHud |= self.detail.is_some();
                        self.configChanged = true;
                    }
                }
            }
            Action::Clear => self.query.clear(),
            Action::Input('\u{8}') => {
                self.query.pop();
            }
            Action::Input('\r') => self.searching = false,
            Action::Input(c) if !c.is_control() && self.query.len() < 90 => self.query.push(c),
            Action::Slider(_) | Action::Picker(..) => self.move_slider(),
            _ => {}
        }
        if matches!(action, Action::Tab(_) | Action::Options(_)) {
            self.list = None;
        }
        if previous != (self.tab, self.detail)
            || matches!(
                action,
                Action::List(_)
                    | Action::ListPage(_)
                    | Action::EditItem(_)
                    | Action::Back
                    | Action::CancelItem
                    | Action::SaveItem
            )
        {
            self.pageProgress = 0.;
            self.controls.states.retain(|action, _| {
                matches!(action, Action::Tab(_) | Action::Hide | Action::Close)
            });
        }
        if matches!(action, Action::Tab(_) | Action::Clear | Action::Input(_)) {
            self.filtered.clear();
            if let Page::Category(category) = self.tab {
                self.filtered
                    .extend(self.modules.filter(category, &self.query));
            }
        }
        self.dirty = true;
        self.sync_ai();
    }

    pub fn island(&self, d: &crate::utility::drawing_utility::Drawing, bounds: Rect) {
        self.modules.post_island(RenderIsland {
            drawing: d,
            bounds,
            accent: ACCENTS[self.accent],
        });
    }

    pub fn hud(&self, d: &crate::utility::drawing_utility::Drawing, width: f32, height: f32) {
        self.modules.post_render(Render2D {
            hide: &self.modules.hideRender,
            now: std::time::Instant::now(),
            drawing: d,
            width,
            height,
            accent: ACCENTS[self.accent],
        });
    }
}
