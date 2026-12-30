mod crosshair;
mod keystrokes;
mod mouse;
mod notifcation;

pub use crosshair::Crosshair;
pub(super) use keystrokes::Keystrokes;
pub(super) use mouse::Mouse;
pub use notifcation::Notifcation;

pub struct InputStyle {
    pub scale: f32,
    pub opacity: f32,
}

impl Default for InputStyle {
    fn default() -> Self {
        Self {
            scale: 100.,
            opacity: 65.,
        }
    }
}
