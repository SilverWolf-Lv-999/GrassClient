use super::events::EventBus;
use super::{
    Category, ModuleBase, ModuleEvent, ModuleLifecycle,
    app::{ArrayList, StageManage, Watermark},
    misc::ClickGui,
    other::{ProgramPlus, Protection},
    render::{
        Crosshair, DynamicIsLand, HideRender, InputStyle, Keystrokes, Lyrics, Mouse, Notifcation,
    },
    web::{AutoReply, WebProtect},
};
use std::ops::Index;

macro_rules! register_modules {
    ($input:ident; $($field:ident: $ty:ident($($args:expr),*)),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Module { $($ty),+ }

        impl Module {
            pub const ALL: [Self; [$(stringify!($ty)),+].len()] = [$(Self::$ty),+];
        }

        #[allow(non_snake_case)]
        pub struct ModulesManager {
            $(pub $field: $ty,)+
            pub(super) events: EventBus,
            pub input: InputStyle,
            pub(super) bound: Vec<Module>,
            pub pendingSound: Option<bool>,
        }

        impl Default for ModulesManager {
            fn default() -> Self {
                let $input = InputStyle::new();
                let mut manager = Self {
                    $($field: $ty::new($($args),*),)+
                    events: EventBus::default(),
                    input: $input,
                    bound: Vec::new(),
                    pendingSound: None,
                };
                for id in Module::ALL {
                    if manager[id].bind.get().is_some() {
                        manager.bound.push(id);
                    }
                    if manager[id].is_enabled() {
                        manager.sync_listeners(id);
                    }
                }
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
    stageManage: StageManage(),
    crosshair: Crosshair(),
    keystrokes: Keystrokes(&input),
    mouse: Mouse(&input),
    clickGui: ClickGui(),
    notifcation: Notifcation(),
    lyrics: Lyrics(),
    island: DynamicIsLand(),
    webProtect: WebProtect(),
    autoReply: AutoReply(),
    hideRender: HideRender(),
    programPlus: ProgramPlus(),
    protection: Protection(),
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
        let enabled = !self[id].is_enabled();
        let event = self.set_enabled(id, enabled).unwrap();
        if self[id].is_enabled() == enabled || id == Module::ClickGui {
            self.feedback(id, enabled);
        }
        event
    }

    pub fn set_enabled(&mut self, id: Module, enabled: bool) -> Option<ModuleEvent> {
        let event = self.module_mut(id).set_enabled(enabled)?;
        self.sync_listeners(id);
        Some(event)
    }

    fn sync_listeners(&mut self, id: Module) {
        let listeners = self.module_mut(id).listeners();
        let changed = listeners.state_changed;
        if self[id].is_enabled() {
            self.events.subscribe(id, listeners);
        } else {
            self.events.unsubscribe(id);
        }
        if let Some(handler) = changed {
            handler(self);
        }
    }
}
