use crate::{
    graphics::{Graphics, Layer},
    modules::Module,
    ui::Ui,
    utility::drawing_utility::{Drawing, Fonts, ink},
};
use anyhow::{Result, ensure};
use skia_safe::{BlurStyle, Canvas, MaskFilter, Matrix, Rect};
use std::f32::consts::PI;
use windows::core::{PCWSTR, w};
mod banner;
#[cfg(test)]
mod tests;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, POINT},
    Graphics::Gdi::{
        CombineRgn, CreatePolygonRgn, CreateRoundRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
        WINDING,
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub(super) struct IslandWindow {
    pub hwnd: HWND,
    layer: Option<Layer>,
    frame: Option<(Rect, Matrix, f32)>,
    banner: Option<banner::Hook>,
}

impl IslandWindow {
    pub fn new(class: PCWSTR, instance: HINSTANCE) -> Result<Self> {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("Grass Client DynamicIsLand"),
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
            layer: None,
            frame: None,
            banner: None,
        })
    }

    pub fn hide(&mut self) {
        self.banner = None;
        if self.frame.take().is_some() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.layer = None;
        }
    }

    pub fn mouse(&self, ui: &mut Ui, message: u32) {
        if self.frame.is_none() {
            return;
        }
        let island = &mut ui.modules.island;
        let hovered = message != super::WM_MOUSELEAVE;
        if hovered && !island.hovered {
            unsafe {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    ..Default::default()
                });
            }
        }
        let pressed = match message {
            WM_LBUTTONDBLCLK => {
                island.double_click();
                true
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => true,
            WM_MOUSEMOVE => island.pressed,
            _ => false,
        };
        island.pointer(hovered, pressed);
    }

    pub fn update(
        &mut self,
        ui: &mut Ui,
        graphics: &mut Graphics,
        fonts: &Fonts,
        width: i32,
        scale: f32,
    ) -> Result<()> {
        if !ui.modules[Module::DynamicIsLand].is_enabled() {
            ui.redrawHud |= self.frame.is_some();
            self.hide();
            return Ok(());
        }
        if ui.modules.island.listening() != self.banner.is_some() {
            self.banner = ui.modules.island.listening().then(banner::Hook::install);
        }
        let island = &ui.modules.island;
        let (face, transform) = island.frame(width as f32 / scale);
        let depth = island.depth();
        let bottom = island.layer(face, depth).0.bottom;
        let changed = self.frame != Some((face, transform, bottom));
        if !changed && !ui.modules.island.dirty {
            return Ok(());
        }
        let stage = Rect::from_xywh(face.center_x() - 330., 0., 660., 174.);
        let w = (stage.width() * scale).ceil() as i32;
        let h = (stage.height() * scale).ceil() as i32;
        if self.layer.is_none() {
            self.layer = Some(graphics.layer(self.hwnd, w, h)?);
        }
        graphics.draw(self.layer.as_mut().unwrap(), scale, |canvas| {
            canvas.translate((-stage.left, -stage.top));
            canvas.concat(&transform);
            ui.island(&Drawing { canvas, fonts }, face);
        })?;
        if self.frame.is_none() {
            graphics.commit()?;
        }
        if changed {
            unsafe {
                if self.frame.is_none() {
                    SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOPMOST),
                        (width - w) / 2,
                        0,
                        w,
                        h,
                        SWP_NOACTIVATE,
                    )?;
                }
                let outline = |index| {
                    let (rect, radius) = island.layer(face, index);
                    let x = |v: f32| ((v - stage.left) * scale).round() as i32;
                    let y = |v: f32| ((v - stage.top) * scale).round() as i32;
                    if transform.is_scale_translate() {
                        let rect = transform.map_rect(rect).0;
                        let diameter = (radius * scale * transform.scale_x() * 2.).round() as i32;
                        return CreateRoundRectRgn(
                            x(rect.left),
                            y(rect.top),
                            x(rect.right) + 1,
                            y(rect.bottom) + 1,
                            diameter,
                            diameter,
                        );
                    }
                    let points: [POINT; 52] = std::array::from_fn(|i| {
                        let corner = i / 13;
                        let cx = if corner == 0 || corner == 3 {
                            rect.right - radius
                        } else {
                            rect.left + radius
                        };
                        let cy = if corner < 2 {
                            rect.bottom - radius
                        } else {
                            rect.top + radius
                        };
                        let angle = (corner as f32 + (i % 13) as f32 / 12.) * PI * 0.5;
                        let (sin, cos) = angle.sin_cos();
                        let point = transform.map_point((cx + radius * cos, cy + radius * sin));
                        POINT {
                            x: x(point.x),
                            y: y(point.y),
                        }
                    });
                    CreatePolygonRgn(&points, WINDING)
                };
                let region = outline(0);
                ensure!(!region.is_invalid(), "Island region creation failed");
                for i in 1..=depth {
                    let back = outline(i);
                    if !back.is_invalid() {
                        CombineRgn(Some(region), Some(region), Some(back), RGN_OR);
                        let _ = DeleteObject(back.into());
                    }
                }
                if SetWindowRgn(self.hwnd, Some(region), true) == 0 {
                    let _ = DeleteObject(region.into());
                    anyhow::bail!("Island window region update failed");
                }
                if self.frame.is_none() {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            ui.redrawHud = true;
            self.frame = Some((face, transform, bottom));
        }
        ui.modules.island.dirty = false;
        Ok(())
    }

    pub fn shadow(&self, canvas: &Canvas) {
        if let Some((mut bounds, transform, bottom)) = self.frame {
            let radius = (bounds.height() * 0.5).min(24.);
            bounds.bottom = bottom;
            let mut shadow = ink(0x58000000);
            shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 5., true));
            canvas.save();
            canvas.translate((0., 5.));
            canvas.concat(&transform);
            canvas.draw_round_rect(bounds, radius, radius, &shadow);
            canvas.restore();
        }
    }
}
