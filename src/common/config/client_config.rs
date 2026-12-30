use crate::modules::{Module, ModulesManager};
use std::{fs, io, path::PathBuf};

pub struct ClientConfig(pub PathBuf);

impl ClientConfig {
    pub fn load(&self, modules: &mut ModulesManager, keep_background: &mut bool) {
        let Ok(text) = fs::read_to_string(&self.0) else {
            return;
        };
        let mut keys = Module::ALL.map(|id| modules[id].bind);
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("KeepBackground=") {
                *keep_background = value != "0";
                continue;
            }
            if let Some((name, value)) = line.split_once('=')
                && let Some(id) = Module::ALL.into_iter().find(|&id| modules[id].name == name)
                && let Ok(code) = value.parse::<u16>()
            {
                keys[id as usize] = (code != 0).then_some(code);
            }
        }
        for id in Module::ALL {
            let _ = modules.set_bind(id, None);
        }
        for (id, key) in Module::ALL.into_iter().zip(keys) {
            let _ = modules.set_bind(id, key);
        }
    }

    pub fn save(&self, modules: &ModulesManager, keep_background: bool) -> io::Result<()> {
        let mut text = format!("KeepBackground={}\n", u8::from(keep_background));
        for id in Module::ALL {
            let entry = &modules[id];
            text.push_str(&format!(
                "{}={}\n",
                entry.name,
                entry.bind.unwrap_or_default()
            ));
        }
        if let Some(dir) = self.0.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.0, text)
    }
}
