use crate::{
    graphics::{Graphics, Layer},
    modules::Module,
    ui::Ui,
    utility::drawing_utility::{Drawing, Fonts, ink},
};
use anyhow::{Result, ensure};
use skia_safe::{BlurStyle, Canvas, MaskFilter, Matrix, RRect, Rect};
use std::f32::consts::PI;
use windows::core::{PCWSTR, w};
mod banner;
mod editor;
#[cfg(test)]
mod tests;
mod transfer;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, POINT},
    Graphics::Gdi::{
        CombineRgn, CreatePolygonRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_AND,
        RGN_OR, SetWindowRgn, WINDING,
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub(super) struct IslandWindow {
    pub hwnd: HWND,
    layer: Option<Layer>,
    frame: Option<(Rect, Matrix, RRect)>,
    pieces: [Rect; 4],
    pub editor: editor::Editor,
    banner: Option<banner::Hook>,
    transfer: Option<transfer::Transfer>,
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
            pieces: Default::default(),
            editor: Default::default(),
            banner: None,
            transfer: None,
        })
    }

    pub fn hide(&mut self) {
        self.editor.hide();
        self.pieces = Default::default();
        self.transfer = None;
        self.banner = None;
        if self.frame.take().is_some() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.layer = None;
        }
    }

    pub fn poll_drag(&mut self, ui: &mut Ui) -> bool {
        ui.modules[Module::DynamicIsLand].is_enabled()
            && self
                .transfer
                .as_mut()
                .is_some_and(|transfer| transfer.poll(ui))
    }

    pub fn mouse(&mut self, ui: &mut Ui, message: u32, point: (f32, f32)) {
        let Some((face, transform, _)) = self.frame else {
            return;
        };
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
        let point = (point.0 + island.stage(face).left, point.1);
        let click = matches!(message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK);
        if hovered && island.bubbles.hit(point.into(), click) {
            island.dirty |= click;
            if island.hovered {
                island.pointer(false, false);
            }
            return;
        }
        let pressed = match message {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let handled = transform.invert().is_some_and(|inverse| {
                    island.click_page(face, inverse.map_point(point), &ui.modules.lyrics)
                });
                if !handled && message == WM_LBUTTONDBLCLK {
                    island.double_click();
                }
                true
            }
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => true,
            WM_MOUSEMOVE => island.pressed,
            _ => false,
        };
        island.pointer(hovered, pressed);
        if let Some(transfer) = &mut self.transfer {
            transfer.mouse(ui, message);
        }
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
        if self.transfer.is_none() {
            self.transfer = Some(transfer::Transfer::register(self.hwnd)?);
        }
        let island = &mut ui.modules.island;
        let (face, transform) = island.frame(width as f32 / scale);
        let depth = island.depth();
        let bottom = island.layer(face, depth).0.bottom;
        let radius = island.layer(face, 0).1;
        let shadow = RRect::new_rect_xy(Rect { bottom, ..face }, radius, radius);
        let pieces = island.bubbles.layout(face, fonts);
        let changed = self.frame != Some((face, transform, shadow)) || self.pieces != pieces;
        if !changed && !island.dirty {
            return Ok(());
        }
        let stage = island.stage(face);
        let w = (stage.width() * scale).ceil() as i32;
        let h = (stage.height() * scale).ceil() as i32;
        if self.layer.is_none() {
            self.layer = Some(graphics.layer(self.hwnd, w, h)?);
        }
        self.editor
            .update(self.hwnd, island.bubbles.input(), stage.left, scale)?;
        let island = &ui.modules.island;
        graphics.draw(self.layer.as_mut().unwrap(), scale, |canvas| {
            canvas.translate((-stage.left, -stage.top));
            let drawing = Drawing { canvas, fonts };
            island.bubbles.draw(&drawing);
            canvas.save();
            canvas.concat(&transform);
            ui.island(&drawing, face);
            canvas.restore();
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
                    let x = |v: f32| (v - stage.left) * scale;
                    let y = |v: f32| (v - stage.top) * scale;
                    if transform.is_scale_translate() {
                        let rect = transform.map_rect(rect).0;
                        let left = x(rect.left).floor() as i32;
                        let top = y(rect.top).floor() as i32;
                        let right = x(rect.right).ceil() as i32;
                        let bottom = y(rect.bottom).ceil() as i32;
                        let diameter = (radius * scale * transform.scale_x() * 2.).round() as i32;
                        let region = CreateRoundRectRgn(
                            left - 1,
                            top - 1,
                            right + 2,
                            bottom + 2,
                            diameter,
                            diameter,
                        );
                        let bounds = CreateRectRgn(left, top, right, bottom);
                        CombineRgn(Some(region), Some(region), Some(bounds), RGN_AND);
                        let _ = DeleteObject(bounds.into());
                        return region;
                    }
                    let rect = rect.with_outset((1. / scale, 1. / scale));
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
                            x: x(point.x).round() as i32,
                            y: y(point.y).round() as i32,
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
                for (i, rect) in pieces.iter().enumerate() {
                    if rect.is_empty() {
                        continue;
                    }
                    let diameter = (rect.height().min(if i == 3 { 44. } else { rect.width() })
                        * scale)
                        .round() as i32;
                    let part = CreateRoundRectRgn(
                        ((rect.left - stage.left) * scale).floor() as i32,
                        (rect.top * scale).floor() as i32,
                        ((rect.right - stage.left) * scale).ceil() as i32 + 1,
                        (rect.bottom * scale).ceil() as i32 + 1,
                        diameter,
                        diameter,
                    );
                    if !part.is_invalid() {
                        CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
                        let _ = DeleteObject(part.into());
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
            self.pieces = pieces;
            self.frame = Some((face, transform, shadow));
        }
        ui.modules.island.dirty = false;
        Ok(())
    }

    pub fn shadow(&self, canvas: &Canvas) {
        if let Some((_, transform, bounds)) = self.frame {
            let mut shadow = ink(0x58000000);
            shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 5., true));
            canvas.save();
            canvas.translate((0., 5.));
            canvas.concat(&transform);
            canvas.draw_rrect(bounds, &shadow);
            canvas.restore();
            canvas.save();
            canvas.translate((0., 5.));
            for (i, rect) in self.pieces.iter().enumerate() {
                if !rect.is_empty() {
                    let r = if i == 3 { 22. } else { rect.height() * 0.5 };
                    canvas.draw_round_rect(*rect, r, r, &shadow);
                }
            }
            canvas.restore();
        }
    }
}
