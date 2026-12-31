use super::*;
use serde_json::{Value as Json, json};
use std::{
    fs, thread,
    time::{Duration, Instant},
};
use winreg::{HKCU, RegKey};

thread_local! {
    pub(super) static SANDBOX: Sandbox = Sandbox::new();
}

pub(super) struct Sandbox(String);

impl Sandbox {
    fn new() -> Self {
        let name = format!(
            r"Software\GrassClientTest-{}-{:?}",
            std::process::id(),
            thread::current().id()
        );
        let (_, disposition) = HKCU.create_subkey(&name).unwrap();
        assert_eq!(disposition, winreg::enums::REG_CREATED_NEW_KEY);
        Self(name)
    }

    pub(super) fn root(&self) -> RegKey {
        HKCU.open_subkey(&self.0).unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        HKCU.delete_subkey_all(&self.0).unwrap();
    }
}

fn eventually(mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "No protection response"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn watches_new_policy_keys_and_stops_on_drop() {
    let sandbox = Sandbox::new();
    let root = sandbox.root();
    let monitor = Monitor::start(sandbox.root(), HashSet::new()).unwrap();
    let key = root
        .create_subkey(r"Policies\Google\Chrome\Recommended")
        .unwrap()
        .0;
    key.set_value("DefaultSearchProviderSearchURL", &"changed")
        .unwrap();
    key.set_value("Unrelated", &42u32).unwrap();
    eventually(|| key.get_raw_value("DefaultSearchProviderSearchURL").is_err());
    assert_eq!(key.get_value::<u32, _>("Unrelated").unwrap(), 42);
    key.set_value("HomepageLocation", &"new").unwrap();
    eventually(|| key.get_raw_value("HomepageLocation").is_err());
    assert!(!monitor.stats.limited.load(Relaxed));
    drop(monitor);
    key.set_value("HomepageLocation", &"after").unwrap();
    thread::sleep(Duration::from_millis(140));
    assert_eq!(
        key.get_value::<String, _>("HomepageLocation").unwrap(),
        "after"
    );
}

#[test]
fn restores_policy_types_lists_and_deleted_keys() {
    let sandbox = Sandbox::new();
    let root = sandbox.root();
    let path = r"Policies\Microsoft\Edge";
    let key = root.create_subkey(path).unwrap().0;
    key.set_value("HomepageIsNewTabPage", &1u32).unwrap();
    key.set_value("DefaultSearchProviderName", &"original")
        .unwrap();
    key.create_subkey("RestoreOnStartupURLs")
        .unwrap()
        .0
        .set_value("1", &"saved")
        .unwrap();
    let monitor = Monitor::start(sandbox.root(), HashSet::new()).unwrap();
    key.set_value("HOMEPAGEISNEWTABPAGE", &"bad type").unwrap();
    key.delete_value("DefaultSearchProviderName").unwrap();
    key.delete_subkey_all("RestoreOnStartupURLs").unwrap();
    eventually(|| {
        key.get_value::<u32, _>("HomepageIsNewTabPage").ok() == Some(1)
            && key
                .get_value::<String, _>("DefaultSearchProviderName")
                .as_deref()
                .ok()
                == Some("original")
            && key
                .open_subkey("RestoreOnStartupURLs")
                .and_then(|k| k.get_value::<String, _>("1"))
                .as_deref()
                .ok()
                == Some("saved")
    });
    eventually(|| monitor.stats.restored.load(Relaxed) >= 1);
}

#[test]
fn detects_profiles_and_repairs_only_protected_fields() {
    let sandbox = Sandbox::new();
    let local = tempfile::tempdir().unwrap();
    let profile = local.path().join(r"Microsoft\Edge\User Data\Profile 2");
    fs::create_dir_all(&profile).unwrap();
    let prefs = profile.join("Preferences");
    let secure = profile.join("Secure Preferences");
    let original = json!({"homepage":"saved","session":{"startup_urls":["old"]},"default_search_provider_data":{"template_url_data":{"url":"search"}}});
    fs::write(&prefs, original.to_string()).unwrap();
    let paths = profile::discover(local.path()).unwrap();
    assert_eq!(paths.len(), 1);
    let monitor = Monitor::start(sandbox.root(), paths).unwrap();
    let changed = json!({"homepage":"bad","homepage_is_newtabpage":true, "session":{"unrelated":true},"default_search_provider_data":{"template_url_data":{"url":"changed"},"extra":4},"language":"keep"});
    let temp = profile.join("new");
    fs::write(&temp, changed.to_string()).unwrap();
    fs::rename(temp, &prefs).unwrap();
    fs::write(&secure, r#"{"homepage":"new","other":1}"#).unwrap();
    eventually(|| monitor.stats.restored.load(Relaxed) >= 2);
    let restored: Json = serde_json::from_slice(&fs::read(&prefs).unwrap()).unwrap();
    assert_eq!(
        restored,
        json!({"homepage":"saved","session":{"startup_urls":["old"],"unrelated":true},"default_search_provider_data":{"template_url_data":{"url":"search"},"extra":4},"language":"keep"})
    );
    assert_eq!(
        serde_json::from_slice::<Json>(&fs::read(secure).unwrap()).unwrap(),
        json!({"other":1})
    );
    assert!(!monitor.stats.limited.load(Relaxed));
    drop(monitor);
    fs::write(&prefs, changed.to_string()).unwrap();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(fs::read_to_string(prefs).unwrap(), changed.to_string());
}

#[test]
fn skips_invalid_or_newly_signed_preferences() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Secure Preferences");
    fs::write(
        &path,
        r#"{"homepage":"mine","protection":{"macs":{"homepage":"old"}}}"#,
    )
    .unwrap();
    let snapshot = profile::Preferences::capture(&path).unwrap();
    for content in [
        "{",
        r#"{"homepage":"other","protection":{"macs":{"homepage":"new"}}}"#,
    ] {
        fs::write(&path, content).unwrap();
        assert!(snapshot.restore(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
    }
}

#[test]
fn invalid_extra_profile_keeps_module_off() {
    let mut module = WebProtect::new();
    let dir = tempfile::tempdir().unwrap();
    module
        .profiles
        .restore(vec![json!({"folder": dir.path()})])
        .unwrap();
    assert_eq!(module.set_enabled(true), Some(ModuleEvent::RedrawHud));
    assert!(!module.is_enabled());
    assert!(module.error.is_some());
}

#[test]
fn module_relearns_settings_only_on_reactivation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Preferences");
    let mut module = WebProtect::new();
    module
        .profiles
        .restore(vec![json!({"folder": dir.path()})])
        .unwrap();
    for home in ["first", "second"] {
        fs::write(&path, json!({"homepage":home}).to_string()).unwrap();
        module.set_enabled(true);
        assert!(module.is_enabled(), "{:?}", module.error);
        assert!(module.profiles.update(0, None).is_err());
        fs::write(&path, r#"{"homepage":"changed"}"#).unwrap();
        eventually(|| module.changed());
        assert_eq!(
            serde_json::from_slice::<Json>(&fs::read(&path).unwrap()).unwrap()["homepage"],
            home
        );
        module.set_enabled(false);
        assert!(!module.is_enabled());
    }
    assert!(module.profiles.update(0, None).is_ok());
}
