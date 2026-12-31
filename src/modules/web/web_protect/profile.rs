use anyhow::{Result, ensure};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub(super) fn discover(local: &Path) -> Result<HashSet<PathBuf>> {
    let mut paths = HashSet::new();
    for browser in [
        r"Microsoft\Edge",
        r"Google\Chrome",
        r"BraveSoftware\Brave-Browser",
        "Chromium",
    ] {
        let root = local.join(browser).join("User Data");
        if !root.try_exists()? {
            continue;
        }
        for item in fs::read_dir(root)? {
            let item = item?;
            let name = item.file_name();
            let name = name.to_string_lossy();
            if (name == "Default" || name.starts_with("Profile "))
                && item.file_type()?.is_dir()
                && item.path().join("Preferences").is_file()
            {
                paths.insert(item.path().canonicalize()?);
            }
        }
    }
    Ok(paths)
}

struct Field {
    parent: &'static str,
    key: &'static str,
    original: Option<Value>,
    integrity: Option<Value>,
}

pub(super) struct Preferences(Vec<Field>);

impl Preferences {
    pub fn capture(path: &Path) -> Result<Self> {
        let data = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Value::Object(Default::default()),
            Err(error) => return Err(error.into()),
        };
        ensure!(data.is_object());
        let mut fields = Vec::new();
        for (parent, key) in [
            ("", "homepage"),
            ("", "homepage_is_newtabpage"),
            ("/browser", "show_home_button"),
            ("/session", "restore_on_startup"),
            ("/session", "startup_urls"),
            ("", "default_search_provider"),
            ("/default_search_provider_data", "template_url_data"),
            ("", "default_search_provider_guid"),
            ("", "synced_default_search_provider_guid"),
        ] {
            let pointer = format!("{parent}/{key}");
            fields.push(Field {
                parent,
                key,
                original: data.pointer(&pointer).cloned(),
                integrity: data.pointer(&format!("/protection/macs{pointer}")).cloned(),
            });
        }
        Ok(Self(fields))
    }

    pub fn restore(&self, path: &Path) -> Result<bool> {
        let metadata = path.symlink_metadata()?;
        ensure!(metadata.is_file() && !metadata.permissions().readonly());
        let bytes = fs::read(path)?;
        let mut data = serde_json::from_slice::<Value>(&bytes)?;
        ensure!(data.is_object());
        let mut changed = false;
        for field in &self.0 {
            let pointer = format!("{}/{}", field.parent, field.key);
            if data.pointer(&pointer) == field.original.as_ref() {
                continue;
            }
            ensure!(
                data.pointer(&format!("/protection/macs{pointer}")) == field.integrity.as_ref(),
                "Browser integrity metadata changed"
            );
            let object = if field.parent.is_empty() {
                &mut data
            } else {
                data.as_object_mut()
                    .unwrap()
                    .entry(&field.parent[1..])
                    .or_insert_with(|| Value::Object(Default::default()))
            };
            let object = object
                .as_object_mut()
                .ok_or_else(|| anyhow::anyhow!("Invalid preferences"))?;
            match &field.original {
                Some(value) => {
                    object.insert(field.key.into(), value.clone());
                }
                None => {
                    object.remove(field.key);
                }
            }
            changed = true;
        }
        if changed {
            let mut temp = NamedTempFile::new_in(path.parent().unwrap())?;
            temp.write_all(&serde_json::to_vec(&data)?)?;
            temp.as_file().sync_all()?;
            let mut current = Vec::with_capacity(bytes.len());
            OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(path)?
                .read_to_end(&mut current)?;
            ensure!(current == bytes, "Concurrent update");
            temp.persist(path)?;
        }
        Ok(changed)
    }
}
