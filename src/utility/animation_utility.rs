use skia_safe::{Matrix, Rect};
use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct Flip<T> {
    pub visible: T,
    phase: f32,
    last: Option<Instant>,
}

impl<T: Copy + PartialEq> Flip<T> {
    pub fn flip_to(&mut self, target: T, now: Instant, duration: Duration) -> bool {
        if duration.is_zero() {
            self.visible = target;
            self.phase = 0.;
            self.last = None;
            return false;
        }
        let step = self.last.map_or(0., |last| {
            now.saturating_duration_since(last).as_secs_f32() / duration.as_secs_f32()
        });
        let direction = if self.phase < 0. { -1. } else { 1. };
        if self.visible == target {
            self.phase = direction * (self.phase.abs() - step).max(0.);
        } else {
            let progress = (self.phase.abs() + step).min(1.);
            if progress >= 0.5 - 1e-6 {
                self.visible = target;
                self.phase = direction * (progress.max(0.5) - 1.);
            } else {
                self.phase = direction * progress;
            }
        }
        if self.phase.abs() < 1e-6 {
            self.phase = 0.;
        }
        let moving = self.visible != target || self.phase != 0.;
        self.last = moving.then_some(now);
        moving
    }

    pub fn transform(&self, face: Rect) -> Matrix {
        if self.phase == 0. {
            return Matrix::default();
        }
        let t = self.phase.abs();
        let angle = PI * self.phase * t * (3. - 2. * t);
        let (sin, cos) = angle.sin_cos();
        let zoom = 1. + 0.18 * (PI * t).sin();
        let mut matrix = Matrix::new_all(
            (cos * zoom).max(2. / face.width()),
            0.,
            0.,
            0.,
            zoom,
            0.,
            -0.32 * sin / face.width(),
            0.,
            1.,
        );
        matrix
            .pre_translate((-face.center_x(), -face.center_y()))
            .post_translate((
                face.center_x() - 0.2 * face.width() * sin * cos,
                face.center_y(),
            ));
        matrix
    }
}
