use super::*;

#[test]
fn registration_and_global_search() {
    let modules = ModulesManager::default();
    for (i, id) in Module::ALL.into_iter().enumerate() {
        assert_eq!(id as usize, i);
        assert_eq!(modules[id].name, format!("{id:?}"));
    }
    assert_eq!(
        Module::ALL.map(|id| modules[id].enabled),
        [true, true, true, false, false, true, false, true]
    );
    for (category, expected) in [
        (Category::App, &[Module::Watermark, Module::ArrayList][..]),
        (Category::Misc, &[Module::ClickGui]),
        (
            Category::Render,
            &[
                Module::Crosshair,
                Module::Keystrokes,
                Module::Mouse,
                Module::Notifcation,
            ],
        ),
        (Category::Other, &[Module::Clock]),
        (Category::Web, &[]),
    ] {
        assert!(modules.filter(category, "").eq(expected.iter().copied()));
        assert!(
            modules
                .filter(Category::Web, category.name())
                .eq(expected.iter().copied())
        );
    }
    assert!(
        modules
            .filter(Category::App, " cLiCkGui ")
            .eq([Module::ClickGui])
    );
}

#[test]
fn disabled_dynamic_modules_do_not_poll() {
    let mut modules = ModulesManager::default();
    let mut redraw = false;
    modules.toggle(Module::Notifcation);
    modules.toggle(Module::Clock);
    assert_eq!(modules.tick(&mut redraw), u32::MAX);
    assert!(!redraw);
    for id in [Module::Keystrokes, Module::Mouse] {
        modules.toggle(id);
        assert_eq!(modules.tick(&mut redraw), 16);
        modules.toggle(id);
        assert_eq!(modules.tick(&mut redraw), u32::MAX);
    }
}

#[test]
fn binds_survive_restart_without_resetting_other_settings() {
    use crate::common::config::ClientConfig;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_INSERT;
    let file = std::env::temp_dir().join(format!("grass-binds-{}.ini", std::process::id()));
    let config = ClientConfig(file.clone());
    let mut modules = ModulesManager::default();
    modules.set_bind(Module::ClickGui, None).unwrap();
    modules
        .set_bind(Module::Watermark, Some(VK_INSERT.0))
        .unwrap();
    config.save(&modules, false).unwrap();
    let mut restored = ModulesManager::default();
    restored.toggle(Module::Clock);
    let mut keep_background = true;
    config.load(&mut restored, &mut keep_background);
    assert!(!keep_background);
    std::fs::remove_file(file).unwrap();
    assert_eq!(restored[Module::ClickGui].bind, None);
    assert_eq!(restored[Module::Watermark].bind, Some(VK_INSERT.0));
    assert!(!restored[Module::Clock].enabled);
}

#[test]
fn sound_survives_notifications_being_turned_off() {
    let mut modules = ModulesManager::default();
    let mut redraw = false;
    modules.toggle(Module::Clock);
    assert_eq!(modules.pendingSound.take(), Some(false));
    assert_eq!(modules.tick(&mut redraw), 16);
    modules.toggle(Module::Notifcation);
    assert_eq!(modules.tick(&mut redraw), u32::MAX);
    modules.toggle(Module::Watermark);
    assert_eq!(modules.pendingSound.take(), Some(false));
    modules.toggle(Module::Watermark);
    assert_eq!(modules.pendingSound.take(), Some(true));
    assert_eq!(modules.tick(&mut redraw), u32::MAX);
    modules.toggle(Module::Notifcation);
    assert_eq!(modules.tick(&mut redraw), 16);
}
