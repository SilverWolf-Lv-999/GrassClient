use std::{collections::BTreeMap, io};
use windows::Win32::{
    Foundation::HANDLE,
    System::Registry::{
        HKEY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, RegNotifyChangeKeyValue,
    },
};
use winreg::{RegKey, RegValue, enums::*};

type Snapshot = BTreeMap<(String, String), RegValue<'static>>;

pub(super) struct Policies {
    root: RegKey,
    watch: Option<RegKey>,
    original: Snapshot,
}

impl Policies {
    pub fn new(root: RegKey, event: HANDLE) -> io::Result<Self> {
        let mut policies = Self {
            root,
            watch: None,
            original: Snapshot::new(),
        };
        policies.arm(event)?;
        policies.original = policies.read()?;
        Ok(policies)
    }

    pub fn arm(&mut self, event: HANDLE) -> io::Result<()> {
        let (key, subtree) = match self.root.open_subkey_with_flags("Policies", KEY_NOTIFY) {
            Ok(key) => (key, true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                (self.root.open_subkey_with_flags("", KEY_NOTIFY)?, false)
            }
            Err(error) => return Err(error),
        };
        let mut filter = REG_NOTIFY_CHANGE_NAME;
        if subtree {
            filter |= REG_NOTIFY_CHANGE_LAST_SET;
        }
        unsafe {
            RegNotifyChangeKeyValue(HKEY(key.raw_handle()), subtree, filter, Some(event), true)
                .ok()?;
        }
        self.watch = Some(key);
        if !subtree && self.root.open_subkey("Policies").is_ok() {
            self.watch = None;
            return self.arm(event);
        }
        Ok(())
    }

    fn read(&self) -> io::Result<Snapshot> {
        let mut values = Snapshot::new();
        for browser in [
            r"Google\Chrome",
            r"Microsoft\Edge",
            r"BraveSoftware\Brave",
            "Chromium",
        ] {
            for level in ["", r"\Recommended"] {
                for suffix in [
                    "",
                    r"\RestoreOnStartupURLs",
                    r"\DefaultSearchProviderAlternateURLs",
                ] {
                    let path = format!(r"Policies\{browser}{level}{suffix}");
                    let key = match self.root.open_subkey_with_flags(&path, KEY_QUERY_VALUE) {
                        Ok(key) => key,
                        Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                        Err(error) => return Err(error),
                    };
                    for entry in key.enum_values() {
                        let (name, value) = entry?;
                        let name = name.to_ascii_lowercase();
                        let protected = if suffix.is_empty() {
                            matches!(
                                name.as_str(),
                                "homepagelocation"
                                    | "homepageisnewtabpage"
                                    | "showhomebutton"
                                    | "restoreonstartup"
                                    | "newtabpagelocation"
                                    | "managedsearchengines"
                                    | "newtabpagesearchbox"
                            ) || name.starts_with("defaultsearchprovider")
                        } else {
                            name.parse::<u32>().is_ok()
                        };
                        if protected {
                            values.insert((path.clone(), name), value);
                        }
                    }
                }
            }
        }
        Ok(values)
    }

    pub fn restore(&self) -> io::Result<bool> {
        let current = self.read()?;
        let mut changed = false;
        for ((path, name), _) in current
            .iter()
            .filter(|(k, _)| !self.original.contains_key(k))
        {
            self.root
                .open_subkey_with_flags(path, KEY_SET_VALUE)?
                .delete_value(name)?;
            changed = true;
        }
        for (key, value) in &self.original {
            if current.get(key) != Some(value) {
                let (path, name) = key;
                self.root
                    .create_subkey_with_flags(path, KEY_SET_VALUE)?
                    .0
                    .set_raw_value(name, value)?;
                changed = true;
            }
        }
        Ok(changed)
    }
}
