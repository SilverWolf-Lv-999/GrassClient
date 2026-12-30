use super::{Module, ModulesManager};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DELETE, VK_ESCAPE};

impl ModulesManager {
    pub fn set_bind(&mut self, id: Module, key: Option<u16>) -> Result<(), &'static str> {
        if let Some(key) = key {
            if !(8..=254).contains(&key) || [VK_ESCAPE.0, VK_DELETE.0].contains(&key) {
                return Err("This key cannot be bound");
            }
            if self
                .bound
                .iter()
                .any(|&other| other != id && self[other].bind.get() == Some(key))
            {
                return Err("Key already in use");
            }
        }
        let info = &mut self.entries[id as usize];
        if info.bind.get().is_none() && key.is_some() {
            self.bound.push(id);
        } else if key.is_none() {
            self.bound.retain(|&other| other != id);
        }
        info.bind.set(key);
        info.down = key.is_some();
        Ok(())
    }

    pub fn pressed(&mut self, is_down: impl Fn(u16) -> bool) -> Vec<Module> {
        let mut pressed = Vec::new();
        for &id in &self.bound {
            let info = &mut self.entries[id as usize];
            let down = info.bind.get().is_some_and(&is_down);
            if down && !info.down {
                pressed.push(id);
            }
            info.down = down;
        }
        pressed
    }

    pub fn has_binds(&self) -> bool {
        !self.bound.is_empty()
    }
}
