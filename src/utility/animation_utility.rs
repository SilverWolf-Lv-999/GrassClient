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

    pub fn turn_to(&mut self, target: T, now: Instant, duration: Duration) -> bool
    where
        T: Ord,
    {
        if self.phase > 0. && target.cmp(&self.visible) == self.other.cmp(&self.visible) {
            self.other = target;
        }
        let direction = if target > self.visible {
            Direction::Left
        } else {
            Direction::Right
        };
        self.flip_to(target, now, duration, direction)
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

    fn rebound(&self) -> f32 {
        let t = (self.phase.abs() / 0.24).min(1.);
        (4. * t * (1. - t)).powi(2)
    }

    pub fn transform(&self, face: Rect) -> Matrix {
        let zoom = 1. + 0.18 * (PI * self.phase.abs()).sin() - 0.095 * self.rebound();
        self.project(face, zoom, 0.32)
    }

    pub fn panel_transform(&self, face: Rect) -> Matrix {
        let strength = (174. / face.height()).min(1.);
        let zoom = 1. + strength * (0.08 * (PI * self.phase.abs()).sin() + 0.055 * self.rebound());
        self.project(face, zoom, 0.32 * strength)
    }

    fn project(&self, face: Rect, zoom: f32, depth: f32) -> Matrix {
        if self.phase == 0. {
            return Matrix::default();
        }
        let t = self.phase.abs();
        let angle = PI * self.phase * t * (3. - 2. * t);
        let (mut sin, cos) = angle.sin_cos();
        if matches!(self.direction, Direction::Right) {
            sin = -sin;
        }
        let compressed = (cos * zoom).max(2. / face.width());
        let perspective = -depth * sin / face.width();
        let shift = -0.2 * face.width() * sin * cos;
        let mut matrix = Matrix::new_all(compressed, 0., 0., 0., zoom, 0., perspective, 0., 1.);
        matrix
            .pre_translate((-face.center_x(), -face.center_y()))
            .post_translate((face.center_x() + shift, face.center_y()));
        matrix
    }
}

pub fn spring(mut value: f32, velocity: &mut f32, goal: f32, mut elapsed: f32) -> f32 {
    while elapsed > 0. {
        let dt = elapsed.min(1. / 240.);
        let acceleration = ((goal - value) * 1500. - *velocity * 52.).clamp(-110., 110.);
        *velocity = (*velocity + acceleration * dt).clamp(-8., 8.);
        value += *velocity * dt;
        elapsed -= dt;
    }
    value
}

pub fn spring_step(value: f32, velocity: &mut f32, goal: f32, elapsed: f32) -> Option<f32> {
    if elapsed > 0.5 {
        return None;
    }
    let next = spring(value, velocity, goal, elapsed);
    ((goal - next).abs() >= 0.003 || velocity.abs() >= 0.1).then_some(next)
}

#[derive(Default)]
pub struct Pager {
    pub index: usize,
    pub wheel: i32,
    pub position: f32,
    recoil: f32,
    velocity: f32,
    last: Option<Instant>,
}

impl Pager {
    pub fn scroll(&mut self, delta: i32, count: usize) {
        self.wheel += delta;
        let steps = self.wheel / 120;
        self.wheel %= 120;
        let origin = if steps < 0 && self.index as f32 > self.position + 1. {
            self.position.ceil() as usize
        } else if steps > 0 && (self.index as f32) < self.position - 1. {
            self.position.floor() as usize
        } else {
            self.index
        };
        self.index = origin
            .saturating_add_signed(steps as isize)
            .min(count.saturating_sub(1));
    }

    pub fn visual_position(&self) -> f32 {
        self.position + self.recoil
    }

    pub fn settle(&mut self, index: usize) {
        self.index = index;
        self.position = index as f32;
        self.recoil = 0.;
        self.velocity = 0.;
        self.last = None;
    }

    pub fn advance(&mut self, now: Instant) -> bool {
        let target = self.index;
        if self.last.is_none() && self.position == target as f32 {
            return false;
        }
        let elapsed = self
            .last
            .map_or(0., |last| now.saturating_duration_since(last).as_secs_f32());
        let goal = target as f32;
        let Some(x) = spring_step(self.visual_position(), &mut self.velocity, goal, elapsed) else {
            self.settle(target);
            return false;
        };
        let low = self.position.floor().min(goal);
        let high = self.position.ceil().max(goal);
        self.position = x.clamp(low, high);
        self.recoil = x - self.position;
        self.last = Some(now);
        true
    }

    pub fn transform(&self, face: Rect, index: usize) -> Matrix {
        let offset = index as f32 - self.visual_position();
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
