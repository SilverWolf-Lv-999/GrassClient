use crate::common::value::{BooleanValue, NumberValue, Settings};
use crate::utility::drawing_utility::{Drawing, ink};

#[allow(non_snake_case)]
pub struct Crosshair {
    pub centerDot: BooleanValue,
    pub outline: BooleanValue,
    pub length: NumberValue,
    pub gap: NumberValue,
    pub stroke: NumberValue,
}

impl Crosshair {
    pub fn new(settings: &mut Settings) -> Self {
        Self {
            centerDot: settings.register(
                "CrosshairCenterDot",
                "Center dot",
                BooleanValue::new(false),
            ),
            outline: settings.register("CrosshairOutline", "Outline", BooleanValue::new(true)),
            length: settings.register(
                "CrosshairLength",
                "Line length",
                NumberValue::new(7., 3.0..=25., 1., " px"),
            ),
            gap: settings.register(
                "CrosshairGap",
                "Center gap",
                NumberValue::new(3., 1.0..=12., 1., " px"),
            ),
            stroke: settings.register(
                "CrosshairStroke",
                "Line width",
                NumberValue::new(2., 1.0..=6., 1., " px"),
            ),
        }
    }

    pub fn draw(&self, d: &Drawing, cx: f32, cy: f32, accent: u32) {
        let gap = self.gap.get();
        let end = gap + self.length.get();
        let stroke = self.stroke.get();
        for (extra, color) in [(2., 0xa0000000), (0., accent)] {
            if extra > 0. && !self.outline.get() {
                continue;
            }
            for (dx, dy) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                d.line(
                    (cx + dx * gap, cy + dy * gap),
                    (cx + dx * end, cy + dy * end),
                    stroke + extra,
                    color,
                );
            }
            if self.centerDot.get() {
                d.canvas
                    .draw_circle((cx, cy), (stroke + extra) / 2., &ink(color));
            }
        }
    }
}
