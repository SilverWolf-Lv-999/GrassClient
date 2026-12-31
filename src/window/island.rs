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
#[cfg(test)]
mod tests;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, POINT},
    Graphics::Gdi::{CreatePolygonRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, WINDING},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub(super) struct IslandWindow {
    pub hwnd: HWND,
    layer: Option<Layer>,
    frame: Option<(Rect, Matrix)>,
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
        })
    }

    pub fn hide(&mut self) {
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
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => true,
            WM_MOUSEMOVE => island.pressed,
            _ => false,
        };
        island.dirty |= (island.hovered, island.pressed) != (hovered, pressed);
        island.hovered = hovered;
        island.pressed = pressed;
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
        let (face, transform) = ui.modules.island.frame(width as f32 / scale);
        let changed = self.frame != Some((face, transform));
        if !changed && !ui.modules.island.dirty {
            return Ok(());
        }
        let flat = transform.is_identity();
        let stage = Rect::from_xywh(face.center_x() - 240., 8., 480., 84.);
        let bounds = if flat { face } else { stage };
        let w = (bounds.width() * scale).round() as i32;
        let h = (bounds.height() * scale).round() as i32;
        if self.layer.is_none() {
            self.layer = Some(graphics.layer(
                self.hwnd,
                (stage.width() * scale).ceil() as i32,
                (stage.height() * scale).ceil() as i32,
            )?);
        }
        graphics.draw(self.layer.as_mut().unwrap(), scale, |canvas| {
            canvas.translate((-bounds.left, -bounds.top));
            canvas.concat(&transform);
            ui.island(&Drawing { canvas, fonts }, face);
        })?;
        if self.frame.is_none() {
            graphics.commit()?;
        }
        if changed {
            unsafe {
                if flat
                    || self
                        .frame
                        .is_none_or(|(_, previous)| previous.is_identity())
                {
                    SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOPMOST),
                        (width - w) / 2,
                        (bounds.top * scale).round() as i32,
                        w,
                        h,
                        SWP_NOACTIVATE,
                    )?;
                }
                let region = if flat {
                    CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h)
                } else {
                    let radius = face.height() * 0.5;
                    let points: [POINT; 50] = std::array::from_fn(|i| {
                        let right = i < 25;
                        let center = if right {
                            face.right - radius
                        } else {
                            face.left + radius
                        };
                        let angle =
                            (i % 25) as f32 * PI / 24. + if right { -PI * 0.5 } else { PI * 0.5 };
                        let (sin, cos) = angle.sin_cos();
                        let point = transform
                            .map_point((center + radius * cos, face.center_y() + radius * sin));
                        POINT {
                            x: ((point.x - bounds.left) * scale).round() as i32,
                            y: ((point.y - bounds.top) * scale).round() as i32,
                        }
                    });
                    CreatePolygonRgn(&points, WINDING)
                };
                ensure!(!region.is_invalid(), "Island region creation failed");
                if SetWindowRgn(self.hwnd, Some(region), true) == 0 {
                    let _ = DeleteObject(region.into());
                    anyhow::bail!("Island window region update failed");
                }
                if self.frame.is_none() {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            ui.redrawHud = true;
            self.frame = Some((face, transform));
        }
        ui.modules.island.dirty = false;
        Ok(())
    }

    pub fn shadow(&self, canvas: &Canvas) {
        if let Some((bounds, transform)) = self.frame {
            let radius = bounds.height() * 0.5;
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
