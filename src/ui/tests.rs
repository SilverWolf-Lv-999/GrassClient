use super::*;

#[test]
fn module_switches_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let config = ClientConfig(dir.path().join("binds.ini"));
    let mut ui = Ui::default();
    ui.activate(Action::Toggle(Module::Watermark));
    assert!(ui.configChanged);
    ui.configChanged = false;
    ui.modules.set_bind(Module::Keystrokes, Some(65)).unwrap();
    ui.poll_binds(|_| false);
    ui.poll_binds(|key| key == 65);
    assert!(ui.configChanged);
    config.save(&ui.modules, &ui.preferences).unwrap();

    let mut restored = Ui::default();
    restored.load_config(&config);
    assert!(!restored.modules[Module::Watermark].is_enabled());
    assert!(restored.modules[Module::Keystrokes].is_enabled());
    assert_eq!(restored.modules.post_tick(&mut false), 16);
    assert_eq!(restored.modules.pendingSound, None);
    assert!(!restored.configChanged);
    assert_eq!(restored.transitions[Module::Watermark as usize], 0.);
    assert_eq!(restored.transitions[Module::Keystrokes as usize], 1.);
}

#[test]
fn edit_profile_list_and_discard_invalid_drafts() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut ui = Ui::default();
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Options(Module::WebProtect));
    ui.activate(Action::List("WebProtectProfiles"));
    let Some(Value::List(profiles)) = ui.modules[Module::WebProtect]
        .settings
        .get("WebProtectProfiles")
        .cloned()
    else {
        panic!()
    };
    ui.activate(Action::EditItem(None));
    ui.activate(Action::SaveItem);
    assert!(ui.bindError.is_some());
    assert!(profiles.rows().is_empty());
    ui.activate(Action::Text("folder"));
    ui.poll_binds(|key| key == VK_INSERT.0);
    assert!(ui.visible);
    for c in r"C:\中文\Tst".chars() {
        ui.activate(Action::Input(c));
    }
    assert!(ui.text_key(VK_LEFT.0));
    assert!(ui.text_key(VK_LEFT.0));
    ui.activate(Action::Input('e'));
    assert!(ui.text_key(VK_TAB.0));
    assert!(!ui.configChanged);
    ui.activate(Action::SaveItem);
    assert!(ui.configChanged);
    assert_eq!(
        profiles.json(),
        serde_json::json!([{"folder":r"C:\中文\Test"}])
    );
    ui.activate(Action::EditItem(Some(0)));
    ui.activate(Action::Text("folder"));
    ui.activate(Action::Input('\u{1}'));
    ui.activate(Action::Input('x'));
    ui.activate(Action::Back);
    assert_eq!(profiles.json()[0]["folder"], r"C:\中文\Test");
    ui.activate(Action::RemoveItem(0));
    assert!(profiles.rows().is_empty());
    ui.activate(Action::Back);
    assert_eq!(ui.detail, Some(Module::WebProtect));
}

#[test]
fn mixed_list_values_round_trip_and_paginate() {
    use crate::common::value::{ListValue, NumberValue, StringValue};
    let list = ListValue::new(
        || {
            let mut row = Settings::default();
            row.register("name", "Name", StringValue::default());
            row.register("amount", "Amount", NumberValue::new(2., 0.0..=10., 0.5, ""));
            row.register("active", "Active", BooleanValue::new(true));
            row
        },
        |_| Ok(()),
    );
    let mut editor = list::Editor::new(list.clone());
    for i in 0..6 {
        editor.activate(Action::EditItem(None)).unwrap();
        let draft = editor.draft.as_ref().unwrap();
        let Some(Value::String(name)) = draft.get("name") else {
            panic!()
        };
        name.set(format!("item={i}\n"));
        let Some(Value::Number(number)) = draft.get("amount") else {
            panic!()
        };
        number.set(i as f32 + 0.4);
        editor.activate(Action::SaveItem).unwrap();
    }
    let data = list.json();
    assert_eq!(
        data[5],
        serde_json::json!({"name":"item=5\n","amount":5.5,"active":true})
    );
    editor.activate(Action::RemoveItem(5)).unwrap();
    assert_eq!(list.rows().len(), 5);
    list.restore(data.as_array().unwrap().clone()).unwrap();
    assert_eq!(list.json(), data);
}

#[test]
fn click_gui_releases_itself_without_closing_the_window() {
    let mut ui = Ui::default();
    assert_eq!(ui.modules[Module::ClickGui].category, Category::Misc);
    for module in Module::ALL {
        if module != Module::ClickGui {
            ui.activate(Action::Toggle(module));
        }
        let before = Module::ALL.map(|id| ui.modules[id].is_enabled());
        for _ in 0..2 {
            ui.activate(Action::Toggle(Module::ClickGui));
            assert!(ui.visible);
            assert!(!ui.modules[Module::ClickGui].is_enabled());
            assert_eq!(Module::ALL.map(|id| ui.modules[id].is_enabled()), before);
        }
        ui.activate(Action::Hide);
        assert!(!ui.visible);
    }
}

