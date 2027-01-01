use super::*;

#[test]
fn registration_and_global_search() {
    let modules = ModulesManager::default();
    for (i, id) in Module::ALL.into_iter().enumerate() {
        assert_eq!(id as usize, i);
        assert_eq!(modules[id].name, format!("{id:?}"));
    }
    assert_eq!(
        Module::ALL.map(|id| modules[id].is_enabled()),
        [
            true, true, false, true, false, false, false, true, false, false, false, false, false,
            false, false
        ]
    );
    for (category, expected) in [
        (
            Category::App,
            &[Module::Watermark, Module::ArrayList, Module::StageManage][..],
        ),
        (Category::Misc, &[Module::ClickGui]),
        (
            Category::Render,
            &[
                Module::Crosshair,
                Module::Keystrokes,
                Module::Mouse,
                Module::Notifcation,
                Module::Lyrics,
                Module::DynamicIsLand,
                Module::HideRender,
            ],
        ),
        (Category::Other, &[Module::ProgramPlus, Module::Protection]),
        (Category::Web, &[Module::WebProtect, Module::AutoReply]),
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
    modules.watermark.mode.set("icon");
    assert_eq!(modules.post_tick(&mut redraw), 50);
    modules.toggle(Module::Watermark);
    assert_eq!(modules.post_tick(&mut redraw), u32::MAX);
    modules.toggle(Module::Watermark);
    modules.watermark.mode.set("text");
    modules.watermark.clock.set(false);
    assert_eq!(modules.post_tick(&mut redraw), u32::MAX);
    modules.watermark.clock.set(true);
    modules.toggle(Module::Watermark);
    assert_eq!(modules.post_tick(&mut redraw), u32::MAX);
    assert!(!redraw);
    for id in [Module::Keystrokes, Module::Mouse] {
        modules.toggle(id);
        assert_eq!(modules.post_tick(&mut redraw), 16);
        modules.toggle(id);
        assert_eq!(modules.post_tick(&mut redraw), u32::MAX);
    }
}

#[test]
fn binds_survive_restart_without_resetting_other_settings() {
    use crate::common::config::ClientConfig;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_INSERT;
    let file = std::env::temp_dir().join(format!("grass-binds-{}.ini", std::process::id()));
    let config = ClientConfig(file.clone());
    let mut modules = ModulesManager::default();
    modules.toggle(Module::Watermark);
    modules.set_bind(Module::ClickGui, None).unwrap();
    modules
        .set_bind(Module::Watermark, Some(VK_INSERT.0))
        .unwrap();
    modules.watermark.mode.set("icon");
    modules.watermark.size.set(83.);
    modules.watermark.clock.set(false);
    modules.watermark.seconds.set(false);
    modules.lyrics.color.set(0x710c96d4);
    modules.lyrics.size.set(135.);
    modules.lyrics.offset.set(-750.);
    modules.lyrics.translation.set(true);
    modules.lyrics.glow.set(true);
    assert!(!modules.island.noti.get());
    modules.island.noti.set(true);
    modules.stageManage.direction.set("right");
    modules.set_bind(Module::Lyrics, Some(0x75)).unwrap();
    let prefs = crate::common::config::Preferences::default();
    prefs.keepBackground.set(false);
    config.save(&modules, &prefs).unwrap();
    let mut restored = ModulesManager::default();
    let prefs = crate::common::config::Preferences::default();
    config.load(&mut restored, &prefs);
    assert!(!prefs.keepBackground.get());
    assert_eq!(restored.watermark.mode.get(), "icon");
    assert_eq!(restored.watermark.size.get(), 83.);
    assert!(!restored.watermark.clock.get());
    assert!(!restored.watermark.seconds.get());
    assert_eq!(restored[Module::Lyrics].bind.get(), Some(0x75));
    assert_eq!(restored.lyrics.color.get(), 0x710c96d4);
    assert_eq!(restored.lyrics.size.get(), 135.);
    assert_eq!(restored.lyrics.offset.get(), -750.);
    assert!(restored.lyrics.translation.get());
    assert!(restored.lyrics.glow.get());
    assert!(restored.island.noti.get());
    assert_eq!(restored.stageManage.direction.get(), "right");
    std::fs::write(
        &file,
        "LyricsColor=FFF7FF\nWatermarkMode=invalid\nClock24Hour=0\n",
    )
    .unwrap();
    config.load(&mut restored, &prefs);
    assert_eq!(restored.lyrics.color.get(), 0xfffff7ff);
    assert_eq!(restored.watermark.mode.get(), "icon");
    assert!(!restored.watermark.hour24.get());
    std::fs::remove_file(file).unwrap();
    assert_eq!(restored[Module::ClickGui].bind.get(), None);
    assert_eq!(restored[Module::Watermark].bind.get(), Some(VK_INSERT.0));
    assert!(!restored[Module::Watermark].is_enabled());
}

#[test]
fn sound_survives_notifications_being_turned_off() {
    let mut modules = ModulesManager::default();
    let mut redraw = false;
    modules.toggle(Module::Crosshair);
    modules.watermark.clock.set(false);
    assert_eq!(modules.pendingSound.take(), Some(false));
    assert_eq!(modules.post_tick(&mut redraw), 16);
    modules.toggle(Module::Notifcation);
    assert_eq!(modules.post_tick(&mut redraw), u32::MAX);
    modules.toggle(Module::Watermark);
    assert_eq!(modules.pendingSound.take(), Some(false));
    modules.toggle(Module::Watermark);
    assert_eq!(modules.pendingSound.take(), Some(true));
    assert_eq!(modules.post_tick(&mut redraw), u32::MAX);
    modules.toggle(Module::Notifcation);
    assert_eq!(modules.post_tick(&mut redraw), 16);
}

#[test]
fn module_values_are_shared_and_scoped() {
    use crate::common::value::Value;
    let modules = ModulesManager::default();
    for id in Module::ALL {
        let Some(Value::Bind(bind)) = modules[id].settings.get(modules[id].name) else {
            panic!()
        };
        assert_eq!(bind.get(), modules[id].bind.get());
    }
    let settings = &modules[Module::Lyrics].settings;
    assert!(settings.iter().map(|s| s.name).eq([
        "Bind",
        "Color",
        "Text size",
        "Time offset",
        "Translation",
        "Glow"
    ]));
    let Some(Value::Number(size)) = settings.get("LyricsSize") else {
        panic!()
    };
    size.set(137.);
    assert_eq!(modules.lyrics.size.get(), 135.);
    size.set(999.);
    assert_eq!(modules.lyrics.size.get(), 200.);
    size.set(f32::NAN);
    assert_eq!(modules.lyrics.size.get(), 200.);
    let Some(Value::Number(scale)) = modules[Module::Mouse].settings.get("InputScale") else {
        panic!()
    };
    scale.set(116.);
    let Some(Value::Number(keyboard)) = modules[Module::Keystrokes].settings.get("InputScale")
    else {
        panic!()
    };
    assert_eq!(keyboard.get(), 116.);
    assert_eq!(modules.input.scale.get(), 116.);
    assert!(settings.get("InputScale").is_none());
}

#[test]
fn every_module_shares_the_same_enabled_state_api() {
    let mut modules = ModulesManager::default();
    for id in Module::ALL {
        let initial = modules[id].is_enabled();
        modules.pendingSound = None;
        assert_eq!(modules.set_enabled(id, initial), None);
        assert_eq!(modules.pendingSound, None);
        if id == Module::ClickGui {
            assert_eq!(modules.toggle(id), ModuleEvent::OpenGui);
            assert!(!modules[id].is_enabled());
            continue;
        }
        assert_eq!(modules.toggle(id), ModuleEvent::RedrawHud);
        assert_eq!(modules[id].is_enabled(), !initial);
        assert_eq!(
            modules.set_enabled(id, initial),
            Some(ModuleEvent::RedrawHud)
        );
        assert_eq!(modules[id].is_enabled(), initial);
    }
}

#[test]
fn disabling_island_preserves_its_registered_bind() {
    let mut modules = ModulesManager::default();
    modules.set_bind(Module::DynamicIsLand, Some(65)).unwrap();
    modules.toggle(Module::DynamicIsLand);
    modules.island.hovered = true;
    modules.toggle(Module::DynamicIsLand);
    assert!(!modules.island.hovered);
    assert_eq!(modules[Module::DynamicIsLand].bind.get(), Some(65));
    modules.pressed(|_| false);
    assert_eq!(modules.pressed(|key| key == 65), [Module::DynamicIsLand]);
}
