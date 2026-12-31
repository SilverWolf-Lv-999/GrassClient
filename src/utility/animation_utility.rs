use skia_safe::{Matrix, Rect};
use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub enum Direction {
    #[default]
    Left,
    Right,
}

#[derive(Default)]
pub struct Flip<T> {
    pub visible: T,
    other: T,
    phase: f32,
    last: Option<Instant>,
    direction: Direction,
    duration: Duration,
}

impl<T: Copy + PartialEq> Flip<T> {
    pub fn flip_to(
        &mut self,
        target: T,
        now: Instant,
        duration: Duration,
        turn: Direction,
    ) -> bool {
        if self.phase == 0. {
            self.other = target;
            self.direction = turn;
            self.duration = duration;
        }
        if duration.is_zero() {
            self.visible = target;
            self.phase = 0.;
            self.last = None;
            return false;
        }
        let step = self.last.map_or(0., |last| {
            now.saturating_duration_since(last).as_secs_f32() / self.duration.as_secs_f32()
        });
        let direction = if self.phase < 0. { -1. } else { 1. };
        if self.visible == target || self.other != target {
            self.phase = direction * (self.phase.abs() - step).max(0.);
        } else {
            let progress = (self.phase.abs() + step).min(1.);
            if progress >= 0.5 - 1e-6 {
                std::mem::swap(&mut self.visible, &mut self.other);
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

    pub fn blend(&self, page: T) -> (T, f32) {
        let t = self.phase.abs();
        let eased = t * t * (3. - 2. * t);
        if self.visible == page {
            (self.other, 1. - eased)
        } else if self.other == page {
            (self.visible, eased)
        } else {
            (self.visible, 0.)
        }
    }

    pub fn transform(&self, face: Rect) -> Matrix {
        if self.phase == 0. {
            return Matrix::default();
        }
        let t = self.phase.abs();
        let angle = PI * self.phase * t * (3. - 2. * t);
        let (mut sin, cos) = angle.sin_cos();
        if matches!(self.direction, Direction::Right) {
            sin = -sin;
        }
        let zoom = 1. + 0.18 * (PI * t).sin();
        let compressed = (cos * zoom).max(2. / face.width());
        let perspective = -0.32 * sin / face.width();
        let shift = -0.2 * face.width() * sin * cos;
        let mut matrix = Matrix::new_all(compressed, 0., 0., 0., zoom, 0., perspective, 0., 1.);
        matrix
            .pre_translate((-face.center_x(), -face.center_y()))
            .post_translate((face.center_x() + shift, face.center_y()));
        matrix
    }
}

pub fn horizontal_face(source: Rect, bounds: Rect, offset: f32) -> Matrix {
    let fraction = 1. - offset.abs();
    let tilt = offset * fraction * 0.28;
    let half = bounds.width() * 0.5;
    let mut matrix = Matrix::new_all(
        (fraction + offset * tilt) * bounds.width() / source.width(),
        0.,
        (offset + fraction * tilt) * half,
        0.,
        bounds.height() / source.height(),
        0.,
        2. * tilt / source.width(),
        0.,
        1.,
    );
    matrix
        .pre_translate((-source.center_x(), -source.center_y()))
        .post_translate((bounds.center_x(), bounds.center_y()));
    matrix
}

#[derive(Default)]
pub struct Pager {
    pub position: f32,
    velocity: f32,
    last: Option<Instant>,
}

impl Pager {
    pub fn settle(&mut self, index: usize) {
        self.position = index as f32;
        self.velocity = 0.;
        self.last = None;
    }

    pub fn advance(&mut self, target: usize, now: Instant) -> bool {
        if self.last.is_none() && self.position == target as f32 {
            return false;
        }
        let mut elapsed = self
            .last
            .map_or(0., |last| now.saturating_duration_since(last).as_secs_f32());
        if elapsed > 0.5 {
            self.settle(target);
            return false;
        }
        while elapsed > 0. {
            let dt = elapsed.min(1. / 240.);
            let distance = target as f32 - self.position;
            let acceleration = (distance * 841. - self.velocity * 50.).clamp(-110., 110.);
            self.velocity = (self.velocity + acceleration * dt).clamp(-8., 8.);
            self.position += self.velocity * dt;
            elapsed -= dt;
        }
        if (target as f32 - self.position).abs() < 0.002 && self.velocity.abs() < 0.1 {
            self.settle(target);
            return false;
        }
        self.last = Some(now);
        true
    }

    pub fn transform(&self, face: Rect, index: usize) -> Matrix {
        let offset = index as f32 - self.position;
        if offset == 0. {
            return Matrix::default();
        }
        let (sin, cos) = (offset * PI * 0.5).sin_cos();
        let half = face.height() * 0.5;
        let scale = 1. / (cos + sin.abs());
        let mut matrix = Matrix::new_all(
            1.,
            0.,
            0.,
            0.,
            cos * scale,
            half * sin * scale,
            0.,
            0.045 * sin / half,
            1. + 0.045 * (1. - cos),
        );
        matrix
            .pre_translate((-face.center_x(), -face.center_y()))
            .post_translate((face.center_x(), face.center_y()));
        matrix
    }
}
