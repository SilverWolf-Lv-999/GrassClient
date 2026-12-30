mod gui;
mod icons;

use crate::modules::{Category, Module, ModuleEvent, ModulesManager};
use icons::Icons;
use skia_safe::{Contains, Matrix, Point, Rect};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Category(Category),
    Theme,
    Profiles,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::Category(Category::App),
        Self::Category(Category::Misc),
        Self::Category(Category::Render),
        Self::Category(Category::Other),
        Self::Category(Category::Web),
        Self::Theme,
        Self::Profiles,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Category(category) => category.name(),
            Self::Theme => "Theme",
            Self::Profiles => "Profies",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Tab(Page),
    Toggle(Module),
    Options(Module),
    Back,
    Bind,
    ClearBind,
    Accent(usize),
    Switch(usize),
    Slider(usize),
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
    pub keepBackground: bool,
    pub exitRequested: bool,
    pub searching: bool,
    pub query: String,
    filtered: Vec<Module>,
    regions: Vec<Region>,
    pub held: Option<Region>,
    pub pointer: Point,
    pub dirty: bool,
    pub redrawHud: bool,
    transform: Matrix,
    tab: Page,
    pub detail: Option<Module>,
    pub binding: bool,
    pub configChanged: bool,
    pub bindError: Option<&'static str>,
    icons: Icons,
    accent: usize,
    pub modules: ModulesManager,
    tiltEnabled: bool,
    glowEnabled: bool,
    tiltStrength: f32,
    glowStrength: f32,
    opacity: f32,
    transitions: [f32; Module::ALL.len()],
    switches: [f32; 7],
    tilt: Point,
    lastFrame: Instant,
}

const LABELS: [&str; 7] = [
    "Center dot",
    "Outline",
    "Show seconds",
    "24-hour clock",
    "Panel tilt",
    "Edge glow",
    "Keep Running in Background",
];

const ACCENTS: [u32; 6] = [
    0xfff5f5f8, 0xffa9edcc, 0xff91c9ff, 0xffc3acff, 0xffffabbe, 0xffffc689,
];

const LIMITS: [(f32, f32); 8] = [
    (3., 25.),
    (1., 12.),
    (1., 6.),
    (60., 150.),
    (0., 100.),
    (0., 150.),
    (0., 100.),
    (60., 100.),
];

impl Default for Ui {
    fn default() -> Self {
        let modules = ModulesManager::default();
        let transitions = Module::ALL.map(|id| modules[id].enabled as u8 as f32);
        let mut ui = Self {
            visible: false,
            keepBackground: true,
            exitRequested: false,
            searching: false,
            query: String::new(),
            filtered: Vec::with_capacity(Module::ALL.len()),
            regions: Vec::with_capacity(22),
            held: None,
            pointer: Point::new(-1., -1.),
            dirty: true,
            redrawHud: true,
            transform: Matrix::default(),
            tab: Page::Category(Category::Render),
            detail: None,
            binding: false,
            configChanged: false,
            bindError: None,
            icons: Icons::default(),
            accent: 0,
            modules,
            tiltEnabled: true,
            glowEnabled: true,
            tiltStrength: 85.,
            glowStrength: 32.,
            opacity: 91.,
            transitions,
            switches: [0.; 7],
            tilt: Point::default(),
            lastFrame: Instant::now(),
        };
        ui.switches = ui.options().map(|v| *v as u8 as f32);
        ui.activate(Action::Tab(ui.tab));
        ui
    }
}

impl Ui {
    fn options(&mut self) -> [&mut bool; 7] {
        [
            &mut self.modules.crosshair.centerDot,
            &mut self.modules.crosshair.outline,
            &mut self.modules.clock.seconds,
            &mut self.modules.clock.hour24,
            &mut self.tiltEnabled,
            &mut self.glowEnabled,
            &mut self.keepBackground,
        ]
    }

    fn levels(&mut self) -> [&mut f32; 8] {
        [
            &mut self.modules.crosshair.length,
            &mut self.modules.crosshair.gap,
            &mut self.modules.crosshair.stroke,
            &mut self.modules.input.scale,
            &mut self.modules.input.opacity,
            &mut self.tiltStrength,
            &mut self.glowStrength,
            &mut self.opacity,
        ]
    }

    pub fn hit(&self) -> Option<Region> {
        let p = self.transform.invert()?.map_point(self.pointer);
        self.regions
            .iter()
            .rev()
            .find(|region| region.bounds.contains(p))
            .copied()
    }

    pub fn move_slider(&mut self) {
        if let Some(Region {
            bounds,
            action: Action::Slider(i),
        }) = self.held
        {
            let x = self.transform.invert().unwrap().map_point(self.pointer).x;
            let (min, max) = LIMITS[i];
            let value =
                (min + ((x - bounds.left) / bounds.width()).clamp(0., 1.) * (max - min)).round();
            let level = &mut *self.levels()[i];
            if *level != value {
                *level = value;
                self.dirty = true;
                self.redrawHud |= i < 5;
            }
        }
    }

    pub fn poll_binds(&mut self, is_down: impl Fn(u16) -> bool) {
        let pressed = self.modules.pressed(is_down);
        if self.binding || (self.visible && self.searching) {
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
                    self.visible = true;
                    self.transitions[module as usize] = 1.;
                }
                ModuleEvent::RedrawHud => self.redrawHud = true,
            },
            Action::Options(module) => self.detail = Some(module),
            Action::ClearBind => {
                self.bind_key(windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE.0)
            }
            Action::Back => self.detail = None,
            Action::Close if !self.keepBackground => self.exitRequested = true,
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
            Action::Switch(i) => {
                *self.options()[i] ^= true;
                self.redrawHud |= i < 4;
                self.configChanged |= i == 6;
            }
            Action::Clear => self.query.clear(),
            Action::Input('\u{8}') => {
                self.query.pop();
            }
            Action::Input('\r') => self.searching = false,
            Action::Input(c) if !c.is_control() && self.query.len() < 90 => self.query.push(c),
            Action::Slider(_) => self.move_slider(),
            _ => {}
        }
        if matches!(action, Action::Tab(_) | Action::Clear | Action::Input(_)) {
            self.filtered.clear();
            if let Page::Category(category) = self.tab {
                self.filtered
                    .extend(self.modules.filter(category, &self.query));
            }
        }
        self.dirty = true;
    }

    pub fn hud(&self, d: &crate::utility::drawing_utility::Drawing, width: f32, height: f32) {
        self.modules.draw(d, width, height, ACCENTS[self.accent]);
    }
}
