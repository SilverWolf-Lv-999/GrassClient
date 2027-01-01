use super::WM_MOUSELEAVE;
use crate::{
    graphics::{Graphics, Layer},
    modules::{Module, StageManage},
    ui::Ui,
    utility::drawing_utility::{Drawing, Fonts},
};
use anyhow::{Result, ensure};
use skia_safe::{Point, Rect};
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, RECT},
        Graphics::{
            Dwm::{
                DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
                DWM_TNP_VISIBLE, DwmRegisterThumbnail, DwmUnregisterThumbnail,
                DwmUpdateThumbnailProperties,
            },
            Gdi::{
                CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
            },
        },
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{BOOL, PCWSTR, w},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Geometry {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RegionKey {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ThumbRegion {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    diameter: i32,
}

pub(super) struct StageWindow {
    pub hwnd: HWND,
    pub thumb_hwnd: HWND,
    layer: Option<Layer>,
    layer_size: Option<(i32, i32)>,
    geometry: Option<Geometry>,
    region: Option<RegionKey>,
    thumb_region: Option<Vec<ThumbRegion>>,
    thumbs: HashMap<isize, isize>,
    last_active: Vec<bool>,
    shown: bool,
    thumb_shown: bool,
    pointer_client: Option<Point>,
    origin: Option<(f32, f32)>,
}

impl StageWindow {
    pub fn new(class: PCWSTR, thumb_class: PCWSTR, instance: HINSTANCE) -> Result<Self> {
        let thumb_hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                thumb_class,
                w!("Grass Client StageManage Previews"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("Grass Client StageManage"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        Ok(Self {
            hwnd,
            thumb_hwnd,
            layer: None,
            layer_size: None,
            geometry: None,
            region: None,
            thumb_region: None,
            thumbs: HashMap::new(),
            last_active: Vec::new(),
            shown: false,
            thumb_shown: false,
            pointer_client: None,
            origin: None,
        })
    }

    fn unregister_thumbs(&mut self) {
        for (_, handle) in self.thumbs.drain() {
            unsafe {
                let _ = DwmUnregisterThumbnail(handle);
            }
        }
        self.thumb_region = None;
        self.last_active.clear();
    }

    pub fn hide(&mut self) {
        self.pointer_client = None;
        self.origin = None;
        self.unregister_thumbs();
        if self.thumb_shown {
            unsafe {
                let _ = ShowWindow(self.thumb_hwnd, SW_HIDE);
            }
            self.thumb_shown = false;
        }
        if self.shown {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.shown = false;
        }
    }

    pub fn mouse(&mut self, ui: &mut Ui, message: u32, point: (f32, f32), scale: f32) {
        if !self.shown || !ui.modules[Module::StageManage].is_enabled() {
            return;
        }
        let client = Point::new(point.0 / scale, point.1 / scale);
        let stage = &mut ui.modules.stageManage;
        match message {
            WM_MOUSEMOVE => {
                self.pointer_client = Some(client);
                stage.set_pointer(
                    self.origin
                        .map(|(x, y)| Point::new(client.x - x, client.y - y)),
                );
                unsafe {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        ..Default::default()
                    });
                }
            }
            WM_MOUSELEAVE => {
                self.pointer_client = None;
                stage.set_pointer(None);
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if let Some((x, y)) = self.origin {
                    stage.click(Point::new(client.x - x, client.y - y));
                }
            }
            _ => {}
        }
    }

    fn sync_thumbnails(&mut self, sources: &[isize]) -> Vec<bool> {
        let wanted: HashSet<isize> = sources.iter().copied().collect();
        let removed: Vec<isize> = self
            .thumbs
            .keys()
            .copied()
            .filter(|source| !wanted.contains(source))
            .collect();
        for source in removed {
            if let Some(handle) = self.thumbs.remove(&source) {
                unsafe {
                    let _ = DwmUnregisterThumbnail(handle);
                }
            }
        }
        let mut active = Vec::with_capacity(sources.len());
        for &source in sources {
            if !self.thumbs.contains_key(&source) {
                let hwnd = HWND(source as *mut c_void);
                if let Ok(handle) = unsafe { DwmRegisterThumbnail(self.thumb_hwnd, hwnd) } {
                    self.thumbs.insert(source, handle);
                }
            }
            active.push(self.thumbs.contains_key(&source));
        }
        active
    }

    pub fn update(
        &mut self,
        ui: &mut Ui,
        graphics: &mut Graphics,
        fonts: &Fonts,
        screen_width: i32,
        screen_height: i32,
        scale: f32,
    ) -> Result<()> {
        if !ui.modules[Module::StageManage].is_enabled() {
            self.hide();
            return Ok(());
        }
        let logical_height = screen_height as f32 / scale;
        ui.modules.stageManage.set_viewport_height(logical_height);
        let Some(layout) = ui.modules.stageManage.layout() else {
            self.hide();
            ui.modules.stageManage.set_pointer(None);
            return Ok(());
        };
        let margin = (StageManage::MARGIN * scale).round() as i32;
        let layer_width = (StageManage::OPEN_WIDTH * scale).ceil() as i32;
        let layer_height = (screen_height - margin * 2).max(1);
        let right = ui.modules.stageManage.direction.get() == "right";
        let x = if right {
            screen_width - margin - layer_width
        } else {
            margin
        };
        let geometry = Geometry {
            x,
            y: margin,
            width: layer_width,
            height: layer_height,
        };
        let geometry_changed = self.geometry != Some(geometry);
        if geometry_changed {
            if self.layer_size != Some((layer_width, layer_height)) {
                self.layer = Some(graphics.layer(self.hwnd, layer_width, layer_height)?);
                self.layer_size = Some((layer_width, layer_height));
            }
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    None,
                    x,
                    margin,
                    layer_width,
                    layer_height,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                )?;
            }
            self.geometry = Some(geometry);
            self.region = None;
            if self.shown {
                self.pointer_client = None;
                ui.modules.stageManage.set_pointer(None);
            }
        }
        let available_height = (logical_height - StageManage::MARGIN * 2.).max(0.);
        let origin = (
            if right {
                (StageManage::OPEN_WIDTH - layout.width).max(0.)
            } else {
                0.
            },
            ((available_height - layout.height) * 0.5).max(0.),
        );
        self.origin = Some(origin);
        if let Some(pointer) = self.pointer_client {
            ui.modules
                .stageManage
                .set_pointer(Some(Point::new(pointer.x - origin.0, pointer.y - origin.1)));
        }
        let hovered = ui.modules.stageManage.hovered_card(&layout);
        let sources = ui.modules.stageManage.window_handles(layout.cards.len());
        let mut active = self.sync_thumbnails(&sources);
        active.resize(layout.cards.len(), false);
        let mask_changed = self.last_active != active;
        self.last_active = active.clone();
        let any_thumb = active.iter().any(|&value| value);

        let mut thumb_keys = Vec::new();
        if any_thumb {
            for (index, card) in layout.cards.iter().enumerate() {
                if !active[index] {
                    continue;
                }
                let is_hovered = hovered == Some(index);
                let pop = if is_hovered {
                    StageManage::HOVER_POP
                } else {
                    1.
                };
                let effective = if is_hovered {
                    Rect::from_xywh(
                        card.center_x() - card.width() * pop * 0.5,
                        card.center_y() - card.height() * pop * 0.5,
                        card.width() * pop,
                        card.height() * pop,
                    )
                } else {
                    *card
                };
                let left = ((origin.0 + effective.left) * scale).round() as i32;
                let top = ((origin.1 + effective.top) * scale).round() as i32;
                let right_edge = ((origin.0 + effective.right) * scale).round() as i32;
                let bottom = ((origin.1 + effective.bottom) * scale).round() as i32;
                let diameter = (layout.card_radius * 2. * pop * scale).round().max(2.) as i32;
                thumb_keys.push(ThumbRegion {
                    left,
                    top,
                    right: right_edge,
                    bottom,
                    diameter,
                });
                if let Some(handle) = self.thumbs.get(&sources[index]) {
                    let props = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                        rcDestination: RECT {
                            left,
                            top,
                            right: right_edge,
                            bottom,
                        },
                        opacity: 255,
                        fVisible: BOOL(1),
                        ..Default::default()
                    };
                    unsafe {
                        let _ = DwmUpdateThumbnailProperties(*handle, &props);
                    }
                }
            }
        }
        if any_thumb && self.thumb_region.as_ref() != Some(&thumb_keys) {
            let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
            ensure!(
                !region.is_invalid(),
                "StageManage thumbnail region creation failed"
            );
            for key in &thumb_keys {
                let part = unsafe {
                    CreateRoundRectRgn(
                        key.left,
                        key.top,
                        key.right,
                        key.bottom,
                        key.diameter,
                        key.diameter,
                    )
                };
                if !part.is_invalid() {
                    unsafe {
                        let _ = CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
                        let _ = DeleteObject(part.into());
                    }
                }
            }
            if unsafe { SetWindowRgn(self.thumb_hwnd, Some(region), false) } == 0 {
                unsafe {
                    let _ = DeleteObject(region.into());
                }
                anyhow::bail!("StageManage thumbnail region update failed");
            }
            self.thumb_region = Some(thumb_keys);
        } else if !any_thumb {
            self.thumb_region = None;
        }

        let region = RegionKey {
            left: (origin.0 * scale).round() as i32,
            top: (origin.1 * scale).round() as i32,
            width: (layout.width * scale).round().max(1.) as i32,
            height: (layout.height * scale).round().max(1.) as i32,
        };
        let region_changed = self.region != Some(region);
        if region_changed {
            let native = unsafe {
                CreateRectRgn(
                    region.left,
                    region.top,
                    region.left + region.width + 1,
                    region.top + region.height + 1,
                )
            };
            ensure!(!native.is_invalid(), "StageManage region creation failed");
            if unsafe { SetWindowRgn(self.hwnd, Some(native), false) } == 0 {
                unsafe {
                    let _ = DeleteObject(native.into());
                }
                anyhow::bail!("StageManage region update failed");
            }
            self.region = Some(region);
        }
        let dirty = ui.modules.stageManage.is_dirty();
        let needs_draw =
            dirty || region_changed || mask_changed || !self.shown || self.layer.is_none();
        if needs_draw {
            let stage = &ui.modules.stageManage;
            let layer = self
                .layer
                .as_mut()
                .expect("StageManage layer is initialized");
            graphics.draw(layer, scale, |canvas| {
                canvas.translate((-origin.0, -origin.1));
                stage.draw_stage(&Drawing { canvas, fonts }, &layout, hovered, &active);
            })?;
            graphics.commit()?;
            ui.modules.stageManage.mark_clean();
        }
        if !self.shown {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.shown = true;
        }
        if any_thumb && (!self.thumb_shown || geometry_changed || mask_changed) {
            unsafe {
                SetWindowPos(
                    self.thumb_hwnd,
                    Some(self.hwnd),
                    x,
                    margin,
                    layer_width,
                    layer_height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
            }
            self.thumb_shown = true;
        } else if !any_thumb && self.thumb_shown {
            unsafe {
                let _ = ShowWindow(self.thumb_hwnd, SW_HIDE);
            }
            self.thumb_shown = false;
        }
        Ok(())
    }
}
