mod search;

use crate::common::value::BooleanValue;
use crate::modules::{Category, ModuleBase, ModuleEvent, ModuleLifecycle};

#[allow(non_snake_case)]
pub struct ProgramPlus {
    pub(in crate::modules) base: ModuleBase,
    pub powerToysSearch: BooleanValue,
    pub error: Option<&'static str>,
    search: Option<search::Hook>,
}

impl ProgramPlus {
    pub fn new() -> Self {
        let mut base = ModuleBase::new("ProgramPlus", Category::Other, false, None);
        Self {
            powerToysSearch: base.settings.register(
                "PowerToysSearch",
                "PowerToysSearch",
                BooleanValue::new(true),
            ),
            base,
            error: None,
            search: None,
        }
    }

    pub fn sync(&mut self) {
        self.error = None;
        if !self.base.is_enabled() || !self.powerToysSearch.get() {
            if let Some(mut hook) = self.search.take() {
                self.error = hook.stop().err();
            }
        } else {
            if self.search.is_none() {
                match search::Hook::install() {
                    Ok(hook) => self.search = Some(hook),
                    Err(error) => self.error = Some(error),
                }
            }
            if let Some(hook) = &mut self.search {
                self.error = hook.enable_pinyin().err();
            }
        }
    }
}

impl ModuleLifecycle for ProgramPlus {
    fn on_enable(&mut self) -> ModuleEvent {
        self.sync();
        ModuleEvent::RedrawHud
    }

    fn on_disable(&mut self) -> ModuleEvent {
        self.sync();
        ModuleEvent::RedrawHud
    }
}
