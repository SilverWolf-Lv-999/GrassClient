use super::{Action, Region};
use skia_safe::{Contains, Point, Rect};
use std::collections::HashMap;

#[derive(Default, Clone, Copy)]
pub(super) struct Motion {
    pub hover: f32,
    pub press: f32,
    pub position: Point,
}

#[derive(Default)]
pub(super) struct Controls {
    pub regions: Vec<Region>,
    pub states: HashMap<Action, Motion>,
    pub mouse: Point,
    pub held: Option<Action>,
    pub step: f32,
    pub moving: bool,
}

impl Controls {
    pub fn track(&mut self, bounds: Rect, action: Action, target: Point) -> Motion {
        self.regions.push(Region { bounds, action });
        let held = self.held == Some(action);
        let hover = (held || bounds.contains(self.mouse)) as u8 as f32;
        let state = self.states.entry(action).or_insert(Motion {
            position: target,
            ..Motion::default()
        });
        let follow = 1. - (1. - self.step).powi(2);
        for (value, goal, step) in [
            (&mut state.hover, hover, self.step),
            (&mut state.press, held as u8 as f32, self.step),
            (&mut state.position.x, target.x, follow),
            (&mut state.position.y, target.y, follow),
        ] {
            *value += (goal - *value) * step;
            if (*value - goal).abs() < 0.0005 {
                *value = goal;
            } else {
                self.moving = true;
            }
        }
        *state
    }

    pub fn button(&mut self, bounds: Rect, action: Action, selected: bool) -> Motion {
        self.track(bounds, action, Point::new(selected as u8 as f32, 0.))
    }
}
