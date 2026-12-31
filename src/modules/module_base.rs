use super::{Category, ModuleEvent};
use crate::common::value::{BindValue, Settings};
use std::cell::Cell;

pub struct ModuleBase {
    pub name: &'static str,
    pub category: Category,
    enabled: bool,
    pub settings: Settings,
    pub bind: BindValue,
    pub(super) down: Cell<bool>,
}

impl ModuleBase {
    pub(super) fn new(
        name: &'static str,
        category: Category,
        enabled: bool,
        key: Option<u16>,
    ) -> Self {
        let mut settings = Settings::default();
        Self {
            name,
            category,
            enabled,
            bind: settings.register(name, "Bind", BindValue::new(key)),
            settings,
            down: Cell::new(false),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
}

pub(super) trait ModuleLifecycle: AsRef<ModuleBase> + AsMut<ModuleBase> {
    fn listeners(&self) -> super::events::Listeners {
        Default::default()
    }

    fn is_enabled(&self) -> bool {
        self.as_ref().is_enabled()
    }

    fn set_enabled(&mut self, enabled: bool) -> Option<ModuleEvent> {
        if self.is_enabled() == enabled {
            return None;
        }
        self.as_mut().set_enabled(enabled);
        Some(if enabled {
            self.on_enable()
        } else {
            self.on_disable()
        })
    }

    fn on_enable(&mut self) -> ModuleEvent {
        ModuleEvent::RedrawHud
    }

    fn on_disable(&mut self) -> ModuleEvent {
        ModuleEvent::RedrawHud
    }
}
