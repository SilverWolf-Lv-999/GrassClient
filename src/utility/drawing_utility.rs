use anyhow::{Context, Result};
use skia_safe::{
    BlurStyle, Canvas, Color, Font, FontMgr, FontStyle, MaskFilter, Paint, Path, Rect, Typeface,
    font_style, paint,
};

pub fn load_icon(data: &str) -> Path {
    let mut path = Path::from_svg(data).expect("Invalid embedded SVG path");
    path.set_fill_type(skia_safe::PathFillType::EvenOdd);
    path
}

pub struct Fonts {
    latin: Typeface,
    strong: Typeface,
    symbols: Typeface,
}

impl Fonts {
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
        })
    }
}

pub struct Drawing<'a> {
    pub canvas: &'a Canvas,
    pub fonts: &'a Fonts,
}

pub fn ink(color: u32) -> Paint {
    let mut p = Paint::default();
    p.set_anti_alias(true).set_color(Color::from(color));
    p
}

impl Drawing<'_> {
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
