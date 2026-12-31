use crate::modules::events::Listeners;
use crate::modules::{Category, Module, ModuleBase, ModuleEvent, ModuleLifecycle, Render2D};
use crate::utility::drawing_utility::ink;
use skia_safe::{Point, Rect};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

struct Notice {
    id: usize,
    name: &'static str,
    enabled: bool,
    created: Instant,
}

pub struct Notifcation {
    pub(in crate::modules) base: ModuleBase,
    queue: VecDeque<Notice>,
    serial: usize,
    pub inset: Point,
}

impl Notifcation {
    pub fn new() -> Self {
        let base = ModuleBase::new("Notifcation", Category::Render, true, None);
        Self {
            base,
            queue: Default::default(),
            serial: 0,
            inset: Default::default(),
        }
    }

    const LIFETIME: Duration = Duration::from_millis(3000);

    pub fn push(&mut self, name: &'static str, enabled: bool) {
        if self.queue.len() == 4 {
            self.queue.pop_front();
        }
        self.serial = self.serial.wrapping_add(1);
        self.queue.push_back(Notice {
            id: self.serial,
            name,
            enabled,
            created: Instant::now(),
        });
    }

    fn tick(&mut self, now: Instant, redraw: &mut bool) -> u32 {
        if self.queue.is_empty() {
            return u32::MAX;
        }
        *redraw = true;
        while self
            .queue
            .front()
            .is_some_and(|n| now.duration_since(n.created) >= Self::LIFETIME)
        {
            self.queue.pop_front();
        }
        if self.queue.is_empty() { u32::MAX } else { 16 }
    }

    fn draw(&self, e: &Render2D) {
        let (d, width, height, now) = (e.drawing, e.width, e.height, e.now);
        let mut bottom = height - self.inset.y - 16.;
        for notice in self.queue.iter().rev() {
            let age = now.duration_since(notice.created).as_secs_f32();
            let left = Self::LIFETIME.as_secs_f32() - age;
            let enter = 1. - (1. - age / 0.18).clamp(0., 1.).powi(3);
            let fade = (left / 0.22).clamp(0., 1.);
            let opacity = enter * fade;
            let x = width - self.inset.x - 266. + 42. * (1. - opacity);
            let y = bottom - 62.;
            let tint = |rgb: u32, alpha: f32| rgb | (((alpha * opacity).round() as u32) << 24);
            let accent = if notice.enabled { 0x39d5a0 } else { 0xff586e };
            let bounds = Rect::from_xywh(x, y, 250., 62.);
            e.component(Module::Notifcation, notice.id, bounds, || {
                d.round(bounds.with_offset((0., 2.)), 10., tint(0x000000, 32.));
                d.round(bounds, 10., tint(0x1a1b20, 190.));
                d.text(notice.name, x + 14., y + 18., 18., tint(0xffffff, 255.), 0.);
                d.text(
                    if notice.enabled {
                        "Enabled"
                    } else {
                        "Disabled"
                    },
                    x + 14.,
                    y + 41.,
                    15.,
                    tint(0xe4e6ec, 205.),
                    0.,
                );
                let color = tint(accent, 245.);
                d.round(
                    Rect::from_xywh(x + 206., y + 23., 28., 16.),
                    8.,
                    tint(accent, 68.),
                );
                d.canvas.draw_circle(
                    (x + if notice.enabled { 226. } else { 214. }, y + 31.),
                    5.,
                    &ink(color),
                );
                let remaining = (left / Self::LIFETIME.as_secs_f32()).clamp(0., 1.);
                d.round(
                    Rect::from_xywh(x + 4., bottom - 3.5, 242. * remaining, 3.5),
                    1.75,
                    color,
                );
            });
            bottom -= 73. * enter;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_queue_expires_and_clears_the_last_frame() {
        let mut notices = Notifcation::new();
        for n in 0..6 {
            notices.push("Clock", n % 2 == 0);
        }
        assert_eq!(notices.queue.len(), 4);
        assert!(!notices.queue.back().unwrap().enabled);
        let mut redraw = false;
        let now = Instant::now();
        assert_eq!(notices.tick(now, &mut redraw), 16);
        assert!(redraw);
        redraw = false;
        assert_eq!(
            notices.tick(now + Notifcation::LIFETIME, &mut redraw),
            u32::MAX
        );
        assert!(redraw && notices.queue.is_empty());
        redraw = false;
        assert_eq!(
            notices.tick(now + Notifcation::LIFETIME, &mut redraw),
            u32::MAX
        );
        assert!(!redraw);
    }
}

impl ModuleLifecycle for Notifcation {
    fn listeners(&self) -> Listeners {
        Listeners {
            tick: Some(|m, e| m.notifcation.tick(e.now, e.redraw)),
            hud: Some(|m, e| m.notifcation.draw(e)),
            layer: u8::MAX,
            toggle: Some(|m, id, enabled| m.notifcation.push(m[id].name, enabled)),
            ..Default::default()
        }
    }

    fn on_disable(&mut self) -> ModuleEvent {
        self.queue.clear();
        ModuleEvent::RedrawHud
    }
}
