use super::{ACCENTS, Action, LABELS, LIMITS, Page, Region, Ui};
use crate::modules::{Category, Module};
use crate::utility::drawing_utility::{Drawing, ink};
use crate::utility::input_utility::key_name;
use skia_safe::{Contains, Matrix, Point, Rect};
use std::time::Instant;

const WHITE: u32 = 0xfff5f5f8;
const MUTED: u32 = 0xffb9b9c0;

impl Ui {
    fn animate(&mut self, options: [bool; 7]) {
        let now = Instant::now();
        let step = 1. - (-18. * (now - self.lastFrame).as_secs_f32().min(0.03)).exp();
        self.lastFrame = now;
        let mut moving = false;
        let mut ease = |current: &mut f32, target: f32| {
            if (target - *current).abs() < 0.003 {
                *current = target;
            } else {
                *current += (target - *current) * step;
                moving = true;
            }
        };
        for (value, on) in self
            .transitions
            .iter_mut()
            .zip(Module::ALL.map(|id| self.modules[id].enabled))
            .chain(self.switches.iter_mut().zip(options))
        {
            ease(value, on as u8 as f32);
        }
        if self.held.is_none() {
            let strength = if self.tiltEnabled && self.pointer.x >= 0. {
                self.tiltStrength / 100.
            } else {
                0.
            };
            ease(
                &mut self.tilt.x,
                (self.pointer.x / 460. - 1.).clamp(-1., 1.) * strength,
            );
            ease(
                &mut self.tilt.y,
                (self.pointer.y / 302. - 1.).clamp(-1., 1.) * strength,
            );
        }
        self.dirty = moving;
        let Point { x, y } = self.tilt;
        self.transform = Matrix::new_all(
            1.,
            -0.006 * x,
            0.,
            0.006 * y,
            1.,
            0.,
            -0.000038 * x,
            -0.000045 * y,
            1.,
        );
        self.transform
            .pre_translate((-460., -302.))
            .post_translate((460., 302.));
    }

    pub fn gui(&mut self, d: &Drawing) {
        let options = self.options().map(|v| *v);
        self.animate(options);
        d.canvas.concat(&self.transform);
        let mouse = self.transform.invert().unwrap().map_point(self.pointer);
        let mut regions = std::mem::take(&mut self.regions);
        regions.clear();
        let mut region = |bounds: Rect, action| {
            regions.push(Region { bounds, action });
            bounds.contains(mouse)
        };
        let bg = ((self.opacity * 2.55).round() as u32) << 24 | 0x0e0e11;
        let glow = self.switches[5] * self.glowStrength;
        d.panel(Rect::from_xywh(24., 24., 96., 556.), 30., bg, glow);
        d.panel(Rect::from_xywh(134., 24., 762., 556.), 29., bg, glow);
        let accent = ACCENTS[self.accent];
        let tint = accent & 0x00ffffff;
        for (i, page) in Page::ALL.into_iter().enumerate() {
            let y = 61. + i as f32 * 75. + if i >= 5 { 14. } else { 0. };
            let hovered = region(Rect::from_xywh(28., y - 22., 88., 72.), Action::Tab(page));
            let selected = self.tab == page;
            if selected || hovered {
                d.round(
                    Rect::from_xywh(40., y - 17., 64., 34.),
                    17.,
                    if selected {
                        0x38_000000 | tint
                    } else {
                        0x16ffffff
                    },
                );
            }
            let color = if selected {
                accent
            } else if hovered {
                WHITE
            } else {
                MUTED
            };
            d.symbol(&self.icons.pages[i], 72., y, 20., color);
            d.text(page.name(), 72., y + 31., 14., color, 0.5);
        }
        d.line((44., 420.), (100., 420.), 1., 0x26ffffff);
        region(Rect::from_xywh(148., 29., 730., 68.), Action::Drag);
        if let Some(module) = self.detail {
            let back = Rect::from_xywh(155., 43., 40., 40.);
            let hover = region(back, Action::Back);
            d.round(back, 16., if hover { 0x33ffffff } else { 0xb0000000 });
            d.icon("\u{e72b}", 175., 63., 18., WHITE);
            d.text(self.modules[module].name, 210., 63., 19., WHITE, 0.);
            d.text(
                self.modules[module].category.name(),
                755.,
                63.,
                16.,
                MUTED,
                1.,
            );
        } else {
            d.text("Grass Client", 163., 63., 22., WHITE, 0.);
            d.line((302., 54.), (302., 72.), 1., 0x40ffffff);
            d.text(self.tab.name(), 321., 63., 17., accent, 0.);
            if !matches!(self.tab, Page::Theme | Page::Profiles) {
                let search = Rect::from_xywh(515., 44., 246., 38.);
                let hover = region(search, Action::Search);
                d.round(
                    search,
                    12.,
                    if hover || self.searching {
                        0xe0000000
                    } else {
                        0x96000000
                    },
                );
                d.icon("\u{e721}", 536., 63., 15., MUTED);
                if self.query.is_empty() && !self.searching {
                    d.text("Search all modules", 556., 63., 14., 0xff98989e, 0.);
                } else {
                    d.canvas.save();
                    d.canvas
                        .clip_rect(Rect::from_xywh(555., 45., 170., 36.), None, true);
                    let width = d.text(&self.query, 0., 0., 15., 0, 0.);
                    let x = 556_f32.min(721. - width);
                    d.text(&self.query, x, 63., 15., WHITE, 0.);
                    if self.searching {
                        d.line((x + width + 2., 55.), (x + width + 2., 71.), 1., WHITE);
                    }
                    d.canvas.restore();
                    if !self.query.is_empty() {
                        region(Rect::from_xywh(726., 44., 35., 38.), Action::Clear);
                        d.icon("\u{e711}", 741., 63., 12., WHITE);
                    }
                }
            }
        }
        for (x, icon, action) in [
            (810., "\u{e921}", Action::Hide),
            (852., "\u{e8bb}", Action::Close),
        ] {
            let rect = Rect::from_xywh(x - 18., 45., 36., 36.);
            if region(rect, action) {
                d.round(
                    rect,
                    12.,
                    if action == Action::Close {
                        0xb0d64848
                    } else {
                        0x22ffffff
                    },
                );
            }
            d.icon(icon, x, 63., 14., MUTED);
        }
        d.line((157., 100.), (873., 100.), 1., 0x13ffffff);

        self.content(d, options, &mut region);
        self.regions = regions;
    }

