use super::Shared;
use skia_safe::{Color, HSV};

#[derive(Clone)]
pub struct ColorValue(Shared<(u32, HSV)>);

impl ColorValue {
    pub fn new(argb: u32) -> Self {
        Self(Shared::new((argb, Color::from(argb).to_hsv())))
    }

    pub fn get(&self) -> u32 {
        self.0.get().0
    }

    pub fn set(&self, argb: u32) {
        self.0.set((argb, Color::from(argb).to_hsv()));
    }

    pub fn hsv(&self) -> HSV {
        self.0.get().1
    }

    pub fn set_hsv(&self, hsv: HSV) {
        let c = hsv.to_color((self.get() >> 24) as u8);
        self.0
            .set((u32::from_be_bytes([c.a(), c.r(), c.g(), c.b()]), hsv));
    }

    pub fn set_alpha(&self, alpha: u8) {
        self.0
            .set((self.get() & 0xffffff | (alpha as u32) << 24, self.hsv()));
    }
}
