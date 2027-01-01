use super::Preferences;
use crate::{
    common::value::{Setting, Value},
    modules::{Module, ModulesManager},
};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    fs, io,
    path::PathBuf,
};

pub struct ClientConfig(pub PathBuf);

fn settings<'a>(
    modules: &'a ModulesManager,
    prefs: &'a Preferences,
) -> impl Iterator<Item = &'a Setting> {
    prefs
        .profiles
        .iter()
        .chain(prefs.theme.iter())
        .chain(prefs.ai.settings.iter())
        .chain(
            Module::ALL
                .into_iter()
                .flat_map(move |id| modules[id].settings.iter()),
        )
}

impl ClientConfig {
    pub fn load(&self, modules: &mut ModulesManager, prefs: &Preferences) {
        let Ok(text) = fs::read_to_string(&self.0) else {
            return;
        };
        let values: HashMap<_, _> = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .collect();
        for setting in settings(modules, prefs) {
            let Some(&raw) = values.get(setting.key) else {
                continue;
            };
            match &setting.value {
                Value::String(v) => {
                    if let Ok(s) = serde_json::from_str::<String>(raw) {
                        v.set(s);
                    }
                }
                Value::List(v) => {
                    if let Ok(rows) = serde_json::from_str(raw) {
                        let _ = v.restore(rows);
                    }
                }
                Value::Mode(v) => {
                    v.set(raw);
                }
                Value::Boolean(v) => {
                    if matches!(raw, "0" | "1") {
                        v.set(raw == "1")
                    }
                }
                Value::Number(v) => {
                    if let Ok(n) = raw.parse() {
                        v.set(n)
                    }
                }
                Value::Color(v) => {
                    if matches!(raw.len(), 6 | 8)
                        && raw.bytes().all(|c| c.is_ascii_hexdigit())
                        && let Ok(rgb) = u32::from_str_radix(raw, 16)
                    {
                        v.set(if raw.len() == 6 {
                            0xff000000 | rgb
                        } else {
                            rgb
                        })
                    }
                }
                Value::Bind(_) => {}
            }
        }
        modules.autoReply.sync_config(prefs.ai.snapshot());
        let keys = Module::ALL.map(|id| {
            let entry = &modules[id];
            match values.get(entry.name).and_then(|v| v.parse::<u16>().ok()) {
                Some(0) => None,
                Some(code) => Some(code),
                None => entry.bind.get(),
            }
        });
        for id in Module::ALL {
            let _ = modules.set_bind(id, None);
        }
        for (id, key) in Module::ALL.into_iter().zip(keys) {
            let _ = modules.set_bind(id, key);
            if id != Module::ClickGui
                && let Some(raw @ ("0" | "1")) = values
                    .get(format!("{}.enabled", modules[id].name).as_str())
                    .copied()
            {
                modules.set_enabled(id, raw == "1");
            }
        }
    }

    pub fn save(&self, modules: &ModulesManager, prefs: &Preferences) -> io::Result<()> {
        let mut text = String::new();
        for id in Module::ALL {
            if id != Module::ClickGui {
                let entry = &modules[id];
                writeln!(
                    text,
                    "{}.enabled={}",
                    entry.name,
                    u8::from(entry.is_enabled())
                )
                .unwrap();
            }
        }
        let mut seen = HashSet::new();
        for setting in settings(modules, prefs) {
            if !seen.insert(setting.key) {
                continue;
            }
            let key = setting.key;
            match &setting.value {
                Value::String(v) => writeln!(text, "{key}={}", serde_json::Value::String(v.get())),
                Value::List(v) => writeln!(text, "{key}={}", v.json()),
                Value::Bind(v) => writeln!(text, "{key}={}", v.get().unwrap_or_default()),
                Value::Mode(v) => writeln!(text, "{key}={}", v.get()),
                Value::Boolean(v) => writeln!(text, "{key}={}", u8::from(v.get())),
                Value::Number(v) => writeln!(text, "{key}={}", v.get()),
                Value::Color(v) => writeln!(text, "{key}={:08X}", v.get()),
            }
            .unwrap();
        }
        if let Some(dir) = self.0.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.0, text)
    }
}
