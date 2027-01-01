use super::*;
use crate::{
    modules::{Category, Module},
    ui::{Action, ColorPart, Page, Ui},
    utility::drawing_utility::{Drawing, Fonts},
};
use skia_safe::{ImageInfo, Point};

#[test]
fn gpu_layers_and_input() -> Result<()> {
    let mut graphics = Graphics::new()?;
    let fonts = Fonts::load()?;
    let info = ImageInfo::new_n32_premul((1380, 906), None);
    let mut surface = gpu::surfaces::render_target(
        &mut graphics.context,
        gpu::Budgeted::No,
        &info,
        None,
        SurfaceOrigin::TopLeft,
        None,
        None,
        None,
    )
    .unwrap();
    let mut pixels = vec![0; info.compute_min_byte_size()];
    let mut ui = Ui::default();
    ui.modules.post_tick(&mut ui.redrawHud);
    let mut render = |ui: &mut Ui| {
        let canvas = surface.canvas();
        canvas.clear(Color::TRANSPARENT);
        canvas.save();
        canvas.scale((1.5, 1.5));
        let draw = Drawing {
            canvas,
            fonts: &fonts,
        };
        if ui.visible {
            ui.gui(&draw);
        } else if ui.modules[Module::DynamicIsLand].is_enabled() {
            let (face, transform) = ui.modules.island.frame(920.);
            canvas.concat(&transform);
            ui.island(&draw, face);
        } else {
            ui.hud(&draw, 920., 604.);
        }
        canvas.restore();
        assert!(surface.read_pixels(&info, &mut pixels, info.min_row_bytes(), (0, 0)));
        assert_eq!(pixels[3], 0);
        let alpha = |x: usize, y: usize| pixels[4 * (y * 1380 + x) + 3];
        if !ui.visible
            && ui.modules[Module::DynamicIsLand].is_enabled()
            && ui.modules.island.frame(920.).1.is_identity()
        {
            assert_eq!(alpha(690, 72), 255);
            if alpha(490, 80) == 255 {
                let bright = |x: usize, y: usize| pixels[4 * (y * 1380 + x)] > 150;
                assert!((440..470).any(|x| (60..100).any(|y| bright(x, y))));
                assert!((540..840).any(|x| (64..96).any(|y| bright(x, y))));
                assert!((895..945).any(|x| bright(x, 79)));
            } else {
                assert!(alpha(564, 46) < 100 && alpha(816, 46) < 100);
            }
        }
        if ui.visible && ui.detail.is_none() && ui.query.is_empty() && ui.pointer.x < 0. {
            assert_eq!(alpha(760, 767), alpha(760, 200));
        }
        if !ui.visible
            && ui.modules[Module::Notifcation].is_enabled()
            && ui.modules[Module::ArrayList].is_enabled()
        {
            assert!(pixels[4 * (850 * 1380 + 1200) + 3] > 100);
        }
        if !ui.visible && ui.modules[Module::ArrayList].is_enabled() {
            let count = Module::ALL
                .into_iter()
                .filter(|&id| id != Module::ArrayList && ui.modules[id].is_enabled())
                .count();
            let mut last = usize::MAX;
            for row in 0..count {
                let y = 48 + 42 * row;
                let width = (1080..1362)
                    .filter(|&x| pixels[4 * (y * 1380 + x) + 3] > 0)
                    .count();
                assert!(width > 30 && width <= last);
                last = width;
            }
        }
        if ui.visible {
            assert!(pixels[4 * (310 * 1380 + 640) + 3] > 128);
        }
        (
            pixels[4 * (55 * 1380 + 110) + 3],
            pixels[4 * (453 * 1380 + 699) + 3],
            pixels.iter().all(|&v| v == 0),
            pixels
                .chunks_exact(4)
                .map(|pixel| pixel[3] as u64)
                .sum::<u64>(),
        )
    };
    let hit = |ui: &mut Ui, x, y| {
        ui.pointer = Point::new(x, y);
        ui.hit().map(|region| region.action)
    };
    ui.activate(Action::Toggle(Module::ClickGui));
    render(&mut ui);
    assert_eq!(
        hit(&mut ui, 760., 147.),
        Some(Action::Options(Module::Crosshair))
    );
    assert_eq!(
        hit(&mut ui, 760., 403.),
        Some(Action::Options(Module::Lyrics))
    );
    assert_eq!(
        hit(&mut ui, 835., 469.),
        Some(Action::Toggle(Module::DynamicIsLand))
    );
    assert_eq!(
        hit(&mut ui, 835., 535.),
        Some(Action::Toggle(Module::HideRender))
    );
    ui.activate(Action::Options(Module::Lyrics));
    ui.pointer = Point::new(-1., -1.);
    render(&mut ui);
    assert_eq!(
        hit(&mut ui, 430., 305.),
        Some(Action::Picker("LyricsColor", ColorPart::Palette))
    );
    assert_eq!(hit(&mut ui, 517., 396.), Some(Action::Slider("LyricsSize")));
    assert_eq!(
        hit(&mut ui, 517., 449.),
        Some(Action::Slider("LyricsOffset"))
    );
    assert_eq!(
        hit(&mut ui, 838., 488.),
        Some(Action::Switch("LyricsTranslation"))
    );
    assert_eq!(hit(&mut ui, 838., 541.), Some(Action::Switch("LyricsGlow")));
    assert_eq!(
        hit(&mut ui, 730., 271.),
        Some(Action::Picker("LyricsColor", ColorPart::Hue))
    );
    assert_eq!(
        hit(&mut ui, 730., 329.),
        Some(Action::Picker("LyricsColor", ColorPart::Alpha))
    );
    let original = ui.modules.lyrics.color.get();
    let drag = |ui: &mut Ui, x, y, tx, ty| {
        ui.pointer = Point::new(x, y);
        ui.held = ui.hit();
        ui.pointer = Point::new(tx, ty);
        ui.move_slider();
        ui.held = None;
    };
    drag(&mut ui, 730., 329., 739., 329.);
    assert_eq!(ui.modules.lyrics.color.get(), 0x80f1f7ff);
    drag(&mut ui, 430., 305., 600., 400.);
    assert_eq!(ui.modules.lyrics.color.get(), 0x80000000);
    drag(&mut ui, 730., 271., 739., 271.);
    drag(&mut ui, 430., 305., 600., 110.);
    assert_eq!(ui.modules.lyrics.color.get(), 0x8000ffff);
    assert!(ui.configChanged && ui.redrawHud);
    ui.modules.lyrics.color.set(original);
    ui.activate(Action::Options(Module::Crosshair));
    render(&mut ui);
    assert_eq!(hit(&mut ui, 813., 205.), Some(Action::Bind));
    assert_eq!(
        hit(&mut ui, 517., 417.),
        Some(Action::Slider("CrosshairLength"))
    );
    ui.activate(Action::Back);
    for (page, module) in [
        (Page::Category(Category::App), Some(Module::Watermark)),
        (Page::Category(Category::Other), Some(Module::ProgramPlus)),
        (Page::Category(Category::Web), Some(Module::WebProtect)),
        (Page::Category(Category::Misc), Some(Module::ClickGui)),
    ] {
        ui.activate(Action::Tab(page));
        ui.pointer = Point::new(-1., -1.);
        render(&mut ui);
        assert_eq!(hit(&mut ui, 835., 147.), module.map(Action::Toggle));
        if module == Some(Module::ProgramPlus) {
            ui.activate(Action::Options(Module::ProgramPlus));
            render(&mut ui);
            assert_eq!(
                hit(&mut ui, 830., 291.),
                Some(Action::Switch("PowerToysSearch"))
            );
            assert!(ui.modules.programPlus.powerToysSearch.get());
            ui.activate(Action::Switch("PowerToysSearch"));
            assert!(!ui.modules.programPlus.powerToysSearch.get());
            assert!(!ui.modules[Module::ProgramPlus].is_enabled());
            ui.activate(Action::Switch("PowerToysSearch"));
            ui.activate(Action::Back);
        }
        if module == Some(Module::WebProtect) {
            for (x, y, expected) in [
                (760., 143., Action::Options(Module::WebProtect)),
                (845., 291., Action::List("WebProtectProfiles")),
                (803., 525., Action::EditItem(None)),
                (505., 143., Action::Text("folder")),
                (805., 525., Action::SaveItem),
                (780., 143., Action::EditItem(Some(0))),
                (690., 525., Action::CancelItem),
                (840., 143., Action::RemoveItem(0)),
                (175., 63., Action::Back),
                (175., 63., Action::Back),
            ] {
                assert_eq!(hit(&mut ui, x, y), Some(expected));
                ui.activate(expected);
                if let Action::Text(_) = expected {
                    let text = r"C:\Browser\Default";
                    for c in text.chars() {
                        ui.activate(Action::Input(c));
                    }
                }
                render(&mut ui);
            }
        }
    }
    ui.activate(Action::Tab(Page::Category(Category::App)));
    ui.activate(Action::Options(Module::Watermark));
    render(&mut ui);
    assert_eq!(
        hit(&mut ui, 830., 365.),
        Some(Action::Switch("WatermarkClock"))
    );
    assert_eq!(
        hit(&mut ui, 830., 439.),
        Some(Action::Switch("ClockSeconds"))
    );
    assert_eq!(
        hit(&mut ui, 830., 513.),
        Some(Action::Switch("Clock24Hour"))
    );
    ui.activate(Action::Switch("WatermarkClock"));
    render(&mut ui);
    assert_eq!(hit(&mut ui, 830., 439.), None);
    assert_eq!(hit(&mut ui, 830., 513.), None);
    ui.activate(Action::Switch("WatermarkClock"));
    assert_eq!(
        hit(&mut ui, 830., 291.),
        Some(Action::Select("WatermarkMode", "icon"))
    );
    ui.redrawHud = false;
    ui.configChanged = false;
    ui.activate(Action::Select("WatermarkMode", "icon"));
    render(&mut ui);
    assert!(ui.redrawHud && ui.configChanged);
    assert_eq!(
        hit(&mut ui, 515., 379.),
        Some(Action::Slider("WatermarkSize"))
    );
    assert_eq!(hit(&mut ui, 830., 439.), None);
    assert_eq!(hit(&mut ui, 830., 513.), None);
    assert_eq!(
        hit(&mut ui, 745., 291.),
        Some(Action::Select("WatermarkMode", "text"))
    );
    ui.activate(Action::Select("WatermarkMode", "text"));
    ui.activate(Action::Back);
    for c in "ClickGUI".chars() {
        ui.activate(Action::Input(c));
    }
    render(&mut ui);
    assert_eq!(
        hit(&mut ui, 835., 147.),
        Some(Action::Toggle(Module::ClickGui))
    );
    assert_eq!(hit(&mut ui, 72., 451.), Some(Action::Tab(Page::Theme)));
    ui.activate(Action::Tab(Page::Theme));
    ui.pointer = Point::new(-1., -1.);
    render(&mut ui);
    assert_eq!(hit(&mut ui, 675., 131.), Some(Action::Accent(1)));
    assert_eq!(
        hit(&mut ui, 517., 296.),
        Some(Action::Slider("TiltStrength"))
    );
    ui.activate(Action::Tab(Page::Profiles));
    ui.pointer = Point::new(-1., -1.);
    render(&mut ui);
    assert_eq!(hit(&mut ui, 760., 143.), Some(Action::Tab(Page::Ai)));
    assert_eq!(
        hit(&mut ui, 838., 217.),
        Some(Action::Switch("KeepBackground"))
    );
    assert_eq!(hit(&mut ui, 838., 291.), Some(Action::Switch("ForceAdmin")));
    for y in [360., 439., 518.] {
        assert_eq!(hit(&mut ui, 512., y), None);
    }
    ui.activate(Action::Toggle(Module::Keystrokes));
    ui.activate(Action::Toggle(Module::Mouse));
    ui.activate(Action::Tab(Page::Category(Category::Render)));
    ui.activate(Action::Options(Module::Keystrokes));
    render(&mut ui);
    assert_eq!(hit(&mut ui, 540., 305.), Some(Action::Slider("InputScale")));
    ui.held = ui.hit();
    ui.pointer.x = 900.;
    ui.move_slider();
    assert_eq!(ui.modules.input.scale.get(), 150.);
    ui.held = None;
    ui.activate(Action::Back);
    ui.pointer = Point::new(-1., -1.);
    render(&mut ui);
    ui.activate(Action::Hide);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let (watermark, crosshair, ..) = render(&mut ui);
    assert!(watermark > 0 && crosshair > 0);
    ui.activate(Action::Toggle(Module::Crosshair));
    ui.modules.toggle(Module::Notifcation);
    assert_eq!(render(&mut ui).1, 0);
    for id in Module::ALL {
        if ui.modules[id].is_enabled() {
            ui.activate(Action::Toggle(id));
        }
    }
    assert!(render(&mut ui).2);
    ui.activate(Action::Toggle(Module::Watermark));
    let with_clock = render(&mut ui).3;
    ui.modules.watermark.clock.set(false);
    let text = render(&mut ui).3;
    assert!(with_clock > text && text > 0);
    ui.modules.watermark.mode.set("icon");
    ui.modules.watermark.size.set(32.);
    let small = render(&mut ui);
    assert!(small.0 == 0 && small.3 > 0);
    ui.modules.watermark.size.set(64.);
    assert!(render(&mut ui).3 > small.3 * 3);
    ui.activate(Action::Toggle(Module::Watermark));
    ui.activate(Action::Toggle(Module::DynamicIsLand));
    let idle = render(&mut ui).3;
    assert!(idle > 0);
    ui.redrawHud = false;
    ui.modules.lyrics.sample_text(true);
    ui.modules.post_tick(&mut ui.redrawHud);
    assert!(ui.modules.island.dirty && !ui.redrawHud);
    assert_eq!(render(&mut ui).3, idle);
    ui.modules.island.tick(
        &ui.modules.lyrics,
        std::time::Instant::now() + std::time::Duration::from_millis(500),
    );
    let playing = render(&mut ui).3;
    assert!(playing > idle * 2);
    ui.activate(Action::Toggle(Module::Lyrics));
    ui.activate(Action::Toggle(Module::Lyrics));
    ui.modules.post_tick(&mut ui.redrawHud);
    assert_eq!(render(&mut ui).3, playing);
    ui.modules.lyrics.sample_text(false);
    assert!(ui.modules.post_tick(&mut ui.redrawHud) <= 16);
    assert_eq!(render(&mut ui).3, playing);
    let now = std::time::Instant::now();
    ui.modules.island.tick(
        &ui.modules.lyrics,
        now + std::time::Duration::from_millis(150),
    );
    let turning = render(&mut ui).3;
    assert!(turning > 0 && turning < playing);
    ui.modules.island.tick(
        &ui.modules.lyrics,
        now + std::time::Duration::from_millis(500),
    );
    assert_eq!(render(&mut ui).3, idle);
    ui.activate(Action::Toggle(Module::DynamicIsLand));
    assert!(render(&mut ui).2);
    ui.activate(Action::Toggle(Module::Lyrics));
    ui.modules.lyrics.sample_text(false);
    ui.modules.post_tick(&mut ui.redrawHud);
    ui.modules.lyrics.translation.set(true);
    let normal = render(&mut ui).3;
    assert!(normal > 0);
    ui.modules.lyrics.glow.set(true);
    let glow = render(&mut ui).3;
    assert!(glow > normal);
    ui.modules.lyrics.color.set_alpha(128);
    let dimmed = render(&mut ui).3;
    assert!(dimmed > 0 && dimmed < glow);
    ui.modules.lyrics.color.set_alpha(0);
    assert!(render(&mut ui).2);
    ui.modules.lyrics.color.set_alpha(255);
    ui.modules.lyrics.offset.set(2000.);
    assert!(render(&mut ui).2);
    ui.modules.lyrics.offset.set(-3000.);
    assert!(render(&mut ui).2);
    ui.activate(Action::Toggle(Module::Lyrics));
    assert!(render(&mut ui).2);
    ui.activate(Action::Toggle(Module::ClickGui));
    for id in Module::ALL {
        ui.activate(Action::Options(id));
        ui.pointer = Point::new(-1., -1.);
        render(&mut ui);
        assert_eq!(
            hit(
                &mut ui,
                780.,
                if id == Module::Lyrics {
                    185.
                } else if id == Module::AutoReply {
                    250.
                } else {
                    215.
                }
            ),
            Some(Action::Bind)
        );
        if id == Module::ClickGui {
            assert_eq!(hit(&mut ui, 848., 217.), Some(Action::ClearBind));
        }
        ui.activate(Action::Back);
    }
    use crate::common::{config::ClientConfig, value::NumberValue};
    let speed = ui.preferences.profiles.register(
        "TestSpeed",
        "Animation speed",
        NumberValue::new(0.3, 0.1..=0.5, 0.1, ""),
    );
    ui.activate(Action::Tab(Page::Profiles));
    ui.pointer = Point::new(-1., -1.);
    render(&mut ui);
    assert_eq!(hit(&mut ui, 700., 365.), Some(Action::Slider("TestSpeed")));
    ui.held = ui.hit();
    ui.move_slider();
    ui.held = None;
    assert_eq!(speed.to_string(), "0.4");
    let file = std::env::temp_dir().join(format!("grass-settings-{}.ini", std::process::id()));
    let config = ClientConfig(file.clone());
    config.save(&ui.modules, &ui.preferences)?;
    speed.set(0.1);
    config.load(&mut ui.modules, &ui.preferences);
    std::fs::remove_file(file)?;
    assert_eq!(speed.to_string(), "0.4");
    Ok(())
}

#[test]
fn menu_reopens_after_present() -> Result<()> {
    use windows::{Win32::UI::WindowsAndMessaging::*, core::w};
    let mut graphics = Graphics::new()?;
    let fonts = Fonts::load()?;
    let mut ui = Ui::default();
    ui.activate(Action::Toggle(Module::ClickGui));
    ui.activate(Action::Options(Module::Lyrics));
    unsafe {
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("Grass test"),
            WS_POPUP,
            -30000,
            -30000,
            920,
            604,
            None,
            None,
            None,
            None,
        )?;
        let mut menu = graphics.layer(window, 920, 604)?;
        for _ in 0..12 {
            assert!(!IsWindowVisible(window).as_bool());
            let before = menu.swap.GetLastPresentCount()?;
            graphics.draw(&mut menu, 1., |canvas| {
                ui.gui(&Drawing {
                    canvas,
                    fonts: &fonts,
                })
            })?;
            graphics.commit()?;
            assert!(menu.swap.GetLastPresentCount()? > before);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            assert!(IsWindowVisible(window).as_bool());
            let _ = ShowWindow(window, SW_HIDE);
        }
        drop(menu);
        DestroyWindow(window)?;
    }
    Ok(())
}
