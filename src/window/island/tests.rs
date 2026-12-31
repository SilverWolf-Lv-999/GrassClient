use super::*;
use crate::ui::Action;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{LRESULT, POINT, RECT},
    Graphics::Gdi::GetWindowRgnBox,
    System::LibraryLoader::GetModuleHandleW,
};

#[test]
fn island_handles_input_only_inside_the_visible_capsule() -> Result<()> {
    let mut graphics = Graphics::new()?;
    let fonts = Fonts::load()?;
    let mut ui = Ui::default();
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = w!("GrassClient.IslandTest");
        assert_ne!(
            RegisterClassW(&WNDCLASSW {
                style: CS_DBLCLKS,
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(crate::window::procedure),
                ..Default::default()
            }),
            0
        );
        let mut island = IslandWindow::new(class, instance)?;
        let hwnd = island.hwnd;
        assert!(!IsWindowVisible(hwnd).as_bool());
        assert!(IsWindowEnabled(hwnd).as_bool());
        assert_eq!(
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0,
            0
        );
        assert_eq!(
            SendMessageW(hwnd, WM_MOUSEACTIVATE, None, None),
            LRESULT(MA_NOACTIVATE as isize)
        );
        let mut bounds = RECT::default();
        ui.activate(Action::Toggle(Module::DynamicIsLand));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(IsWindowVisible(hwnd).as_bool());
        let mut stage = RECT::default();
        GetWindowRect(hwnd, &mut stage)?;
        GetWindowRgnBox(hwnd, &mut bounds);
        assert_eq!(
            (
                stage.left + bounds.left,
                stage.top + bounds.top,
                stage.left + bounds.right,
                stage.top + bounds.bottom
            ),
            (395, 30, 565, 66)
        );
        let hit = |x, y| WindowFromPoint(POINT { x, y }) == hwnd;
        assert!(hit(480, 48));
        assert!(!hit(396, 31) && !hit(480, 69));
        let pointer = ui.pointer;
        island.mouse(&mut ui, WM_MOUSEMOVE);
        assert!(ui.modules.island.hovered && ui.modules.island.dirty);
        island.mouse(&mut ui, WM_LBUTTONDOWN);
        assert!(ui.modules.island.pressed);
        island.mouse(&mut ui, WM_LBUTTONUP);
        assert!(!ui.modules.island.pressed);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        island.mouse(&mut ui, WM_RBUTTONDBLCLK);
        island.mouse(&mut ui, WM_RBUTTONUP);
        assert!(!ui.modules.island.tick(&ui.modules.lyrics, start));
        for ms in [0, 500] {
            island.mouse(&mut ui, WM_LBUTTONDBLCLK);
            assert!(ui.modules.island.pressed);
            island.mouse(&mut ui, WM_LBUTTONUP);
            assert!(ui.modules.island.tick(&ui.modules.lyrics, at(ms)));
            assert!(!ui.modules.island.tick(&ui.modules.lyrics, at(ms + 420)));
            island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
            assert_eq!(hit(480, 145), ms == 0);
            assert!(!hit(480, 160));
        }
        island.mouse(&mut ui, WM_LBUTTONDBLCLK);
        island.mouse(&mut ui, WM_LBUTTONUP);
        ui.modules.island.tick(&ui.modules.lyrics, at(1000));
        ui.modules.island.tick(&ui.modules.lyrics, at(1420));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(hit(480, 145));
        island.mouse(&mut ui, crate::window::WM_MOUSELEAVE);
        assert!(!ui.modules.island.hovered);
        ui.modules.island.tick(&ui.modules.lyrics, at(1500));
        assert!(!ui.modules.island.tick(&ui.modules.lyrics, at(2999)));
        assert!(ui.modules.island.tick(&ui.modules.lyrics, at(3000)));
        ui.modules.island.tick(&ui.modules.lyrics, at(3420));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(hit(480, 48) && !hit(480, 145));
        assert_eq!(ui.pointer, pointer);
        ui.modules.lyrics.sample_text(true);
        ui.modules.post_tick(&mut ui.redrawHud);
        ui.modules.island.tick(
            &ui.modules.lyrics,
            Instant::now() + Duration::from_millis(500),
        );
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(hit(330, 53) && !hit(301, 31));
        ui.modules.lyrics.sample_text(false);
        ui.modules.post_tick(&mut ui.redrawHud);
        let start = Instant::now();
        ui.modules
            .island
            .tick(&ui.modules.lyrics, start + Duration::from_millis(155));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        let (face, transform) = ui.modules.island.frame(960.);
        let center = transform.map_point((face.center_x(), face.center_y()));
        assert!(center.x < 480. && hit(center.x.round() as i32, 53));
        assert!(!hit(270, 53) && !hit(650, 53));
        ui.modules
            .island
            .tick(&ui.modules.lyrics, start + Duration::from_millis(500));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(!hit(330, 53) && hit(480, 48));
        ui.modules.island.sample_notifications(3);
        let start = Instant::now() + Duration::from_secs(1);
        ui.modules.island.tick(&ui.modules.lyrics, start);
        for ms in [40, 100, 180, 190, 200, 270, 360] {
            ui.modules
                .island
                .tick(&ui.modules.lyrics, start + Duration::from_millis(ms));
            island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
            GetWindowRect(hwnd, &mut bounds)?;
            assert_eq!(bounds, stage);
            assert!(hit(400, 48) && hit(560, 48));
            assert!(!hit(480, 20) && !hit(250, 50));
        }
        ui.modules
            .island
            .tick(&ui.modules.lyrics, start + Duration::from_millis(400));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(hit(480, 134) && hit(270, 85));
        assert!(!hit(260, 134) && !hit(480, 140));
        assert!(island.banner.is_some());
        let frame = island.frame;
        ui.redrawHud = false;
        ui.modules.island.scroll(-120);
        for ms in [500, 540, 580, 630, 700, 800] {
            ui.modules
                .island
                .tick(&ui.modules.lyrics, start + Duration::from_millis(ms));
            assert_eq!(ui.modules.island.dirty, ms != 500);
            island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
            assert_eq!(island.frame, frame);
            assert!(!ui.redrawHud);
            assert!(hit(290, 43) && hit(480, 134));
        }
        ui.activate(Action::Toggle(Module::DynamicIsLand));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(island.banner.is_none() && ui.modules.island.noti.get());
        assert!(!IsWindowVisible(hwnd).as_bool());
        ui.activate(Action::Toggle(Module::DynamicIsLand));
        island.update(&mut ui, &mut graphics, &fonts, 1440, 1.5)?;
        GetWindowRgnBox(hwnd, &mut bounds);
        assert_eq!(
            (
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top
            ),
            (45, 255, 54)
        );
        island.hide();
        DestroyWindow(hwnd)?;
        UnregisterClassW(class, Some(instance))?;
    }
    Ok(())
}
