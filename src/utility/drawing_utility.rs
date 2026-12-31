use anyhow::{Context, Result};
use skia_safe::{
    BlurStyle, Canvas, Color, Color4f, Font, FontMgr, FontStyle, MaskFilter, Paint, Path, Rect,
    TileMode, Typeface, font_style,
    gradient::{Colors, Gradient, Interpolation, shaders},
    paint,
};

pub fn load_icon(data: &str) -> Path {
    let mut path = Path::from_svg(data).expect("Invalid embedded SVG path");
    path.set_fill_type(skia_safe::PathFillType::EvenOdd);
    path
}

pub struct Fonts {
    manager: FontMgr,
    latin: Typeface,
    strong: Typeface,
    symbols: Typeface,
}

impl Fonts {
    pub fn fit_line<'a>(
        &self,
        text: &'a str,
        size: f32,
        width: f32,
        ellipsis: bool,
    ) -> (Option<skia_safe::TextBlob>, &'a str) {
        let mut high = text.char_indices().nth(160).map_or(text.len(), |(i, _)| i);
        if high == text.len()
            && let Some((blob, length)) = self.text_blob(text, size)
            && length <= width
        {
            return (Some(blob), "");
        }
        let available = if ellipsis { width - size } else { width };
        let mut low = 0;
        while low < high {
            let mid = text.ceil_char_boundary((low + high).div_ceil(2));
            if self
                .text_blob(&text[..mid], size)
                .is_some_and(|(_, w)| w <= available)
            {
                low = mid;
            } else {
                high = text.floor_char_boundary(mid - 1);
            }
        }
        if !ellipsis {
            while low > 0
                && text[low..].starts_with(|c| "，。！？、：；）》】”’…,.!?;:)]".contains(c))
            {
                let previous = text.floor_char_boundary(low - 1);
                if previous == 0 {
                    break;
                }
                low = previous;
            }
        }
        let (line, rest) = text.split_at(low);
        let blob = if ellipsis && !rest.is_empty() {
            self.text_blob(&format!("{}…", line.trim_end()), size)
        } else {
            self.text_blob(line, size)
        };
        (blob.map(|(blob, _)| blob), rest.trim_start())
    }

    pub fn text_blob(&self, text: &str, size: f32) -> Option<(skia_safe::TextBlob, f32)> {
        self.styled_blob(text, size, false)
    }

    pub fn styled_blob(
        &self,
        text: &str,
        size: f32,
        strong: bool,
    ) -> Option<(skia_safe::TextBlob, f32)> {
        let mut builder = skia_safe::TextBlobBuilder::new();
        let latin = if strong { &self.strong } else { &self.latin };
        let mut width = 0.;
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let missing = |c: char| latin.unichar_to_glyph(c as i32) == 0;
            let fallback = missing(first)
                .then(|| {
                    self.manager.match_family_style_character(
                        "Segoe UI",
                        FontStyle::normal(),
                        &["zh-CN"],
                        first as i32,
                    )
                })
                .flatten();
            let face = fallback.as_ref().unwrap_or(latin);
            let mut font = Font::from_typeface(face, size);
            font.set_embolden(strong && fallback.is_some());
            font.set_subpixel(true).set_linear_metrics(true);
            let end = rest
                .char_indices()
                .skip(1)
                .find(|&(_, c)| {
                    face.unichar_to_glyph(c as i32) == 0 || (fallback.is_some() && !missing(c))
                })
                .map_or(rest.len(), |(i, _)| i);
            let (run, tail) = rest.split_at(end);
            let glyphs = builder.alloc_run(&font, run.chars().count(), (width, 0.), None);
            font.text_to_glyphs(run, glyphs);
            width += font.measure_str(run, None).0;
            rest = tail;
        }
        Some((builder.make()?, width))
    }

    pub fn load() -> Result<Self> {
        let manager = FontMgr::new();
        let face = |name: &str| manager.match_family_style(name, FontStyle::normal());
        Ok(Self {
            latin: face("Segoe UI").context("Segoe UI missing")?,
            strong: manager
                .match_family_style(
                    "Segoe UI",
                    FontStyle::new(
                        font_style::Weight::SEMI_BOLD,
                        font_style::Width::NORMAL,
                        font_style::Slant::Upright,
                    ),
                )
                .context("Segoe UI Semibold missing")?,
            symbols: face("Segoe Fluent Icons")
                .or_else(|| face("Segoe MDL2 Assets"))
                .context("Segoe icons missing")?,
            manager,
        })
    }
}

pub struct Drawing<'a> {
    pub canvas: &'a Canvas,
    pub fonts: &'a Fonts,
}

