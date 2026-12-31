use super::{
    Category, ModuleBase, ModuleEvent, ModuleLifecycle,
    app::{ArrayList, Watermark},
    misc::ClickGui,
    render::{Crosshair, DynamicIsLand, InputStyle, Keystrokes, Lyrics, Mouse, Notifcation},
};
use crate::utility::drawing_utility::Drawing;
use std::ops::Index;

macro_rules! register_modules {
    ($input:ident; $($field:ident: $ty:ident($($args:expr),*)),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Module { $($ty),+ }

        impl Module {
            pub const ALL: [Self; [$(stringify!($ty)),+].len()] = [$(Self::$ty),+];
        }

        #[allow(non_snake_case)]
        pub struct ModulesManager {
            $(pub $field: $ty,)+
            pub input: InputStyle,
            pub(super) bound: Vec<Module>,
            pub pendingSound: Option<bool>,
        }

        impl Default for ModulesManager {
            fn default() -> Self {
                let $input = InputStyle::new();
                let mut manager = Self {
                    $($field: $ty::new($($args),*),)+
                    input: $input,
                    bound: Vec::new(),
                    pendingSound: None,
                };
                manager.bound = Module::ALL.into_iter().filter(|&id| manager[id].bind.get().is_some()).collect();
                manager
            }
        }

        $(
            impl AsRef<ModuleBase> for $ty {
                fn as_ref(&self) -> &ModuleBase { &self.base }
            }
            impl AsMut<ModuleBase> for $ty {
                fn as_mut(&mut self) -> &mut ModuleBase { &mut self.base }
            }
        )+

        impl Index<Module> for ModulesManager {
            type Output = ModuleBase;
            fn index(&self, id: Module) -> &ModuleBase {
                match id { $(Module::$ty => self.$field.as_ref()),+ }
            }
        }

        impl ModulesManager {
            fn module_mut(&mut self, id: Module) -> &mut dyn ModuleLifecycle {
                match id { $(Module::$ty => &mut self.$field),+ }
            }
        }
    };
}

register_modules! {
    input;
    watermark: Watermark(),
    arrayList: ArrayList(),
    crosshair: Crosshair(),
    keystrokes: Keystrokes(&input),
    mouse: Mouse(&input),
    clickGui: ClickGui(),
    notifcation: Notifcation(),
    lyrics: Lyrics(),
    island: DynamicIsLand(),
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
        self.set_enabled(id, !self[id].is_enabled()).unwrap()
    }

    pub fn set_enabled(&mut self, id: Module, enabled: bool) -> Option<ModuleEvent> {
        let event = self.module_mut(id).set_enabled(enabled)?;
        if matches!(id, Module::Lyrics | Module::DynamicIsLand) {
            self.lyrics
                .set_tracking(self.lyrics.is_enabled() || self.island.is_enabled());
        }
        self.feedback(id, enabled);
        Some(event)
    }

    pub fn feedback(&mut self, id: Module, enabled: bool) {
        self.pendingSound = Some(enabled);
        if self.notifcation.is_enabled() {
            self.notifcation.push(self[id].name, enabled);
        }
    }

    pub fn tick(&mut self, redraw: &mut bool) -> u32 {
        let mut wait = u32::MAX;
        if self.watermark.is_enabled() {
            wait = self.watermark.tick(redraw);
        }
        if self.keystrokes.is_enabled() {
            *redraw |= self.keystrokes.tick();
            wait = wait.min(16);
        }
        if self.mouse.is_enabled() {
            *redraw |= self.mouse.tick();
            wait = wait.min(16);
        }
        let island = self.island.is_enabled();
        let lyrics = self.lyrics.is_enabled();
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
        if self.watermark.is_enabled() {
            self.watermark.draw(d);
        }
        if self.arrayList.is_enabled() {
            self.arrayList.draw(d, self, width, accent);
        }
        if self.crosshair.is_enabled() {
            self.crosshair.draw(d, width / 2., height / 2., accent);
        }
        let keyboard = self.keystrokes.is_enabled();
        let mouse = self.mouse.is_enabled();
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
        if self.lyrics.is_enabled() {
            self.lyrics.draw(d, width, height);
        }
        if self.notifcation.is_enabled() {
            self.notifcation.draw(d, width, height);
        }
    }
}
