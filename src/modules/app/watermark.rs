use crate::utility::drawing_utility::Drawing;
use skia_safe::Rect;

pub struct Watermark;

impl Watermark {
    pub fn draw(d: &Drawing) {
        d.round(Rect::from_xywh(18., 18., 130., 38.), 12., 0xd00c0d10);
        d.text("Grass Client", 83., 37., 18., 0xffffffff, 0.5);
    }
}
