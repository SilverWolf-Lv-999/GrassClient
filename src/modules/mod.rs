mod app;
mod bind;
mod misc;
mod modules_manager;
mod other;
mod render;
mod web;

pub use modules_manager::ModulesManager;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    App,
    Misc,
    Render,
    Other,
    Web,
}

impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Self::App => "App",
            Self::Misc => "Misc",
            Self::Render => "Render",
            Self::Other => "Other",
            Self::Web => "Web",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Watermark,
    ArrayList,
    Crosshair,
    Keystrokes,
    Mouse,
    Clock,
    ClickGui,
    Notifcation,
}

impl Module {
    pub const ALL: [Self; 8] = [
        Self::Watermark,
        Self::ArrayList,
        Self::Crosshair,
        Self::Keystrokes,
        Self::Mouse,
        Self::Clock,
        Self::ClickGui,
        Self::Notifcation,
    ];
}

pub struct ModuleInfo {
    pub name: &'static str,
    pub category: Category,
    pub enabled: bool,
    pub bind: Option<u16>,
    down: bool,
}

#[derive(PartialEq, Eq, Debug)]
pub enum ModuleEvent {
    OpenGui,
    RedrawHud,
}

#[cfg(test)]
mod tests;
