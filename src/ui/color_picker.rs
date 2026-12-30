use super::Action;
use crate::{
    common::value::ColorValue,
    utility::drawing_utility::{Drawing, ink},
};
use skia_safe::{
    Color4f, HSV, PathBuilder, RRect, Rect, TileMode,
    gradient::{Colors, Gradient, Interpolation, shaders},
    paint,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorPart {
    Palette,
    Hue,
    Alpha,
}

pub(super) fn draw(
    d: &Drawing,
    label: &str,
    key: &'static str,
    color: &ColorValue,
    mid: f32,
    region: &mut impl FnMut(Rect, Action) -> bool,
) {
    let canvas = d.canvas;
    let hsv = color.hsv();
    let argb = color.get();
    let rgb = argb & 0xffffff;
    let alpha = (argb >> 24) as f32 / 255.;
    let gradient = |rect: Rect, radius: f32, vertical: bool, stops: &[Color4f]| {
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
        canvas.draw_round_rect(rect, radius, radius, ink(0xffffffff).set_shader(shader));
    };
    let checker = |rect: Rect, radius: f32| {
        canvas.save();
        canvas.clip_rrect(RRect::new_rect_xy(rect, radius, radius), None, true);
        canvas.draw_rect(rect, &ink(0xff68686e));
        let mut path = PathBuilder::new();
        for row in 0..(rect.height() / 7.).ceil() as usize {
            for col in ((row % 2)..(rect.width() / 7.).ceil() as usize).step_by(2) {
                path.add_rect(
                    Rect::from_xywh(
                        rect.left + col as f32 * 7.,
                        rect.top + row as f32 * 7.,
                        7.,
                        7.,
                    ),
                    None,
                    None,
                );
            }
        }
        canvas.draw_path(&path.detach(), &ink(0xffadadb2));
        canvas.restore();
    };
    let marker = |x: f32, y: f32, hover: bool| {
        let radius = if hover { 7. } else { 6. };
        let mut ring = ink(0xaa000000);
        ring.set_style(paint::Style::Stroke).set_stroke_width(4.);
        canvas.draw_circle((x, y), radius, &ring);
        canvas.draw_circle(
            (x, y),
            radius,
            ring.set_color(skia_safe::Color::WHITE).set_stroke_width(2.),
        );
    };

    d.text(label, 166., mid - 41., 16., 0xfff5f5f8, 0.);
    let preview = Rect::from_xywh(166., mid - 18., 114., 42.);
    checker(preview, 9.);
    d.round(preview, 9., argb);
    d.text(&format!("#{rgb:06X}"), 166., mid + 44., 14., 0xffb9b9c0, 0.);

    let palette = Rect::from_xywh(312., mid - 53., 272., 106.);
    let hue = HSV::from((hsv.h, 1., 1.)).to_color(255);
    gradient(palette, 10., false, &[0xffffffff.into(), hue.into()]);
    gradient(palette, 10., true, &[0u32.into(), 0xff000000.into()]);
    let hover = region(palette, Action::Picker(key, ColorPart::Palette));
    marker(
        palette.left + hsv.s * palette.width(),
        palette.bottom - hsv.v * palette.height(),
        hover,
    );

    for (part, title, readout, y, t) in [
        (
            ColorPart::Hue,
            "Hue",
            format!("{:.0}°", hsv.h),
            mid - 14.,
            hsv.h / 360.,
        ),
        (
            ColorPart::Alpha,
            "Alpha",
            format!("{:.0}%", alpha * 100.),
            mid + 45.,
            alpha,
        ),
    ] {
        let bar = Rect::from_xywh(618., y - 7., 242., 14.);
        d.text(title, bar.left, y - 26., 14., 0xfff5f5f8, 0.);
        d.text(&readout, bar.right, y - 26., 14., 0xffb9b9c0, 1.);
        if part == ColorPart::Alpha {
            checker(bar, 7.);
            gradient(bar, 7., false, &[rgb.into(), (0xff000000 | rgb).into()]);
        } else {
            gradient(
                bar,
                7.,
                false,
                &[
                    0xffff0000, 0xffffff00, 0xff00ff00, 0xff00ffff, 0xff0000ff, 0xffff00ff,
                    0xffff0000,
                ]
                .map(Color4f::from),
            );
        }
        let hover = region(
            Rect::from_xywh(bar.left, y - 14., bar.width(), 28.),
            Action::Picker(key, part),
        );
        marker(bar.left + bar.width() * t, y, hover);
    }
}
