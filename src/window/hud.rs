use anyhow::{Context, Result, ensure};
use skia_safe::{Color, Surface, surfaces};
use std::{ffi::c_void, mem::size_of, ptr};
use windows::Win32::{
    Foundation::{COLORREF, HWND, POINT, SIZE},
    Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        HBITMAP, HDC, HGDIOBJ, ReleaseDC, SelectObject,
    },
    UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow},
};

/// CPU-backed layered surface for the fullscreen HUD.
///
/// The HUD needs cross-process click-through, which requires WS_EX_LAYERED.
/// Rendering it through a DirectComposition swap chain as well makes DWM
/// alternate between the composition visual and the layered window's opaque
/// black surface. Supplying that layered surface directly with per-pixel alpha
/// keeps the HUD transparent and click-through without two competing pixel
/// providers.
pub(super) struct HudLayer {
    hwnd: HWND,
    surface: Surface,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: usize,
    height: usize,
}

impl HudLayer {
    pub fn new(hwnd: HWND, width: i32, height: i32) -> Result<Self> {
        let surface = surfaces::raster_n32_premul((width, height))
            .context("HUD raster surface creation failed")?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // A negative height requests a top-down bitmap, matching Skia.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            ensure!(!dc.is_invalid(), "HUD memory DC creation failed");
            let mut pixels = ptr::null_mut::<c_void>();
            let bitmap =
                match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0) {
                    Ok(bitmap) => bitmap,
                    Err(error) => {
                        let _ = DeleteDC(dc);
                        return Err(error).context("HUD DIB creation failed");
                    }
                };
            ensure!(!pixels.is_null(), "HUD DIB returned a null pixel buffer");
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self {
                hwnd,
                surface,
                dc,
                bitmap,
                previous,
                bits: pixels.cast(),
                width: width as usize,
                height: height as usize,
            })
        }
    }

    pub fn draw(&mut self, scale: f32, paint: impl FnOnce(&skia_safe::Canvas)) -> Result<()> {
        let canvas = self.surface.canvas();
        canvas.clear(Color::TRANSPARENT);
        canvas.save();
        canvas.scale((scale, scale));
        paint(canvas);
        canvas.restore();

        let pixmap = self
            .surface
            .peek_pixels()
            .context("HUD raster pixels unavailable")?;
        let info = pixmap.info();
        ensure!(
            info.width() as usize == self.width && info.height() as usize == self.height,
            "HUD raster size changed unexpectedly"
        );
        let stride = self.width * 4;
        ensure!(
            pixmap.row_bytes() >= stride,
            "HUD raster row is smaller than expected"
        );
        unsafe {
            let source = pixmap.addr().cast::<u8>();
            for row in 0..self.height {
                ptr::copy_nonoverlapping(
                    source.add(row * pixmap.row_bytes()),
                    self.bits.add(row * stride),
                    stride,
                );
            }
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let origin = POINT { x: 0, y: 0 };
            let destination = POINT { x: 0, y: 0 };
            let size = SIZE {
                cx: self.width as i32,
                cy: self.height as i32,
            };
            let screen = GetDC(None);
            ensure!(!screen.is_invalid(), "HUD screen DC unavailable");
            let result = UpdateLayeredWindow(
                self.hwnd,
                Some(screen),
                Some(&destination),
                Some(&size),
                Some(self.dc),
                Some(&origin),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = ReleaseDC(None, screen);
            result?;
        }
        Ok(())
    }
}

impl Drop for HudLayer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
