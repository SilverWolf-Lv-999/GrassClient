mod events;
pub use events::{Render2D, RenderIsland};
mod category;
pub use category::Category;
mod app;
mod bind;
mod misc;
mod module_base;
mod modules_manager;
mod other;
pub(crate) use other::{launched_protected, take_relaunch};
mod render;
mod web;

pub(crate) use app::StageManage;
pub use module_base::ModuleBase;
use module_base::ModuleLifecycle;
pub use modules_manager::{Module, ModulesManager};

#[derive(PartialEq, Eq, Debug)]
pub enum ModuleEvent {
    OpenGui,
    RedrawHud,
}

#[cfg(test)]
mod tests;
