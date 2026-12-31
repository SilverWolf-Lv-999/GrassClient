use crate::modules::{Category, ModuleBase, ModuleEvent, ModuleLifecycle};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_INSERT;
pub struct ClickGui {
    pub(in crate::modules) base: ModuleBase,
}
impl ClickGui {
    pub fn new() -> Self {
        let base = ModuleBase::new("ClickGui", Category::Misc, false, Some(VK_INSERT.0));
        Self { base }
    }
}

impl ModuleLifecycle for ClickGui {
    fn on_enable(&mut self) -> ModuleEvent {
        self.base.set_enabled(false);
        ModuleEvent::OpenGui
    }
}
