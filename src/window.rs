mod island;
mod stage;
mod tray;

use crate::{
    common::config::ClientConfig,
    graphics::Graphics,
    modules::Module,
    ui::{Action, Ui},
    utility::drawing_utility::{Drawing, Fonts},
};
use anyhow::{Context, Result, ensure};
use island::IslandWindow;
use skia_safe::Point;
use stage::StageWindow;
use std::path::PathBuf;
use tray::{TASKBAR_CREATED, TRAY_ACTION, TRAY_EVENT, Tray};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

const WM_MOUSELEAVE: u32 = 0x02a3;

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_CTLCOLOREDIT => {
                use windows::Win32::Graphics::Gdi::*;
                let dc = HDC(wp.0 as _);
                SetTextColor(dc, COLORREF(0xfaf6f5));
                SetBkColor(dc, COLORREF(0x473527));
                SetDCBrushColor(dc, COLORREF(0x473527));
                LRESULT(GetStockObject(DC_BRUSH).0 as isize)
            }
            WM_COMMAND if matches!((wp.0 >> 16) as u32, EN_CHANGE | EN_KILLFOCUS) => {
                let _ = PostMessageW(Some(hwnd), WM_APP + 3, wp, lp);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            TRAY_EVENT if matches!(lp.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => {
                let _ = PostMessageW(Some(hwnd), TRAY_ACTION, wp, lp);
                LRESULT(0)
            }
            msg if msg != 0 && TASKBAR_CREATED.get() == Some(&msg) => {
                let _ = PostMessageW(Some(hwnd), TRAY_ACTION, WPARAM(0), LPARAM(0));
                LRESULT(0)
            }
            WM_NCHITTEST if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 => {
                LRESULT(HTTRANSPARENT as isize)
            }
            WM_MOUSEACTIVATE
                if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 =>
            {
                LRESULT(MA_NOACTIVATE as isize)
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_CAPTURECHANGED | WM_KILLFOCUS | WM_CLOSE => {
                let _ = PostMessageW(Some(hwnd), WM_APP, WPARAM(message as usize), LPARAM(0));
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wp, lp),
        }
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?.into();
        let class = w!("GrassClient.Window");
        let island_class = w!("GrassClient.Island");
        let stage_class = w!("GrassClient.Stage");
        let stage_thumb_class = w!("GrassClient.StageThumbs");
        let icon = LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance(1)))?;
        for (name, style) in [
            (class, Default::default()),
            (island_class, CS_DBLCLKS),
            (stage_class, Default::default()),
            (stage_thumb_class, Default::default()),
        ] {
            ensure!(
                RegisterClassW(&WNDCLASSW {
                    style,
                    hInstance: instance,
                    hIcon: icon,
                    lpszClassName: name,
                    lpfnWndProc: Some(procedure),
                    hCursor: LoadCursorW(None, IDC_ARROW)?,
                    ..Default::default()
                }) != 0,
                "Window registration failed"
            );
        }
        let mut graphics = Graphics::new()?;
        let fonts = Fonts::load()?;
        let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST;
        let hud = CreateWindowExW(
            style | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class,
            w!("Grass Client HUD"),
            WS_POPUP | WS_DISABLED,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )?;
        SetLayeredWindowAttributes(hud, COLORREF(0), 255, LWA_ALPHA)?;
        let mut island = IslandWindow::new(island_class, instance)?;
        let mut stage = StageWindow::new(stage_class, stage_thumb_class, instance)?;
        let gui = CreateWindowExW(
            style | WS_EX_TOOLWINDOW,
            class,
            w!("Grass Client"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )?;
        let disabled = 1i32;
        for window in [hud, island.hwnd, stage.hwnd, stage.thumb_hwnd, gui] {
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&raw const disabled).cast(),
                size_of::<i32>() as u32,
            );
        }
        let tray = Tray::new(gui, icon)?;
        let config = ClientConfig(
            PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?)
                .join("GrassClient")
                .join("binds.ini"),
        );
        let mut ui = Ui::default();
        ui.load_config(&config);
        // A protected instance is created by the Protection module. Keep the
        // module enabled even when the parent exited before its config flush.
        if crate::modules::launched_protected() {
            ui.modules.set_enabled(Module::Protection, true);
            ui.configChanged = true;
        }
        // Force Admin is a launch preference. Elevate a fresh instance before
        // the first frame when the saved setting is on.
        if ui.preferences.forceAdmin.get() && !crate::utility::admin_utility::is_elevated() {
            match crate::utility::admin_utility::relaunch_as_admin() {
                Ok(()) => {
                    if ui.configChanged {
                        let _ = config.save(&ui.modules, &ui.preferences);
                    }
                    return Ok(());
                }
                Err(error) => {
                    ui.preferences.forceAdmin.set(false);
                    ui.forceAdminError = Some(error);
                    ui.configChanged = true;
                }
            }
        }
        ui.visible = true;
        let mut message = MSG::default();
        let mut shown = false;
        'display: loop {
            let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let dpi = GetDpiForWindow(hud);
            let scale = (dpi as f32 / 96.).min(w as f32 / 940.).min(h as f32 / 630.);
            let mut work = RECT::default();
            if SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&raw mut work).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
            )
            .is_ok()
            {
                ui.modules.notifcation.inset = Point::new(
                    (w - work.right).max(0) as f32 / scale,
                    (h - work.bottom).max(0) as f32 / scale,
                );
            }
            let (gw, gh) = ((920. * scale).round() as i32, (604. * scale).round() as i32);
            SetWindowPos(hud, Some(HWND_TOPMOST), 0, 0, w, h, SWP_NOACTIVATE)?;
            SetWindowPos(
                gui,
                Some(HWND_TOPMOST),
                (w - gw) / 2,
                (h - gh) / 2,
                gw,
                gh,
                SWP_NOACTIVATE,
            )?;
            let mut overlay = graphics.layer(hud, w, h)?;
            island.hide();
            stage.hide();
            ui.modules.stageManage.set_pointer(None);
            let mut menu = graphics.layer(gui, gw, gh)?;
            ui.redrawHud = true;
            ui.dirty = true;
            let mut first = true;
            loop {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let wp = message.wParam.0;
                    let lp = message.lParam.0;
                    match message.message {
                        WM_QUIT => {
                            ui.exitRequested = true;
                            break;
                        }
                        msg if msg == WM_APP + 4 && message.hwnd.is_invalid() => {
                            ui.modules.programPlus.sync();
                        }
                        msg if msg == WM_APP + 3
                            && message.hwnd == island.hwnd
                            && lp != 0
                            && lp == island.editor.hwnd.0 as isize =>
                        {
                            let state = &mut ui.modules.island;
                            if let Some((_, draft)) = state.bubbles.input() {
                                *draft = island.editor.text();
                                if (wp >> 16) as u32 == EN_KILLFOCUS
                                    && GetFocus() != island.editor.hwnd
                                {
                                    state.bubbles.editing = false;
                                }
                                state.dirty = true;
                            }
                        }
                        WM_KEYDOWN
                            if message.hwnd == island.editor.hwnd && wp == VK_RETURN.0 as usize =>
                        {
                            if lp & (1 << 30) == 0 {
                                ui.modules.island.bubbles.enter(island.editor.text());
                                ui.modules.island.dirty = true;
                            }
                        }
                        WM_APP if message.hwnd == island.hwnd && wp == WM_CLOSE as usize => {
                            if ui.modules[Module::DynamicIsLand].is_enabled() {
                                ui.activate(Action::Toggle(Module::DynamicIsLand));
                            }
                        }
                        WM_APP
                            if (message.hwnd == gui || message.hwnd == hud)
                                && wp == WM_CLOSE as usize =>
                        {
                            ui.activate(Action::Close);
                        }
                        WM_APP if message.hwnd == gui && wp == WM_KILLFOCUS as usize => {
                            ui.editing = None;
                            ui.binding = false;
                            ui.searching = false;
                            ui.dirty = true;
                        }
                        WM_APP if message.hwnd == gui && wp == WM_CAPTURECHANGED as usize => {
                            if GetCapture() != gui {
                                ui.held = None;
                                ui.dirty = true;
                            }
                        }
                        WM_APP
                            if message.hwnd == hud
                                && matches!(wp as u32, WM_DISPLAYCHANGE | WM_DPICHANGED) =>
                        {
                            if (
                                GetSystemMetrics(SM_CXSCREEN),
                                GetSystemMetrics(SM_CYSCREEN),
                                GetDpiForWindow(hud),
                            ) != (w, h, dpi)
                            {
                                continue 'display;
                            }
                        }
                        TRAY_ACTION if lp == 0 && message.hwnd == gui => {
                            tray.show();
                        }
                        TRAY_ACTION if message.hwnd == gui => {
                            let command = if lp as u32 == WM_RBUTTONUP {
                                tray.menu(ui.visible)?
                            } else {
                                1
                            };
                            match command {
                                1 => ui.activate(if ui.visible {
                                    Action::Hide
                                } else {
                                    Action::Toggle(Module::ClickGui)
                                }),
                                2 => {
                                    ui.exitRequested = true;
                                    break;
                                }
                                _ => {}
                            }
                        }
                        WM_KEYDOWN
                            if message.hwnd == island.editor.hwnd && wp == VK_ESCAPE.0 as usize =>
                        {
                            ui.modules.island.bubbles.editing = false;
                            ui.modules.island.dirty = true;
                        }
                        WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR
                            if message.hwnd == island.editor.hwnd
                                || message.hwnd == island.hwnd =>
                        {
                            let _ = TranslateMessage(&message);
                            DispatchMessageW(&message);
                        }
                        WM_KEYDOWN | WM_SYSKEYDOWN if ui.binding && message.hwnd == gui => {
                            if lp & (1 << 30) == 0 {
                                let key = crate::utility::input_utility::message_key(wp as u16, lp);
                                if key != VK_PROCESSKEY.0 {
                                    ui.bind_key(key);
                                }
                            }
                        }
                        WM_KEYDOWN if message.hwnd == gui && ui.text_key(wp as u16) => {}
                        WM_KEYDOWN if wp == VK_DELETE.0 as usize && ui.detail.is_some() => {
                            ui.activate(Action::ClearBind);
                        }
                        WM_KEYDOWN if wp == VK_ESCAPE.0 as usize && lp & (1 << 30) == 0 => {
                            if ui.detail.is_some() {
                                ui.activate(Action::Back);
                            } else if ui.searching || !ui.query.is_empty() {
                                ui.activate(Action::Clear);
                                ui.searching = false;
                            } else {
                                ui.activate(Action::Hide);
                            }
                        }
                        WM_CHAR if ui.searching || ui.editing.is_some() => {
                            if let Some(c) = char::from_u32(wp as u32) {
                                ui.activate(Action::Input(c));
                            }
                        }
                        WM_MOUSEWHEEL
                            if message.hwnd == island.hwnd
                                || (!island.editor.hwnd.is_invalid()
                                    && message.hwnd == island.editor.hwnd) =>
                        {
                            let delta = (wp >> 16) as i16;
                            if !ui.modules.island.bubbles.scroll(delta) {
                                ui.modules.island.scroll(delta);
                            }
                        }
                        WM_MOUSEHWHEEL if message.hwnd == island.hwnd => {
                            ui.modules
                                .island
                                .scroll_horizontal(i32::from((wp >> 16) as i16));
                        }
                        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP
                        | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP
                            if message.hwnd == island.hwnd =>
                        {
                            let point =
                                (lp as i16 as f32 / scale, (lp >> 16) as i16 as f32 / scale);
                            island.mouse(&mut ui, message.message, point);
                        }
                        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK
                            if message.hwnd == stage.hwnd =>
                        {
                            let point = (lp as i16 as f32, (lp >> 16) as i16 as f32);
                            stage.mouse(&mut ui, message.message, point, scale);
                        }
                        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN if message.hwnd == gui => {
                            ui.pointer = Point::new(
                                (lp as i16) as f32 / scale,
                                ((lp >> 16) as i16) as f32 / scale,
                            );
                            ui.dirty = true;
                            if message.message != WM_MOUSEMOVE {
                                ui.editing = None;
                                ui.binding = false;
                                ui.bindError = None;
                            }
                            if message.message == WM_MOUSEMOVE {
                                ui.move_slider();
                                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                                    dwFlags: TME_LEAVE,
                                    hwndTrack: gui,
                                    ..Default::default()
                                });
                            } else if message.message == WM_RBUTTONDOWN {
                                if let Some(Action::Toggle(module) | Action::Options(module)) =
                                    ui.hit().map(|hit| hit.action)
                                {
                                    ui.activate(Action::Options(module));
                                }
                            } else if let Some(region) = ui.hit() {
                                match region.action {
                                    Action::Drag => {
                                        ui.searching = false;
                                        SendMessageW(
                                            gui,
                                            WM_NCLBUTTONDOWN,
                                            Some(WPARAM(HTCAPTION as usize)),
                                            Some(LPARAM(
                                                (message.pt.x as u16 as isize)
                                                    | ((message.pt.y as u16 as isize) << 16),
                                            )),
                                        );
                                    }
                                    action => {
                                        if matches!(action, Action::Slider(_) | Action::Picker(..))
                                        {
                                            SetCapture(gui);
                                            ui.held = Some(region);
                                        }
                                        ui.activate(action);
                                    }
                                }
                            } else {
                                ui.searching = false;
                            }
                        }
                        WM_LBUTTONUP if message.hwnd == gui && ui.held.is_some() => {
                            ui.held = None;
                            let _ = ReleaseCapture();
                            ui.dirty = true;
                        }
                        WM_MOUSELEAVE if message.hwnd == gui => {
                            ui.pointer = Point::new(-1., -1.);
                            ui.dirty = true;
                        }
                        _ => {
                            let _ = TranslateMessage(&message);
                            DispatchMessageW(&message);
                        }
                    }
                }
                let mut force_admin_relaunch = false;
                if ui.forceAdminPending {
                    ui.forceAdminPending = false;
                    ui.configChanged = true;
                    ui.dirty = true;
                    if ui.preferences.forceAdmin.get()
                        && !crate::utility::admin_utility::is_elevated()
                    {
                        // Save the switch first so the elevated instance starts
                        // with Force Admin enabled instead of racing the parent.
                        if config.save(&ui.modules, &ui.preferences).is_err() {
                            ui.preferences.forceAdmin.set(false);
                            ui.forceAdminError = Some("Could not save settings".to_owned());
                        } else {
                            ui.configChanged = false;
                            match crate::utility::admin_utility::relaunch_as_admin() {
                                Ok(()) => force_admin_relaunch = true,
                                Err(error) => {
                                    ui.preferences.forceAdmin.set(false);
                                    ui.forceAdminError = Some(error);
                                    ui.configChanged = true;
                                }
                            }
                        }
                    }
                }
                let relaunch = crate::modules::take_relaunch();
                if (ui.configChanged && (ui.held.is_none() || ui.exitRequested || !ui.visible))
                    || (relaunch && ui.configChanged)
                {
                    ui.configChanged = false;
                    if config.save(&ui.modules, &ui.preferences).is_err() {
                        ui.bindError = Some("Could not save settings");
                        ui.dirty = true;
                    }
                }
                if relaunch || force_admin_relaunch {
                    break 'display;
                }
                if ui.exitRequested {
                    break 'display;
                }
                if ui.binding
                    && GetForegroundWindow() == gui
                    && GetAsyncKeyState(VK_RSHIFT.0.into()) < 0
                {
                    ui.bind_key(VK_RSHIFT.0);
                }
                if ui.modules.island.bubbles.editing {
                    ui.modules.pressed(|key| GetAsyncKeyState(key.into()) < 0);
                } else {
                    ui.poll_binds(|key| GetAsyncKeyState(key.into()) < 0);
                }
                if ui.modules[Module::DynamicIsLand].is_enabled() {
                    ui.modules.island.bubbles.listen();
                }
                if let Some(enabled) = ui.modules.pendingSound.take() {
                    crate::utility::sound_utility::play_toggle(enabled);
                }
                let opening = ui.visible && !shown;
                if shown != ui.visible {
                    if ui.held.take().is_some() {
                        let _ = ReleaseCapture();
                    }
                    if opening {
                        ui.dirty = true;
                    } else {
                        let _ = ShowWindow(gui, SW_HIDE);
                        shown = false;
                    }
                }
                let dragging = island.poll_drag(&mut ui);
                let mut wait = ui.modules.post_tick(&mut ui.redrawHud);
                if ui.modules.autoReply.changed() {
                    ui.dirty = true;
                }
                if dragging {
                    wait = wait.min(80);
                }
                if ui.visible
                    && ui.detail == Some(Module::WebProtect)
                    && ui.modules[Module::WebProtect].is_enabled()
                {
                    wait = wait.min(250);
                    ui.dirty |= ui.modules.webProtect.changed();
                }
                island.update(&mut ui, &mut graphics, &fonts, w, scale)?;
                stage.update(&mut ui, &mut graphics, &fonts, w, h, scale)?;
                if ui.binding || ui.modules.has_binds() {
                    wait = wait.min(16);
                }
                if ui.redrawHud {
                    graphics.draw(&mut overlay, scale, |canvas| {
                        island.shadow(canvas);
                        ui.hud(
                            &Drawing {
                                canvas,
                                fonts: &fonts,
                            },
                            w as f32 / scale,
                            h as f32 / scale,
                        );
                    })?;
                    ui.redrawHud = false;
                }
                if (ui.visible && ui.dirty) || first {
                    graphics.draw(&mut menu, scale, |canvas| {
                        if !ui.visible {
                            return;
                        }
                        ui.gui(&Drawing {
                            canvas,
                            fonts: &fonts,
                        })
                    })?;
                    if ui.visible && ui.dirty {
                        wait = wait.min(16);
                    }
                }
                if first || opening {
                    graphics.commit()?;
                    if first {
                        first = false;
                        if !IsWindowVisible(hud).as_bool() {
                            let _ = ShowWindow(hud, SW_SHOWNOACTIVATE);
                        }
                    }
                    if opening {
                        let _ = ShowWindow(gui, SW_SHOW);
                        let _ = SetForegroundWindow(gui);
                        shown = true;
                    }
                }
                MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
        drop(tray);
        let _ = DestroyWindow(gui);
        island.hide();
        let _ = DestroyWindow(island.hwnd);
        stage.hide();
        let _ = DestroyWindow(stage.hwnd);
        let _ = DestroyWindow(stage.thumb_hwnd);
        let _ = DestroyWindow(hud);
        Ok(())
    }
}