    fn content(
        &mut self,
        d: &Drawing,
        options: [bool; 7],
        region: &mut impl FnMut(Rect, Action) -> bool,
    ) {
        let accent = ACCENTS[self.accent];
        let tint = accent & 0x00ffffff;
        let mut rows = Vec::with_capacity(Module::ALL.len());
        let switch = |i: usize| (LABELS[i], Action::Switch(i));
        let slider = |name, i| (name, Action::Slider(i));
        let levels = self.levels().map(|v| *v);
        let mut top = 106.;
        let mut height: f32 = 74.;
        if let Some(module) = self.detail {
            let label = self.modules[module].name;
            rows.push((label, Action::Toggle(module)));
            rows.push(("Bind", Action::Bind));
            match module {
                Module::Crosshair => rows.extend([
                    switch(0),
                    switch(1),
                    slider("Line length", 0),
                    slider("Center gap", 1),
                    slider("Line width", 2),
                ]),
                Module::Keystrokes | Module::Mouse => {
                    rows.extend([
                        slider("Keyboard and mouse scale", 3),
                        slider("Background opacity", 4),
                    ]);
                }
                Module::Clock => rows.extend([switch(2), switch(3)]),
                _ => {}
            }
        } else if self.tab == Page::Profiles {
            rows.push(switch(6));
            if let Some(error) = self.bindError {
                d.text(error, 166., 205., 14., 0xffffa9a9, 0.);
            }
        } else if self.tab == Page::Theme {
            d.text("Accent color", 165., 131., 16., WHITE, 0.);
            for (i, color) in ACCENTS.into_iter().enumerate() {
                let x = 632. + i as f32 * 43.;
                let hover = region(Rect::from_xywh(x - 19., 112., 38., 38.), Action::Accent(i));
                d.canvas
                    .draw_circle((x, 131.), if hover { 15. } else { 13. }, &ink(color));
                if self.accent == i {
                    d.icon("\u{e73e}", x, 131., 13., 0xff121218);
                }
            }
            rows.extend([
                switch(4),
                slider("Tilt strength", 5),
                switch(5),
                slider("Glow strength", 6),
                slider("Panel opacity", 7),
            ]);
            d.line((157., 162.), (873., 162.), 1., 0x0dffffff);
            top = 163.;
            height = 79.;
        } else {
            let query = self.query.trim();
            for &module in &self.filtered {
                rows.push((self.modules[module].name, Action::Toggle(module)));
            }
            if rows.is_empty() {
                if query.is_empty() {
                    d.symbol(
                        &self.icons.pages[Category::Web as usize],
                        515.,
                        299.,
                        44.,
                        0x80ffffff,
                    );
                    d.text("No Web modules yet", 515., 355., 16., MUTED, 0.5);
                } else {
                    d.icon("\u{e721}", 515., 297., 28., MUTED);
                    d.text("No matching modules", 515., 340., 16., MUTED, 0.5);
                }
                return;
            }
        }
        height = height.min(462. / rows.len() as f32);
        for (index, (label, action)) in rows.iter().copied().enumerate() {
            let y = top + index as f32 * height;
            let mid = y + height * 0.5;
            let bounds = Rect::from_xywh(147., y + 3., 736., height - 6.);
            if index > 0 {
                d.line((164., y), (866., y), 1., 0x0fffffff);
            }
            if !matches!(action, Action::Slider(_)) && region(bounds, action) {
                d.round(bounds, 14., 0x0fffffff);
            }
            match action {
                Action::Toggle(_) | Action::Switch(_) => {
                    let (t, on) = match action {
                        Action::Toggle(module) => {
                            let i = module as usize;
                            let info = &self.modules[module];
                            if self.detail.is_none() {
                                d.text(label, 166., mid, 17., WHITE, 0.);
                                let mut right = 717.;
                                if let Some(key) = info.bind {
                                    let name = key_name(key);
                                    let w = (d.text(&name, 0., 0., 14., 0, 0.) + 26.).max(58.);
                                    d.round(
                                        Rect::from_xywh(right - w, mid - 15., w, 30.),
                                        9.,
                                        0x80000000,
                                    );
                                    d.text(&name, right - w / 2., mid, 14., MUTED, 0.5);
                                    right -= w + 18.;
                                }
                                if !self.query.is_empty() {
                                    d.text(info.category.name(), right, mid, 14., MUTED, 1.);
                                }
                                let more = Rect::from_xywh(738., mid - 20., 44., 40.);
                                if region(more, Action::Options(module)) {
                                    d.round(more, 12., 0x22ffffff);
                                }
                                d.icon("\u{e76c}", 760., mid, 14., MUTED);
                            } else {
                                d.text(label, 166., mid, 16., WHITE, 0.);
                            }
                            (self.transitions[i], info.enabled)
                        }
                        Action::Switch(i) => {
                            d.text(label, 166., mid, 16., WHITE, 0.);
                            (self.switches[i], options[i])
                        }
                        _ => unreachable!(),
                    };
                    d.round(Rect::from_xywh(810., mid - 17., 56., 34.), 17., 0x86000000);
                    d.round(
                        Rect::from_xywh(810., mid - 17., 56., 34.),
                        17.,
                        (((t * 75.) as u32) << 24) | tint,
                    );
                    d.canvas.draw_circle(
                        (827. + t * 22., mid),
                        12.5,
                        &ink(if on || t > 0.2 { accent } else { 0xff99999e }),
                    );
                }
                Action::Bind => {
                    let bind = self.modules[self.detail.unwrap()].bind;
                    d.text(label, 166., mid, 16., WHITE, 0.);
                    if let Some(error) = self.bindError {
                        d.text(error, 236., mid, 14., 0xffffa9a9, 0.);
                    } else if self.binding {
                        d.text(
                            "Delete to clear     Esc to cancel",
                            236.,
                            mid,
                            14.,
                            MUTED,
                            0.,
                        );
                    }
                    let name = if self.binding {
                        "Press a key...".to_owned()
                    } else {
                        bind.map(key_name).unwrap_or_else(|| "None".to_owned())
                    };
                    let right = if bind.is_some() { 817. } else { 866. };
                    let w = (d.text(&name, 0., 0., 15., 0, 0.) + 32.).max(104.);
                    d.round(
                        Rect::from_xywh(right - w, mid - 17., w, 34.),
                        11.,
                        if self.binding {
                            0x38000000 | tint
                        } else {
                            0x99000000
                        },
                    );
                    d.text(
                        &name,
                        right - w / 2.,
                        mid,
                        15.,
                        if self.binding { accent } else { WHITE },
                        0.5,
                    );
                    if bind.is_some() {
                        let clear = Rect::from_xywh(830., mid - 18., 36., 36.);
                        if region(clear, Action::ClearBind) {
                            d.round(clear, 11., 0x44ff7777);
                        }
                        d.icon("\u{e711}", 848., mid, 13., MUTED);
                    }
                }
                Action::Slider(i) => {
                    let value = levels[i];
                    let (min, max) = LIMITS[i];
                    let x = 172. + 686. * (value - min) / (max - min);
                    d.text(label, 166., mid - 12., 15., WHITE, 0.);
                    d.text(
                        &format!("{value:.0}{}", if i < 3 { " px" } else { "%" }),
                        866.,
                        mid - 12.,
                        14.,
                        MUTED,
                        1.,
                    );
                    let hover = region(Rect::from_xywh(172., mid - 1., 686., 30.), action);
                    d.line((172., mid + 14.), (858., mid + 14.), 5., 0x30ffffff);
                    d.line((172., mid + 14.), (x, mid + 14.), 5., 0x5f000000 | tint);
                    d.canvas.draw_circle(
                        (x, mid + 14.),
                        if hover { 11. } else { 9.5 },
                        &ink(accent),
                    );
                }
                _ => unreachable!(),
            }
        }
    }
}
