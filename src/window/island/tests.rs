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
        {
            use crate::common::prompt::{Answer, Form, Request};
            use std::sync::mpsc;
            let (reply, answers) = mpsc::channel();
            let request = |id| Request {
                id,
                app: "测试".into(),
                icon: None,
                reply: reply.clone(),
                form: Form {
                    question: "选择一个选项或输入回复".into(),
                    choices: vec!["是".into(), "否".into()],
                    placeholder: Some("自行回复".into()),
                    submit: "发送".into(),
                },
            };
            let now = Instant::now();
            let mut advance = |ui: &mut Ui, island: &mut IslandWindow, ms| -> Result<()> {
                ui.modules
                    .island
                    .tick(&ui.modules.lyrics, now + Duration::from_millis(ms));
                island.update(ui, &mut graphics, &fonts, 960, 1.)
            };
            assert!(ui.modules.island.bubbles.add(request(1)));
            assert!(!ui.modules.island.bubbles.add(request(1)));
            advance(&mut ui, &mut island, 0)?;
            advance(&mut ui, &mut island, 550)?;
            let ball = island.pieces[0];
            assert_eq!(ball.width(), 36.);
            let main = island.frame.unwrap().1.map_rect(island.frame.unwrap().0).0;
            assert_eq!(main.left + ball.right, 960.);
            assert!(hit(570, 48) && !hit(547, 48) && hit(480, 48));
            for message in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
                island.mouse(&mut ui, message, (ball.center_x() - stage.left as f32, 48.));
            }
            assert!(!ui.modules.island.hovered);
            advance(&mut ui, &mut island, 560)?;
            advance(&mut ui, &mut island, 1150)?;
            let panel = island.pieces[3];
            assert!(hit(480, 100) && !hit(480, 70));
            assert_eq!(island.frame.unwrap().0.height(), 36.);
            let click = |island: &mut IslandWindow, ui: &mut Ui, x, y| {
                island.mouse(ui, WM_LBUTTONDOWN, (x - stage.left as f32, y));
                island.mouse(ui, WM_LBUTTONUP, (x - stage.left as f32, y));
            };
            click(&mut island, &mut ui, panel.right - 43., panel.bottom - 30.);
            assert!(answers.try_recv().is_err());
            click(&mut island, &mut ui, panel.left + 80., panel.top + 143.);
            click(&mut island, &mut ui, panel.right - 43., panel.bottom - 30.);
            click(&mut island, &mut ui, panel.right - 43., panel.bottom - 30.);
            assert_eq!(answers.try_recv()?, (1, Answer::Choice(1)));
            assert!(answers.try_recv().is_err());
            for id in 2..=4 {
                assert_eq!(ui.modules.island.bubbles.add(request(id)), id <= 3);
            }
            advance(&mut ui, &mut island, 1200)?;
            advance(&mut ui, &mut island, 1800)?;
            let last = island.pieces[2];
            let main = island.frame.unwrap().1.map_rect(island.frame.unwrap().0).0;
            assert_eq!(main.left + last.right, 960.);
            click(&mut island, &mut ui, last.center_x(), 48.);
            advance(&mut ui, &mut island, 1810)?;
            advance(&mut ui, &mut island, 2410)?;
            let panel = island.pieces[3];
            click(&mut island, &mut ui, panel.left + 48., panel.bottom - 30.);
            advance(&mut ui, &mut island, 2420)?;
            assert!(!island.editor.hwnd.is_invalid());
            SetWindowTextW(island.editor.hwnd, w!("自定义回复 🎵"))?;
            assert_eq!(GetFocus(), island.editor.hwnd);
            let mut msg = MSG::default();
            assert!(
                PeekMessageW(&mut msg, Some(hwnd), WM_APP + 3, WM_APP + 3, PM_REMOVE).as_bool()
            );
            assert_eq!(msg.lParam.0, island.editor.hwnd.0 as isize);
            assert_eq!(msg.wParam.0 >> 16, EN_CHANGE as usize);
            let text = island.editor.text();
            assert_eq!(text, "自定义回复 🎵");
            *ui.modules.island.bubbles.input().unwrap().1 = text.clone();
            click(&mut island, &mut ui, panel.right - 45., panel.bottom - 30.);
            assert_eq!(answers.try_recv()?, (3, Answer::Text(text)));
            advance(&mut ui, &mut island, 2430)?;
            assert!(island.editor.hwnd.is_invalid());
            ui.modules.island.pointer(true, false);
            advance(&mut ui, &mut island, 2500)?;
            advance(&mut ui, &mut island, 3100)?;
            assert!(island.pieces.iter().all(Rect::is_empty));
            ui.modules.island.pointer(false, false);
            advance(&mut ui, &mut island, 3200)?;
            advance(&mut ui, &mut island, 4800)?;
            advance(&mut ui, &mut island, 5300)?;
            advance(&mut ui, &mut island, 5900)?;
            assert_eq!(island.pieces[2], last);
            assert!(island.pieces[3].is_empty());
            ui.modules.island.bubbles = Default::default();
            advance(&mut ui, &mut island, 6000)?;
        }
        let pointer = ui.pointer;
        island.mouse(&mut ui, WM_MOUSEMOVE, (330., 92.));
        assert!(ui.modules.island.hovered && ui.modules.island.dirty);
        island.mouse(&mut ui, WM_LBUTTONDOWN, (330., 92.));
        assert!(ui.modules.island.pressed);
        island.mouse(&mut ui, WM_LBUTTONUP, (330., 92.));
        assert!(!ui.modules.island.pressed);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        island.mouse(&mut ui, WM_RBUTTONDBLCLK, (330., 92.));
        island.mouse(&mut ui, WM_RBUTTONUP, (330., 92.));
        assert!(ui.modules.island.tick(&ui.modules.lyrics, start));
        for ms in [0, 500] {
            island.mouse(&mut ui, WM_LBUTTONDBLCLK, (330., 92.));
            assert!(ui.modules.island.pressed);
            island.mouse(&mut ui, WM_LBUTTONUP, (330., 92.));
            assert!(ui.modules.island.tick(&ui.modules.lyrics, at(ms)));
            assert!(!ui.modules.island.tick(&ui.modules.lyrics, at(ms + 420)));
            island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
            assert_eq!(hit(480, 145), ms == 0);
            assert_eq!(hit(480, 249), ms == 0);
            assert!(!hit(480, 252));
        }
        island.mouse(&mut ui, WM_LBUTTONDBLCLK, (330., 92.));
        island.mouse(&mut ui, WM_LBUTTONUP, (330., 92.));
        ui.modules.island.tick(&ui.modules.lyrics, at(1000));
        ui.modules.island.tick(&ui.modules.lyrics, at(1420));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(hit(480, 145));
        assert!(hit(242, 42) && !hit(222, 39));
        assert!(hit(743, 141) && !hit(746, 144));
        let expanded = island.frame;
        ui.redrawHud = false;
        for message in [WM_LBUTTONDOWN, WM_LBUTTONDBLCLK] {
            island.mouse(&mut ui, message, (578., 140.));
            island.mouse(&mut ui, WM_LBUTTONUP, (578., 140.));
        }
        assert!(ui.modules.island.tick(&ui.modules.lyrics, at(1430)));
        assert!(ui.modules.island.tick(&ui.modules.lyrics, at(1490)));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        let resizing = island.frame.unwrap().0;
        assert!(resizing.width() < expanded.unwrap().0.width());
        assert!(resizing.height() < expanded.unwrap().0.height());
        assert!(ui.redrawHud);
        GetWindowRect(hwnd, &mut bounds)?;
        assert_eq!(bounds, stage);
        island.mouse(&mut ui, crate::window::WM_MOUSELEAVE, (330., 92.));
        assert!(!ui.modules.island.hovered);
        ui.modules.island.tick(&ui.modules.lyrics, at(1500));
        assert!(!ui.modules.island.tick(&ui.modules.lyrics, at(1950)));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(hit(480, 136) && !hit(480, 145));
        assert!(hit(272, 84) && !hit(265, 84));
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
            let (face, transform, _) = island.frame.unwrap();
            let center = transform.map_point(face.center());
            assert!(hit(center.x.round() as i32, center.y.round() as i32));
            if ms == 190 {
                assert!(!hit(400, 48) && !hit(560, 48));
            }
            assert!(!hit(480, 5) && !hit(220, 50));
        }
        ui.modules
            .island
            .tick(&ui.modules.lyrics, start + Duration::from_millis(400));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(hit(480, 150) && hit(272, 85));
        assert!(hit(285, 43) && !hit(277, 37));
        assert!(!hit(270, 134) && !hit(480, 155));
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
        island.mouse(&mut ui, WM_LBUTTONDOWN, (330., 80.));
        island.mouse(&mut ui, WM_LBUTTONUP, (330., 80.));
        for ms in [820, 1250] {
            ui.modules
                .island
                .tick(&ui.modules.lyrics, start + Duration::from_millis(ms));
            island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        }
        let expanded = ui.modules.island.frame(960.).0;
        assert!(expanded.height() > 108. && hit(480, 170));
        assert!(!hit(480, (expanded.bottom + 18.) as i32));
        island.mouse(&mut ui, WM_LBUTTONDOWN, (330., 80.));
        island.mouse(&mut ui, WM_LBUTTONUP, (330., 80.));
        for ms in [1260, 1700] {
            ui.modules
                .island
                .tick(&ui.modules.lyrics, start + Duration::from_millis(ms));
            island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        }
        assert_eq!(island.frame, frame);
        assert!(!hit(480, 170));
        ui.activate(Action::Toggle(Module::DynamicIsLand));
        island.update(&mut ui, &mut graphics, &fonts, 960, 1.)?;
        assert!(island.banner.is_none() && ui.modules.island.noti.get());
        assert!(!IsWindowVisible(hwnd).as_bool());
        ui.activate(Action::Toggle(Module::DynamicIsLand));
        island.update(&mut ui, &mut graphics, &fonts, 1440, 1.5)?;
        GetWindowRgnBox(hwnd, &mut bounds);
        assert_eq!(
            (bounds.left, bounds.top, bounds.right, bounds.bottom),
            (367, 45, 623, 99)
        );
        let start = Instant::now() + Duration::from_secs(10);
        ui.modules.island.sample_notifications(0);
        ui.modules.island.pointer(true, false);
        ui.modules.island.double_click();
        for ms in [0, 450, 500, 700, 850] {
            if ms == 500 {
                ui.modules.island.scroll(-120);
            }
            ui.modules
                .island
                .tick(&ui.modules.lyrics, start + Duration::from_millis(ms));
            island.update(&mut ui, &mut graphics, &fonts, 1440, 1.5)?;
            GetWindowRect(hwnd, &mut stage)?;
            GetWindowRgnBox(hwnd, &mut bounds);
            assert!(bounds.bottom < stage.bottom - stage.top);
            if ms == 700 {
                let (face, transform, _) = island.frame.unwrap();
                let projected = transform.map_rect(face).0;
                assert!(face.height() < 164.);
                assert!(bounds.bottom > 291 && bounds.bottom as f32 <= projected.bottom * 1.5 + 2.);
            }
        }
        assert_eq!((bounds.right - bounds.left, bounds.bottom), (828, 291));
        island.hide();
        DestroyWindow(hwnd)?;
        UnregisterClassW(class, Some(instance))?;
    }
    Ok(())
}