pub fn blend(from: u32, to: u32, t: f32) -> u32 {
    let a = from.to_be_bytes();
    let b = to.to_be_bytes();
    u32::from_be_bytes(std::array::from_fn(|i| {
        (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8
    }))
}

pub fn ink(color: u32) -> Paint {
    let mut p = Paint::default();
    p.set_anti_alias(true).set_color(Color::from(color));
    p
}

impl Drawing<'_> {
    pub fn grass_icon(&self, bounds: Rect) {
        static ICON: std::sync::OnceLock<skia_safe::Image> = std::sync::OnceLock::new();
        let icon = ICON.get_or_init(|| {
            skia_safe::Image::from_encoded(skia_safe::Data::new_copy(include_bytes!(
                "../../assets/grass.ico"
            )))
            .expect("Invalid embedded grass.ico")
        });
        self.canvas.draw_image_rect_with_sampling_options(
            icon,
            None,
            bounds,
            skia_safe::FilterMode::Linear,
            &Paint::default(),
        );
    }

    pub fn panel(&self, rect: Rect, radius: f32, color: u32, glow: f32) {
        let mut shadow = ink(0x70000000);
        shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 9., true));
        self.canvas
            .draw_round_rect(rect.with_offset((0., 5.)), radius, radius, &shadow);
        self.round(rect, radius, color);
        let mut border = ink(0x20ffffff);
        border.set_style(paint::Style::Stroke).set_stroke_width(1.);
        self.canvas.draw_round_rect(rect, radius, radius, &border);
        if glow > 0. {
            border
                .set_color(Color::from_argb((glow * 2.) as u8, 205, 225, 255))
                .set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 3., true));
            self.canvas.draw_round_rect(rect, radius, radius, &border);
        }
    }

    pub fn round(&self, rect: Rect, radius: f32, color: u32) {
        self.canvas
            .draw_round_rect(rect, radius, radius, &ink(color));
    }

    pub fn gradient(&self, rect: Rect, radius: f32, vertical: bool, stops: &[Color4f]) {
        let end = if vertical {
            (rect.left, rect.bottom)
        } else {
            (rect.right, rect.top)
        };
        let shader = shaders::linear_gradient(
            ((rect.left, rect.top), end),
            &Gradient::new(
                Colors::new_evenly_spaced(stops, TileMode::Clamp, None),
                Interpolation::default(),
            ),
            None,
        );
        self.canvas
            .draw_round_rect(rect, radius, radius, ink(0xffffffff).set_shader(shader));
    }

    pub fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, color: u32) {
        self.canvas.draw_line(
            from,
            to,
            ink(color)
                .set_stroke_width(width)
                .set_stroke_cap(paint::Cap::Round),
        );
    }

    pub fn symbol(&self, path: &Path, x: f32, y: f32, size: f32, color: u32) {
        let bounds = path.bounds();
        let scale = size / bounds.width().max(bounds.height());
        self.canvas.save();
        self.canvas.translate((x, y));
        self.canvas.scale((scale, scale));
        self.canvas
            .translate((-bounds.center_x(), -bounds.center_y()));
        self.canvas.draw_path(path, &ink(color));
        self.canvas.restore();
    }

    pub fn key(&self, label: &str, bounds: Rect, down: bool, base: u32, accent: u32) {
        self.round(bounds, 8., if down { accent & 0xeeffffff } else { base });
        self.text(
            label,
            bounds.center_x(),
            bounds.center_y(),
            15.,
            if down { 0xff161619 } else { 0xffffffff },
            0.5,
        );
    }

    pub fn icon(&self, glyph: &str, x: f32, y: f32, size: f32, color: u32) {
        let font = Font::from_typeface(&self.fonts.symbols, size);
        let (_, bounds) = font.measure_str(glyph, None);
        self.canvas.draw_str(
            glyph,
            (x - bounds.center_x(), y - bounds.center_y()),
            &font,
            &ink(color),
        );
    }

    pub fn text(&self, text: &str, x: f32, y: f32, size: f32, color: u32, align: f32) -> f32 {
        if !text.is_ascii()
            && let Some((blob, width)) = self.fonts.text_blob(text, size)
        {
            if color != 0 {
                self.canvas.draw_text_blob(
                    &blob,
                    (x - align * width, y + size * 0.34),
                    &ink(color),
                );
            }
            return width;
        }
        let latin = if size >= 18. {
            &self.fonts.strong
        } else {
            &self.fonts.latin
        };
        let mut font = Font::from_typeface(latin, size);
        font.set_subpixel(true);
        let width = font.measure_str(text, None).0;
        if color != 0 {
            self.canvas.draw_str(
                text,
                (x - align * width, y + size * 0.34),
                &font,
                &ink(color),
            );
        }
        width
    }
}
pub fn shell_icon(path: &std::ffi::OsStr) -> Option<skia_safe::Image> {
    use windows::{
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::*,
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
                SIIGBF_SCALEUP,
            },
        },
        core::HSTRING,
    };
    unsafe {
        let path = HSTRING::from(path);
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
        let bitmap = item
            .GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_ICONONLY | SIIGBF_SCALEUP)
            .ok()?;
        let mut description = BITMAP::default();
        GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut description).cast()),
        );
        let (w, h) = (description.bmWidth, description.bmHeight);
        if w <= 0 || h <= 0 {
            let _ = DeleteObject(bitmap.into());
            return None;
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        let _ = DeleteObject(bitmap.into());
        if lines <= 0 || !pixels.chunks_exact(4).any(|pixel| pixel[3] != 0) {
            return None;
        }
        skia_safe::images::raster_from_data(
            &skia_safe::ImageInfo::new_n32_premul((w, h), None),
            skia_safe::Data::new_copy(&pixels),
            w as usize * 4,
        )
    }
}
