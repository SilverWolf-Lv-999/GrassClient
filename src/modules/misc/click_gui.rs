use crate::modules::ModuleEvent;

pub struct ClickGui;

impl ClickGui {
    pub fn on_enable(enabled: &mut bool) -> ModuleEvent {
        *enabled = false;
        ModuleEvent::OpenGui
    }
}
