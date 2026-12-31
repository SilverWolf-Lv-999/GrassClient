use super::{Module, ModulesManager};
use crate::utility::drawing_utility::Drawing;
use skia_safe::Rect;
use std::time::Instant;

pub(super) struct ClientTick<'a> {
    pub now: Instant,
    pub redraw: &'a mut bool,
}

pub struct Render2D<'a> {
    pub(crate) hide: &'a super::render::HideRender,
    pub(crate) now: Instant,
    pub drawing: &'a Drawing<'a>,
    pub width: f32,
    pub height: f32,
    pub accent: u32,
}

pub struct RenderIsland<'a> {
    pub drawing: &'a Drawing<'a>,
    pub bounds: Rect,
    pub accent: u32,
}

type TickHandler = fn(&mut ModulesManager, &mut ClientTick) -> u32;
type HudHandler = fn(&ModulesManager, &Render2D);
type IslandHandler = fn(&ModulesManager, &RenderIsland);
type ToggleHandler = fn(&mut ModulesManager, Module, bool);

#[derive(Default)]
pub(super) struct Listeners {
    pub tick: Option<TickHandler>,
    pub hud: Option<HudHandler>,
    pub island: Option<IslandHandler>,
    pub toggle: Option<ToggleHandler>,
    pub state_changed: Option<fn(&mut ModulesManager)>,
    pub layer: u8,
}

#[derive(Default)]
pub(super) struct EventBus {
    ticks: Vec<(Module, TickHandler)>,
    hud: Vec<(Module, u8, HudHandler)>,
    island: Vec<(Module, IslandHandler)>,
    toggles: Vec<(Module, ToggleHandler)>,
}

impl EventBus {
    pub fn set_tick(&mut self, id: Module, handler: Option<TickHandler>) {
        self.ticks.retain(|entry| entry.0 != id);
        if let Some(handler) = handler {
            let index = self
                .ticks
                .partition_point(|entry| (entry.0 as usize) < id as usize);
            self.ticks.insert(index, (id, handler));
        }
    }

    pub fn subscribe(&mut self, id: Module, listeners: Listeners) {
        if let Some(handler) = listeners.tick {
            self.set_tick(id, Some(handler));
        }
        if let Some(handler) = listeners.hud {
            let key = (listeners.layer, id as usize);
            let index = self
                .hud
                .partition_point(|&(owner, layer, _)| (layer, owner as usize) < key);
            self.hud.insert(index, (id, listeners.layer, handler));
        }
        if let Some(handler) = listeners.island {
            self.island.push((id, handler));
        }
        if let Some(handler) = listeners.toggle {
            self.toggles.push((id, handler));
        }
    }

    pub fn unsubscribe(&mut self, id: Module) {
        self.ticks.retain(|entry| entry.0 != id);
        self.hud.retain(|entry| entry.0 != id);
        self.island.retain(|entry| entry.0 != id);
        self.toggles.retain(|entry| entry.0 != id);
    }
}

impl ModulesManager {
    pub fn post_tick(&mut self, redraw: &mut bool) -> u32 {
        let mut event = ClientTick {
            now: Instant::now(),
            redraw,
        };
        let mut wait = u32::MAX;
        for i in 0..self.events.ticks.len() {
            let handler = self.events.ticks[i].1;
            wait = wait.min(handler(self, &mut event));
        }
        wait
    }

    pub fn post_render(&self, event: Render2D) {
        for &(_, _, handler) in &self.events.hud {
            handler(self, &event);
        }
        event.hide.finish(event.now);
    }

    pub fn post_island(&self, event: RenderIsland) {
        for &(_, handler) in &self.events.island {
            handler(self, &event);
        }
    }

    pub fn feedback(&mut self, id: Module, enabled: bool) {
        self.pendingSound = Some(enabled);
        for i in 0..self.events.toggles.len() {
            let handler = self.events.toggles[i].1;
            handler(self, id, enabled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscriptions_follow_enabled_modules_and_preserve_layers() {
        use Module::*;
        let mut modules = ModulesManager::default();
        for _ in 0..3 {
            for id in [
                Mouse,
                Watermark,
                Watermark,
                DynamicIsLand,
                Lyrics,
                Notifcation,
                Notifcation,
            ] {
                modules.toggle(id);
            }
            let hud = modules
                .events
                .hud
                .iter()
                .map(|entry| entry.0)
                .collect::<Vec<_>>();
            assert_eq!(
                hud,
                [Watermark, ArrayList, Crosshair, Mouse, Lyrics, Notifcation]
            );
            assert_eq!(modules.events.toggles.len(), 1);
            assert_eq!(modules.events.island.len(), 1);
            for (id, expected) in [(Lyrics, 1), (DynamicIsLand, 0), (Lyrics, 1), (Lyrics, 0)] {
                modules.toggle(id);
                assert_eq!(
                    modules
                        .events
                        .ticks
                        .iter()
                        .filter(|entry| entry.0 == Lyrics)
                        .count(),
                    expected
                );
            }
            modules.toggle(Mouse);
            assert!(modules.events.island.is_empty());
            assert_eq!(modules.events.ticks.len(), 2);
        }
    }
}
