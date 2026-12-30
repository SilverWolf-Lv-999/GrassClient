use crate::utility::drawing_utility::{Drawing, ink};

#[allow(non_snake_case)]
pub struct Crosshair {
    pub centerDot: bool,
    pub outline: bool,
    pub length: f32,
    pub gap: f32,
    pub stroke: f32,
}

impl Default for Crosshair {
    fn default() -> Self {
        Self {
            centerDot: false,
            outline: true,
            length: 7.,
            gap: 3.,
            stroke: 2.,
        }
    }
}

impl Crosshair {
    pub fn draw(&self, d: &Drawing, cx: f32, cy: f32, accent: u32) {
        for (extra, color) in [(2., 0xa0000000), (0., accent)] {
            if extra > 0. && !self.outline {
                continue;
            }
            for (dx, dy) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                d.line(
                    (cx + dx * self.gap, cy + dy * self.gap),
                    (
                        cx + dx * (self.gap + self.length),
                        cy + dy * (self.gap + self.length),
                    ),
                    self.stroke + extra,
                    color,
                );
            }
            if self.centerDot {
                d.canvas
                    .draw_circle((cx, cy), (self.stroke + extra) / 2., &ink(color));
            }
        }
    }
}
