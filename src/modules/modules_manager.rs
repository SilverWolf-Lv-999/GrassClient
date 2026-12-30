use super::{
    Category, Module, ModuleEvent, ModuleInfo,
    app::{ArrayList, Watermark},
    misc::ClickGui,
    other::Clock,
    render::{Crosshair, InputStyle, Keystrokes, Mouse, Notifcation},
};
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
    pub notifcation: Notifcation,
    pub pendingSound: Option<bool>,
}

impl Default for ModulesManager {
    fn default() -> Self {
        let entries = Module::ALL.map(|id| {
            let (category, name, enabled) = match id {
                Module::Watermark => (Category::App, "Watermark", true),
                Module::ArrayList => (Category::App, "ArrayList", true),
                Module::Crosshair => (Category::Render, "Crosshair", true),
                Module::Keystrokes => (Category::Render, "Keystrokes", false),
                Module::Mouse => (Category::Render, "Mouse", false),
                Module::Clock => (Category::Other, "Clock", true),
                Module::ClickGui => (Category::Misc, "ClickGui", false),
                Module::Notifcation => (Category::Render, "Notifcation", true),
            };
            ModuleInfo {
                name,
                category,
                enabled,
                bind: (id == Module::ClickGui).then_some(VK_INSERT.0),
                down: false,
            }
        });
        Self {
            entries,
            bound: vec![Module::ClickGui],
            arrayList: ArrayList::default(),
            crosshair: Crosshair::default(),
            clock: Clock::default(),
            input: InputStyle::default(),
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
            let scale = self.input.scale / 100.;
            let base = ((self.input.opacity * 2.55).round() as u32) << 24 | 0x0c0d10;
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
        if self[Module::Notifcation].enabled {
            self.notifcation.draw(d, width, height);
        }
    }
}
