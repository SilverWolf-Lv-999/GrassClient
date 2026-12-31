use super::{ACCENTS, Action, Page, Region, Ui};
use crate::common::value::Value;
use crate::modules::Module;
use crate::utility::drawing_utility::{Drawing, ink};
use crate::utility::input_utility::key_name;
use skia_safe::{Contains, Matrix, Point, Rect};
use std::time::Instant;

const WHITE: u32 = 0xfff5f5f8;
const MUTED: u32 = 0xffb9b9c0;

impl Ui {
    fn animate(&mut self) {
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
            .zip(Module::ALL.map(|id| self.modules[id].is_enabled()))
        {
            ease(value, on as u8 as f32);
        }
        self.switches.retain(|_, (value, progress)| {
            let target = value.get() as u8 as f32;
            ease(progress, target);
            *progress != target
        });
        if self.held.is_none() {
            let strength = if self.preferences.tiltEnabled.get() && self.pointer.x >= 0. {
                self.preferences.tiltStrength.get() / 100.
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
        self.animate();
        d.canvas.concat(&self.transform);
        let mouse = self.transform.invert().unwrap().map_point(self.pointer);
        let mut regions = std::mem::take(&mut self.regions);
        regions.clear();
        let mut region = |bounds: Rect, action| {
            regions.push(Region { bounds, action });
            bounds.contains(mouse)
        };
        let bg = ((self.preferences.opacity.get() * 2.55).round() as u32) << 24 | 0x0e0e11;
        let glow = self
            .switches
            .get("EdgeGlow")
            .map_or(self.preferences.glowEnabled.get() as u8 as f32, |(_, t)| *t)
            * self.preferences.glowStrength.get();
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

        self.content(d, &mut region);
        self.regions = regions;
    }

    fn content(&mut self, d: &Drawing, region: &mut impl FnMut(Rect, Action) -> bool) {
        let accent = ACCENTS[self.accent];
        let tint = accent & 0x00ffffff;
        let mut rows = Vec::with_capacity(Module::ALL.len());
        let mut top = 106.;
        let mut height: f32 = 74.;
        let settings = self.settings();
        let mut colors = 0;
        if let Some(module) = self.detail {
            rows.push((self.modules[module].name, Action::Toggle(module), None));
        }
        if let Some(settings) = settings {
            for setting in settings.visible() {
                let action = match &setting.value {
                    Value::Bind(_) => Action::Bind,
                    Value::Mode(mode) => Action::Select(setting.key, mode.get()),
                    Value::Boolean(_) => Action::Switch(setting.key),
                    Value::Number(_) => Action::Slider(setting.key),
                    Value::Color(_) => {
                        colors += 1;
                        Action::Color(setting.key)
                    }
                };
                rows.push((setting.name, action, Some(&setting.value)));
            }
        }
        if self.detail.is_none() && self.tab == Page::Profiles {
            if let Some(error) = self.bindError {
                d.text(error, 166., 205., 14., 0xffffa9a9, 0.);
            }
        } else if self.detail.is_none() && self.tab == Page::Theme {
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
            d.line((157., 162.), (873., 162.), 1., 0x0dffffff);
            top = 163.;
            height = 79.;
        } else if settings.is_none() {
            let query = self.query.trim();
            for &module in &self.filtered {
                rows.push((self.modules[module].name, Action::Toggle(module), None));
            }
            if rows.is_empty() {
                if query.is_empty()
                    && let Page::Category(category) = self.tab
                {
                    d.symbol(
                        &self.icons.pages[category as usize],
                        515.,
                        299.,
                        44.,
                        0x80ffffff,
                    );
                    d.text(
                        &format!("No {} modules yet", category.name()),
                        515.,
                        355.,
                        16.,
                        MUTED,
                        0.5,
                    );
                } else {
                    d.icon("\u{e721}", 515., 297., 28., MUTED);
                    d.text("No matching modules", 515., 340., 16., MUTED, 0.5);
                }
                return;
            }
        }
        let extra = 90.;
        height = height.min((462. - colors as f32 * extra) / rows.len() as f32);
        let mut cursor = top;
        for (index, (label, action, setting)) in rows.iter().copied().enumerate() {
            let y = cursor;
            let height = if matches!(action, Action::Color(_)) {
                height + extra
            } else {
                height
            };
            cursor += height;
            let mid = y + height * 0.5;
            let bounds = Rect::from_xywh(147., y + 3., 736., height - 6.);
            if index > 0 {
                d.line((164., y), (866., y), 1., 0x0fffffff);
            }
            if !matches!(
                action,
                Action::Slider(_) | Action::Color(_) | Action::Select(..)
            ) && region(bounds, action)
            {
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
                                if let Some(key) = info.bind.get() {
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
                            (self.transitions[i], info.is_enabled())
                        }
                        Action::Switch(key) => {
                            let Some(Value::Boolean(value)) = setting else {
                                continue;
                            };
                            let on = value.get();
                            d.text(label, 166., mid, 16., WHITE, 0.);
                            (
                                self.switches.get(key).map_or(on as u8 as f32, |(_, t)| *t),
                                on,
                            )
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
                Action::Select(key, selected) => {
                    let Some(Value::Mode(mode)) = setting else {
                        continue;
                    };
                    d.text(label, 166., mid, 16., WHITE, 0.);
                    let mut right = 866.;
                    for &option in mode.options.iter().rev() {
                        let width = (d.text(option, 0., 0., 15., 0, 0.) + 32.).max(76.);
                        let bounds = Rect::from_xywh(right - width, mid - 17., width, 34.);
                        let hover = region(bounds, Action::Select(key, option));
                        let (bg, fg) = if option == selected {
                            (accent, 0xff121218)
                        } else if hover {
                            (0x22ffffff, WHITE)
                        } else {
                            (0x86000000, MUTED)
                        };
                        d.round(bounds, 11., bg);
                        d.text(option, right - width / 2., mid, 15., fg, 0.5);
                        right -= width + 6.;
                    }
                }
                Action::Bind => {
                    let Some(Value::Bind(bind)) = setting else {
                        continue;
                    };
                    let bind = bind.get();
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
                Action::Color(key) => {
                    let Some(Value::Color(value)) = setting else {
                        continue;
                    };
                    super::color_picker::draw(d, label, key, value, mid, region);
                }
                Action::Slider(_) => {
                    let Some(Value::Number(number)) = setting else {
                        continue;
                    };
                    let value = number.get();
                    let x =
                        172. + 686. * (value - number.minimum) / (number.maximum - number.minimum);
                    d.text(label, 166., mid - 12., 15., WHITE, 0.);
                    d.text(&number.to_string(), 866., mid - 12., 14., MUTED, 1.);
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
