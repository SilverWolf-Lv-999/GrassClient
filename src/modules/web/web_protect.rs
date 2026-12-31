mod monitor;
mod policies;
mod profile;

use crate::common::value::{ListValue, Settings, StringValue, Value};
use crate::modules::{Category, ModuleBase, ModuleEvent, ModuleLifecycle};
use monitor::Monitor;
use std::{
    cell::Cell, collections::HashSet, path::PathBuf, rc::Rc, sync::atomic::Ordering::Relaxed,
};

pub struct WebProtect {
    pub(in crate::modules) base: ModuleBase,
    monitor: Option<Monitor>,
    profiles: ListValue,
    active: Rc<Cell<bool>>,
    pub error: Option<&'static str>,
}

impl WebProtect {
    pub fn new() -> Self {
        let mut base = ModuleBase::new("WebProtect", Category::Web, false, None);
        let active = Rc::new(Cell::new(false));
        let locked = active.clone();
        let profiles = base.settings.register(
            "WebProtectProfiles",
            "Extra Chromium profiles",
            ListValue::new(
                || {
                    let mut row = Settings::default();
                    row.register("folder", "Profile folder", StringValue::default());
                    row
                },
                move |rows| {
                    if locked.get() {
                        return Err("Turn off WebProtect before editing profiles");
                    }
                    let mut paths = HashSet::new();
                    for row in rows {
                        let Some(Value::String(folder)) = row.get("folder") else {
                            return Err("Missing profile folder");
                        };
                        let path = PathBuf::from(folder.get().trim());
                        if !path.is_absolute() || path.to_string_lossy().starts_with(r"\\") {
                            return Err("Enter a local absolute path to a Chromium profile");
                        }
                        if !paths.insert(path.to_string_lossy().to_lowercase()) {
                            return Err("Duplicate profile folder");
                        }
                    }
                    Ok(())
                },
            ),
        );
        Self {
            base,
            profiles,
            active,
            monitor: None,
            error: None,
        }
    }

    fn start(&self) -> Result<Monitor, &'static str> {
        #[cfg(not(test))]
        let (root, mut paths) = {
            let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?;
            let root = winreg::HKCU
                .open_subkey("Software")
                .map_err(|_| "Cannot read user policies")?;
            (
                root,
                profile::discover(local.as_ref()).map_err(|_| "Cannot read browser profiles")?,
            )
        };
        #[cfg(test)]
        let (root, mut paths) = (tests::SANDBOX.with(tests::Sandbox::root), HashSet::new());
        for row in self.profiles.rows().iter() {
            if let Some(Value::String(folder)) = row.get("folder") {
                let path = PathBuf::from(folder.get().trim());
                if !path.join("Preferences").is_file() {
                    return Err("Extra profile missing Preferences");
                }
                paths.insert(
                    path.canonicalize()
                        .map_err(|_| "Cannot access extra profile")?,
                );
            }
        }
        Monitor::start(root, paths).map_err(|_| "Cannot monitor policies or profiles")
    }

    pub fn changed(&self) -> bool {
        self.monitor
            .as_ref()
            .is_some_and(|m| m.stats.dirty.swap(false, Relaxed))
    }

    pub fn status(&self) -> (String, bool) {
        let Some(monitor) = &self.monitor else {
            return (
                "Turn on to remember current home, startup and default search settings.".into(),
                false,
            );
        };
        if monitor.stopped() {
            return (
                "Monitoring stopped. Turn WebProtect off and on to retry.".into(),
                true,
            );
        }
        let limited = monitor.stats.limited.load(Relaxed);
        let state = if limited {
            "Some changes could not be restored"
        } else {
            "Watching user policies"
        };
        (
            format!(
                "{state}  /  {} profiles  /  {} restores",
                monitor.count,
                monitor.stats.restored.load(Relaxed)
            ),
            limited,
        )
    }
}

impl ModuleLifecycle for WebProtect {
    fn set_enabled(&mut self, enabled: bool) -> Option<ModuleEvent> {
        if self.is_enabled() == enabled {
            return None;
        }
        self.error = None;
        if enabled {
            match self.start() {
                Ok(monitor) => self.monitor = Some(monitor),
                Err(message) => self.error = Some(message),
            }
        } else {
            self.monitor = None;
        }
        self.active.set(self.monitor.is_some());
        self.base.set_enabled(self.active.get());
        Some(ModuleEvent::RedrawHud)
    }
}

#[cfg(test)]
mod tests;