#[test]
fn settings_update_module_state_and_hud_independently() {
    let mut ui = Ui::default();
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Options(Module::Crosshair));
    ui.activate(Action::Switch("CrosshairCenterDot"));
    assert!(ui.modules.crosshair.centerDot.get());
    ui.activate(Action::Options(Module::Watermark));
    ui.activate(Action::Switch("ClockSeconds"));
    assert!(!ui.modules.watermark.seconds.get());
    ui.dirty = false;
    ui.redrawHud = false;
    ui.modules.post_tick(&mut ui.redrawHud);
    assert!(ui.redrawHud);
    assert!(!ui.dirty);
    ui.redrawHud = false;
    ui.activate(Action::Tab(Page::Theme));
    ui.activate(Action::Switch("PanelTilt"));
    assert!(!ui.preferences.tiltEnabled.get());
    assert!(!ui.redrawHud);
}

#[test]
fn ai_page_exposes_custom_endpoint_and_persists_provider_settings() {
    let dir = tempfile::tempdir().unwrap();
    let config = ClientConfig(dir.path().join("binds.ini"));
    let mut ui = Ui::default();
    ui.activate(Action::Tab(Page::Ai));
    ui.activate(Action::Select("AIProvider", "DeepSeek"));
    assert_eq!(ui.preferences.ai.model.get(), "deepseek-chat");
    assert!(
        !ui.preferences
            .ai
            .settings
            .visible()
            .any(|setting| setting.key == "AIApiEndpoint")
    );
    ui.activate(Action::Select("AIProvider", "Custom"));
    assert!(
        ui.preferences
            .ai
            .settings
            .visible()
            .any(|setting| setting.key == "AIApiEndpoint")
    );
    ui.preferences.ai.apiKey.set("test-key");
    ui.preferences.ai.model.set("custom-model");
    ui.preferences.ai.apiEndpoint.set("https://example.com/v1");
    config.save(&ui.modules, &ui.preferences).unwrap();
    let mut restored = Ui::default();
    restored.load_config(&config);
    assert_eq!(restored.preferences.ai.provider.get(), "Custom");
    assert_eq!(restored.preferences.ai.apiKey.get(), "test-key");
    assert_eq!(restored.preferences.ai.model.get(), "custom-model");
    assert_eq!(
        restored.preferences.ai.apiEndpoint.get(),
        "https://example.com/v1"
    );
}

#[test]
fn capture_rebind_clear_and_cancel() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut ui = Ui::default();
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Options(Module::Mouse));
    ui.activate(Action::Bind);
    ui.bind_key(VK_INSERT.0);
    assert!(ui.binding && ui.bindError.is_some());
    assert_eq!(ui.modules[Module::Mouse].bind.get(), None);
    ui.bind_key(VK_F8.0);
    assert!(!ui.binding);
    ui.poll_binds(|key| key == VK_F8.0);
    assert!(!ui.modules[Module::Mouse].is_enabled());
    ui.poll_binds(|_| false);
    for _ in 0..3 {
        ui.poll_binds(|key| key == VK_F8.0);
        assert!(ui.modules[Module::Mouse].is_enabled());
    }
    ui.activate(Action::Bind);
    ui.bind_key(VK_ESCAPE.0);
    assert_eq!(ui.modules[Module::Mouse].bind.get(), Some(VK_F8.0));
    ui.activate(Action::Bind);
    ui.bind_key(VK_F9.0);
    ui.poll_binds(|_| false);
    ui.poll_binds(|key| key == VK_F8.0);
    assert!(ui.modules[Module::Mouse].is_enabled());
    ui.activate(Action::Bind);
    ui.bind_key(VK_DELETE.0);
    assert_eq!(ui.modules[Module::Mouse].bind.get(), None);
    ui.activate(Action::Options(Module::ClickGui));
    ui.activate(Action::ClearBind);
    assert!(!ui.modules.has_binds());
}

#[test]
fn search_and_capture_suppress_hotkeys() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut ui = Ui::default();
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Search);
    ui.poll_binds(|key| key == VK_INSERT.0);
    assert!(ui.visible);
    ui.poll_binds(|_| false);
    ui.activate(Action::Options(Module::Watermark));
    ui.activate(Action::Bind);
    ui.poll_binds(|key| key == VK_INSERT.0);
    assert!(ui.visible && ui.binding);
    ui.bind_key(VK_ESCAPE.0);
    ui.poll_binds(|_| false);
    ui.poll_binds(|key| key == VK_INSERT.0);
    assert!(!ui.visible);
    ui.poll_binds(|_| false);
    ui.poll_binds(|key| key == VK_INSERT.0);
    assert!(ui.visible && !ui.modules[Module::ClickGui].is_enabled());
}

