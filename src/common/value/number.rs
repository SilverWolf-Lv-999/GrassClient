use super::Shared;
use std::ops::RangeInclusive;

#[derive(Clone)]
pub struct NumberValue {
    value: Shared<f32>,
    pub minimum: f32,
    pub maximum: f32,
    step: f32,
    precision: usize,
    unit: &'static str,
}

impl NumberValue {
    pub fn new(default: f32, range: RangeInclusive<f32>, step: f32, unit: &'static str) -> Self {
        let (minimum, maximum) = range.into_inner();
        assert!(minimum < maximum && step > 0. && default.is_finite());
        let number = Self {
            value: Shared::new(default),
            minimum,
            maximum,
            step,
            precision: [minimum, step]
                .map(|value| {
                    value
                        .to_string()
                        .split_once('.')
                        .map_or(0, |(_, fraction)| fraction.len())
                })
                .into_iter()
                .max()
                .unwrap_or_default(),
            unit,
        };
        number.set(default);
        number
    }

    pub fn get(&self) -> f32 {
        self.value.get()
    }

    pub fn set(&self, value: f32) {
        if value.is_finite() {
            let steps =
                ((value.clamp(self.minimum, self.maximum) - self.minimum) / self.step).round();
            self.value
                .set((self.minimum + steps * self.step).min(self.maximum));
        }
    }
}

impl std::fmt::Display for NumberValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.*}{}", self.precision, self.get(), self.unit)
    }
}
