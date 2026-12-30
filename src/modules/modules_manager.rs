use super::{
    Category, Module, ModuleEvent, ModuleInfo,
    app::{ArrayList, Watermark},
    misc::ClickGui,
    other::Clock,
    render::{Crosshair, DynamicIsLand, InputStyle, Keystrokes, Lyrics, Mouse, Notifcation},
};
use crate::common::value::{BindValue, Settings};
use crate::utility::drawing_utility::Drawing;
use std::ops::Index;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_INSERT;

#[allow(non_snake_case)]
pub struct ModulesManager {
    pub(super) bound: Vec<Module>,
    arrayList: ArrayList,
    pub(super) entries: [ModuleInfo; Module::ALL.len()],
    pub crosshair: Crosshair,
    pub clock: Clock,
    pub input: InputStyle,
    keystrokes: Keystrokes,
    mouse: Mouse,
    pub lyrics: Lyrics,
    pub island: DynamicIsLand,
    pub notifcation: Notifcation,
    pub pendingSound: Option<bool>,
}

impl Default for ModulesManager {
    fn default() -> Self {
        let mut entries = Module::ALL.map(|id| {
            let (category, name, enabled) = match id {
                Module::Watermark => (Category::App, "Watermark", true),
                Module::ArrayList => (Category::App, "ArrayList", true),
                Module::Crosshair => (Category::Render, "Crosshair", true),
                Module::Keystrokes => (Category::Render, "Keystrokes", false),
                Module::Mouse => (Category::Render, "Mouse", false),
                Module::Clock => (Category::Other, "Clock", true),
                Module::ClickGui => (Category::Misc, "ClickGui", false),
                Module::Lyrics => (Category::Render, "Lyrics", false),
                Module::Notifcation => (Category::Render, "Notifcation", true),
                Module::DynamicIsLand => (Category::Render, "DynamicIsLand", false),
            };
            let mut settings = Settings::default();
            ModuleInfo {
                name,
                category,
                enabled,
                bind: settings.register(
                    name,
                    "Bind",
                    BindValue::new((id == Module::ClickGui).then_some(VK_INSERT.0)),
                ),
                settings,
                down: false,
            }
        });
        let input = InputStyle::new();
        for id in [Module::Keystrokes, Module::Mouse] {
            input.register(&mut entries[id as usize].settings)
        }
        Self {
            crosshair: Crosshair::new(&mut entries[Module::Crosshair as usize].settings),
            clock: Clock::new(&mut entries[Module::Clock as usize].settings),
            lyrics: Lyrics::new(&mut entries[Module::Lyrics as usize].settings),
            island: DynamicIsLand::default(),
            input,
            entries,
            bound: vec![Module::ClickGui],
            arrayList: ArrayList::default(),
            keystrokes: Keystrokes::default(),
            mouse: Mouse::default(),
            notifcation: Notifcation::default(),
            pendingSound: None,
        }
    }
}

impl Index<Module> for ModulesManager {
    type Output = ModuleInfo;

    fn index(&self, id: Module) -> &ModuleInfo {
        &self.entries[id as usize]
    }
}

impl ModulesManager {
    pub fn filter(&self, category: Category, query: &str) -> impl Iterator<Item = Module> {
        let query = query.trim().to_ascii_lowercase();
        Module::ALL.into_iter().filter(move |&id| {
            let entry = &self[id];
            if query.is_empty() {
                entry.category == category
            } else {
                entry.name.to_ascii_lowercase().contains(&query)
                    || entry.category.name().to_ascii_lowercase().contains(&query)
            }
        })
    }

    pub fn toggle(&mut self, id: Module) -> ModuleEvent {
        let entry = &mut self.entries[id as usize];
        entry.enabled ^= true;
        let enabled = entry.enabled;
        let event = match id {
            Module::ClickGui => ClickGui::on_enable(&mut entry.enabled),
            Module::Lyrics | Module::DynamicIsLand => {
                self.lyrics.set_enabled(
                    self[Module::Lyrics].enabled || self[Module::DynamicIsLand].enabled,
                );
                if !self[Module::DynamicIsLand].enabled {
                    self.island = DynamicIsLand::default();
                }
                ModuleEvent::RedrawHud
            }
            _ => ModuleEvent::RedrawHud,
        };
        self.feedback(id, enabled);
        event
    }

    pub fn feedback(&mut self, id: Module, enabled: bool) {
        self.pendingSound = Some(enabled);
        if self[Module::Notifcation].enabled {
            self.notifcation.push(self[id].name, enabled);
        } else if id == Module::Notifcation {
            self.notifcation.clear();
        }
    }

    pub fn tick(&mut self, redraw: &mut bool) -> u32 {
        let mut wait = u32::MAX;
        if self[Module::Clock].enabled {
            wait = self.clock.tick(redraw);
        }
        if self[Module::Keystrokes].enabled {
            *redraw |= self.keystrokes.tick();
            wait = wait.min(16);
        }
        if self[Module::Mouse].enabled {
            *redraw |= self.mouse.tick();
            wait = wait.min(16);
        }
        let island = self[Module::DynamicIsLand].enabled;
        let lyrics = self[Module::Lyrics].enabled;
        if lyrics || island {
            let mut changed = false;
            wait = wait.min(self.lyrics.tick(&mut changed, island));
            *redraw |= lyrics && changed;
            if island {
                if self.island.tick(&self.lyrics, std::time::Instant::now()) {
                    wait = wait.min(8);
                }
                self.island.dirty |= changed;
            }
        }
        wait.min(self.notifcation.tick(std::time::Instant::now(), redraw))
    }

    pub fn draw(&self, d: &Drawing, width: f32, height: f32, accent: u32) {
        let watermark = &self[Module::Watermark];
        if watermark.enabled {
            Watermark::draw(d);
        }
        if self[Module::Clock].enabled {
            self.clock
                .draw(d, if watermark.enabled { 156. } else { 18. });
        }
        if self[Module::ArrayList].enabled {
            self.arrayList.draw(d, self, width, accent);
        }
        if self[Module::Crosshair].enabled {
            self.crosshair.draw(d, width / 2., height / 2., accent);
        }
        let keyboard = self[Module::Keystrokes].enabled;
        let mouse = self[Module::Mouse].enabled;
        if keyboard || mouse {
            let scale = self.input.scale.get() / 100.;
            let base = ((self.input.opacity.get() * 2.55).round() as u32) << 24 | 0x0c0d10;
            d.canvas.save();
            d.canvas.translate((18., height - 18.));
            d.canvas.scale((scale, scale));
            if keyboard {
                self.keystrokes.draw(d, mouse, base, accent);
            }
            if mouse {
                self.mouse.draw(d, base, accent);
            }
            d.canvas.restore();
        }
        if self[Module::Lyrics].enabled {
            self.lyrics.draw(d, width, height);
        }
        if self[Module::Notifcation].enabled {
            self.notifcation.draw(d, width, height);
        }
    }
}