#[test]
fn right_shift_is_distinct_and_can_reopen_click_gui() {
    use crate::utility::input_utility::{key_name, message_key};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let right = message_key(VK_SHIFT.0, 0x36 << 16);
    let left = message_key(VK_SHIFT.0, 0x2a << 16);
    assert_eq!(right, VK_RSHIFT.0);
    assert_eq!(message_key(VK_PROCESSKEY.0, 0x36 << 16), right);
    assert_eq!(message_key(VK_SHIFT.0, 0x136 << 16), right);
    assert_eq!(left, VK_LSHIFT.0);
    assert_eq!(key_name(right), "Right Shift");
    assert_eq!(key_name(left), "Left Shift");
    let mut ui = Ui::default();
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Options(Module::ClickGui));
    ui.activate(Action::Bind);
    ui.bind_key(right);
    ui.poll_binds(|key| key == right);
    assert!(ui.visible);
    ui.poll_binds(|key| key == left);
    assert!(ui.visible);
    ui.poll_binds(|key| key == right);
    assert!(!ui.visible);
    ui.poll_binds(|_| false);
    ui.poll_binds(|key| key == right);
    assert!(ui.visible);
}

#[test]
fn close_respects_background_setting() {
    let mut ui = Ui::default();
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Close);
    assert!(!ui.visible && !ui.exitRequested);
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Tab(Page::Profiles));
    ui.activate(Action::Switch("KeepBackground"));
    assert!(!ui.preferences.keepBackground.get() && ui.configChanged);
    ui.activate(Action::Hide);
    assert!(!ui.exitRequested);
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Close);
    assert!(ui.exitRequested);
}

#[test]
fn force_admin_switch_is_on_profiles_page_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let config = ClientConfig(dir.path().join("binds.ini"));
    let mut ui = Ui::default();
    ui.activate(Action::Tab(Page::Profiles));
    assert!(
        ui.preferences
            .profiles
            .visible()
            .any(|setting| setting.key == "ForceAdmin" && setting.name == "Force Admin")
    );
    assert!(!ui.preferences.forceAdmin.get());
    ui.activate(Action::Switch("ForceAdmin"));
    assert!(ui.preferences.forceAdmin.get());
    assert!(ui.forceAdminPending);
    assert!(ui.configChanged);
    config.save(&ui.modules, &ui.preferences).unwrap();

    let mut restored = Ui::default();
    restored.load_config(&config);
    assert!(restored.preferences.forceAdmin.get());
    assert!(!restored.forceAdminPending);
}

#[test]
fn animated_navigation_and_slider_tracking_settle() {
    use crate::utility::drawing_utility::{Drawing, Fonts};
    let mut surface = skia_safe::surfaces::raster_n32_premul((920, 604)).unwrap();
    let fonts = Fonts::load().unwrap();
    let mut frame = |ui: &mut Ui| {
        ui.lastFrame = Instant::now() - std::time::Duration::from_millis(16);
        let canvas = surface.canvas();
        canvas.save();
        ui.gui(&Drawing {
            canvas,
            fonts: &fonts,
        });
        canvas.restore();
    };
    let mut ui = Ui::default();
    ui.preferences.tiltEnabled.set(false);
    frame(&mut ui);
    let start = ui.tabCenter.unwrap();
    ui.activate(Action::Tab(Page::Profiles));
    frame(&mut ui);
    assert!(ui.tabCenter.unwrap() > start);
    ui.activate(Action::Tab(Page::Theme));
    frame(&mut ui);
    assert!(ui.pageProgress > 0. && ui.pageProgress < 1. && ui.dirty);
    let action = Action::Slider("PanelOpacity");
    let slider = *ui
        .controls
        .regions
        .iter()
        .find(|r| r.action == action)
        .unwrap();
    let position = |ui: &Ui| ui.controls.states[&action].position.x;
    let original = position(&ui);
    ui.held = Some(slider);
    ui.pointer = slider.bounds.center();
    ui.activate(action);
    assert_eq!(ui.preferences.opacity.get(), 80.);
    frame(&mut ui);
    let intermediate = position(&ui);
    assert!(intermediate > 0.5 && intermediate < original);
    ui.pointer.x = slider.bounds.left + slider.bounds.width() * 0.91;
    ui.move_slider();
    assert_eq!(ui.preferences.opacity.get(), 96.);
    frame(&mut ui);
    assert!(position(&ui) > intermediate && position(&ui) < 0.91);
    for _ in 0..16 {
        frame(&mut ui);
    }
    assert!((position(&ui) - 0.91).abs() < 0.0001);
    ui.held = None;
    for _ in 0..32 {
        frame(&mut ui);
        if !ui.dirty {
            break;
        }
    }
    assert_eq!(position(&ui), 0.9);
    assert_eq!(ui.pageProgress, 1.);
    assert!(!ui.dirty);
}
