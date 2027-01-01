use super::{ACCENTS, Action, Page, Region, Ui, motion::Controls};
use crate::common::value::Value;
use crate::modules::Module;
use crate::utility::drawing_utility::{Drawing, blend, ink};
use crate::utility::input_utility::key_name;
use skia_safe::{Matrix, Point, Rect};
use std::time::Instant;

const WHITE: u32 = 0xfff5f5f8;
const MUTED: u32 = 0xffb9b9c0;

impl Ui {
    fn animate(&mut self) {
        let now = Instant::now();
        let step = 1. - (-18. * (now - self.lastFrame).as_secs_f32().min(0.03)).exp();
        self.lastFrame = now;
        self.controls.step = step;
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
        ease(&mut self.pageProgress, 1.);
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
        let mut controls = std::mem::take(&mut self.controls);
        controls.mouse = self.transform.invert().unwrap().map_point(self.pointer);
        controls.held = self.held.map(|region| region.action);
        controls.regions.clear();
        controls.moving = false;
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
            let y = 61. + i as f32 * 65. + if i >= 5 { 14. } else { 0. };
            let selected = self.tab == page;
            let state = controls.button(
                Rect::from_xywh(28., y - 22., 88., 72.),
                Action::Tab(page),
                selected,
            );
            if selected {
                let center = self.tabCenter.get_or_insert(y);
                *center += (y - *center) * controls.step;
                if (y - *center).abs() < 0.1 {
                    *center = y;
                } else {
                    self.dirty = true;
                }
                d.round(
                    Rect::from_xywh(40., *center - 17., 64., 34.),
                    17.,
                    0x38000000 | tint,
                );
            }
            d.round(
                Rect::from_xywh(40., y - 17., 64., 34.),
                17.,
                blend(
                    0x00ffffff,
                    0x32ffffff,
                    state.hover * 0.35 + state.press * 0.65,
                ),
            );
            let color = blend(blend(MUTED, WHITE, state.hover), accent, state.position.x);
            d.symbol(&self.icons.pages[i], 72., y, 20., color);
            d.text(page.name(), 72., y + 31., 14., color, 0.5);
        }
        d.line((44., 365.), (100., 365.), 1., 0x26ffffff);
        controls.regions.push(Region {
            bounds: Rect::from_xywh(148., 29., 730., 68.),
            action: Action::Drag,
        });
        if let Some(module) = self.detail {
            let back = Rect::from_xywh(155., 43., 40., 40.);
            let state = controls.button(back, Action::Back, false);
            d.round(back, 16., blend(0xb0000000, 0x33ffffff, state.hover));
            d.icon("\u{e72b}", 175., 63., 18., WHITE);
            d.text(self.modules[module].name, 210., 63., 19., WHITE, 0.);
            if let Some(editor) = &self.list {
                d.text(
                    if editor.draft.is_some() {
                        " / Edit item"
                    } else {
                        " / List"
                    },
                    356.,
                    63.,
                    16.,
                    MUTED,
                    0.,
                );
            }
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
            if !matches!(self.tab, Page::Ai | Page::Theme | Page::Profiles) {
                let search = Rect::from_xywh(515., 44., 246., 38.);
                let state = controls.button(search, Action::Search, self.searching);
                d.round(
                    search,
                    12.,
                    blend(0x96000000, 0xe0000000, state.hover.max(state.position.x)),
                );
                d.round(search, 12., blend(0x00ffffff, 0x20ffffff, state.press));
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
                        let clear = controls.button(
                            Rect::from_xywh(726., 44., 35., 38.),
                            Action::Clear,
                            false,
                        );
                        d.icon("\u{e711}", 741., 63., 12. + 2. * clear.hover, WHITE);
                    }
                }
            }
        }
        for (x, icon, action) in [
            (810., "\u{e921}", Action::Hide),
            (852., "\u{e8bb}", Action::Close),
        ] {
            let rect = Rect::from_xywh(x - 18., 45., 36., 36.);
            let state = controls.button(rect, action, false);
            let color = if action == Action::Close {
                0xb0d64848
            } else {
                0x22ffffff
            };
            d.round(rect, 12., blend(color & 0xffffff, color, state.hover));
            d.icon(icon, x, 63., 14., MUTED);
        }
        d.line((157., 100.), (873., 100.), 1., 0x13ffffff);

        if self.pageProgress < 1. {
            d.canvas
                .save_layer_alpha_f(Rect::from_xywh(134., 101., 762., 479.), self.pageProgress);
        }
        self.content(d, &mut controls);
        if self.pageProgress < 1. {
            d.canvas.restore();
        }
        self.dirty |= controls.moving;
        self.controls = controls;
    }

    fn content(&self, d: &Drawing, controls: &mut Controls) {
        let accent = ACCENTS[self.accent];
        let tint = accent & 0x00ffffff;
        let mut rows = Vec::with_capacity(Module::ALL.len());
        let mut top = 106.;
        let mut height: f32 = 74.;
        let settings = self.settings();
        let mut colors = 0;
        if let Some(editor) = &self.list {
            editor.draw(d, controls, accent, self.bindError);
            if editor.draft.is_none() {
                return;
            }
        } else if let Some(module) = self.detail {
            rows.push((self.modules[module].name, Action::Toggle(module), None));
            if module == Module::AutoReply {
                rows.push(("Bilibili account", Action::AutoReplyAccount, None));
            }
        } else if self.tab == Page::Profiles {
            rows.push(("AI API", Action::Tab(Page::Ai), None));
        }
        if let Some(settings) = settings {
            for setting in settings.visible() {
                let action = match &setting.value {
                    Value::List(_) => Action::List(setting.key),
                    Value::String(_) => Action::Text(setting.key),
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
                let state = controls.button(
                    Rect::from_xywh(x - 19., 112., 38., 38.),
                    Action::Accent(i),
                    self.accent == i,
                );
                d.canvas.draw_circle(
                    (x, 131.),
                    13. + 2. * state.hover - 2. * state.press,
                    &ink(color),
                );
                if state.position.x > 0. {
                    d.icon(
                        "\u{e73e}",
                        x,
                        131.,
                        13.,
                        blend(0x00121218, 0xff121218, state.position.x),
                    );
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
        let account_extra =
            if self.detail == Some(Module::AutoReply) && self.modules.autoReply.qr().is_some() {
                176.
            } else {
                0.
            };
        let available = if self.list.is_some() { 350. } else { 462. };
        height =
            height.min((available - colors as f32 * extra - account_extra) / rows.len() as f32);
        let mut cursor = top;
        for (index, (label, action, setting)) in rows.iter().copied().enumerate() {
            let y = cursor;
            let height = match action {
                Action::Color(_) => height + extra,
                Action::AutoReplyAccount => height + account_extra,
                _ => height,
            };
            cursor += height;
            let mid = y + height * 0.5;
            let bounds = Rect::from_xywh(147., y + 3., 736., height - 6.);
            if index > 0 {
                d.line((164., y), (866., y), 1., 0x0fffffff);
            }
            let focus = if !matches!(
                action,
                Action::Slider(_) | Action::Color(_) | Action::Select(..)
            ) {
                let state = controls.button(bounds, action, self.binding && action == Action::Bind);
                d.round(
                    bounds,
                    14.,
                    blend(
                        0x00ffffff,
                        0x32ffffff,
                        state.hover * 0.3 + state.press * 0.7,
                    ),
                );
                state.position.x
            } else {
                0.
            };
            match action {
                Action::Tab(page) => {
                    d.text(label, 166., mid, 16., WHITE, 0.);
                    d.text(page.name(), 818., mid, 15., accent, 1.);
                    d.icon("\u{e76c}", 846., mid, 14., accent);
                }
                Action::AutoReplyAccount => {
                    let auto = &self.modules.autoReply;
                    let qr = auto.qr();
                    let status_color = if auto.error() { 0xffffa9a9 } else { accent };
                    d.canvas.save();
                    d.canvas
                        .clip_rect(Rect::from_xywh(166., y, 520., height), None, true);
                    d.text(
                        "Bilibili account",
                        166.,
                        mid - if qr.is_some() { 22. } else { 10. },
                        16.,
                        WHITE,
                        0.,
                    );
                    d.text(
                        auto.status(),
                        166.,
                        mid + if qr.is_some() { 2. } else { 11. },
                        14.,
                        status_color,
                        0.,
                    );
                    d.canvas.restore();
                    if let Some((dark, width)) = qr {
                        let box_x = 708.;
                        let box_y = mid - 78.;
                        d.round(Rect::from_xywh(box_x, box_y, 152., 152.), 10., 0xfff5f5f8);
                        let cell = 136. / width as f32;
                        for (index, cell_on) in dark.iter().copied().enumerate() {
                            if cell_on {
                                let x = box_x + 8. + (index % width) as f32 * cell;
                                let y = box_y + 8. + (index / width) as f32 * cell;
                                d.canvas.draw_rect(
                                    Rect::from_xywh(x, y, cell + 0.15, cell + 0.15),
                                    &ink(0xff111116),
                                );
                            }
                        }
                    }
                    let button = if qr.is_some() {
                        Rect::from_xywh(166., mid + 30., 118., 34.)
                    } else {
                        Rect::from_xywh(752., mid - 17., 100., 34.)
                    };
                    let state = controls.button(button, Action::AutoReplyAccount, false);
                    d.round(button, 11., blend(accent, 0x66ffffff, state.hover * 0.4));
                    let button_label = if auto.logged_in() {
                        "Log out"
                    } else if auto.login_active() {
                        "Cancel"
                    } else {
                        "Log in"
                    };
                    d.text(
                        button_label,
                        button.center_x(),
                        button.center_y(),
                        14.,
                        0xff121218,
                        0.5,
                    );
                }
                Action::List(key) => {
                    if key == "WebProtectProfiles" {
                        let (status, limited) = self.modules.webProtect.status();
                        d.text(
                            &status,
                            166.,
                            mid + 72.,
                            15.,
                            if limited { 0xffffa9a9 } else { accent },
                            0.,
                        );
                        d.text(
                            "Edge, Chrome, Brave and Chromium profiles are detected automatically.",
                            166.,
                            mid + 106.,
                            14.,
                            MUTED,
                            0.,
                        );
                        d.text("Turn protection off before you change browser settings or edit the list.", 166., mid + 133., 14., MUTED, 0.);
                    }
                    let Some(Value::List(value)) = setting else {
                        continue;
                    };
                    d.text(label, 166., mid, 16., WHITE, 0.);
                    d.text(
                        &format!("{} items", value.rows().len()),
                        821.,
                        mid,
                        15.,
                        MUTED,
                        1.,
                    );
                    d.icon("\u{e76c}", 846., mid, 14., accent);
                }
                Action::Text(key) => {
                    let Some(Value::String(value)) = setting else {
                        continue;
                    };
                    d.text(label, 166., mid, 16., WHITE, 0.);
                    let active = self.editing == Some(key);
                    let text = value.get();
                    let editor_height = (height - 6.).clamp(26., 40.);
                    let bounds =
                        Rect::from_xywh(330., mid - editor_height * 0.5, 536., editor_height);
                    d.round(bounds, 10., if active { 0xc0000000 } else { 0x86000000 });
                    d.canvas.save();
                    d.canvas.clip_rect(
                        Rect::from_xywh(
                            342.,
                            mid - editor_height * 0.5 + 2.,
                            512.,
                            editor_height - 4.,
                        ),
                        None,
                        true,
                    );
                    if text.is_empty() && !active {
                        d.text("Click to enter text", 343., mid, 15., MUTED, 0.);
                    } else {
                        let prefix = if active { &text[..self.caret] } else { "" };
                        let width = d.text(prefix, 0., 0., 15., 0, 0.);
                        let x = 343_f32.min(850. - width);
                        if active && self.selectAll {
                            d.round(Rect::from_xywh(x, mid - 12., width, 24.), 3., 0x555591ff);
                        }
                        d.text(&text, x, mid, 15., WHITE, 0.);
                        if active {
                            d.line(
                                (x + width + 1., mid - 9.),
                                (x + width + 1., mid + 9.),
                                1.,
                                accent,
                            );
                        }
                    }
                    d.canvas.restore();
                }
                Action::Toggle(_) | Action::Switch(_) => {
                    let t = match action {
                        Action::Toggle(module) => {
                            let i = module as usize;
                            let info = &self.modules[module];
                            if let Some(error) = match module {
                                Module::WebProtect => self.modules.webProtect.error,
                                Module::ProgramPlus => self.modules.programPlus.error,
                                Module::Protection => self.modules.protection.error.as_deref(),
                                _ => None,
                            } {
                                d.text(error, 307., mid, 14., 0xffffa9a9, 0.);
                            } else if module == Module::ProgramPlus
                                && info.is_enabled()
                                && !self.modules.programPlus.powerToysSearch.get()
                            {
                                d.text("PowerToysSearch is off", 307., mid, 14., MUTED, 0.);
                            }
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
                                let state = controls.button(more, Action::Options(module), false);
                                d.round(more, 12., blend(0x00ffffff, 0x22ffffff, state.hover));
                                d.icon("\u{e76c}", 760., mid, 14., MUTED);
                            } else {
                                d.text(label, 166., mid, 16., WHITE, 0.);
                            }
                            self.transitions[i]
                        }
                        Action::Switch(key) => {
                            let Some(Value::Boolean(value)) = setting else {
                                continue;
                            };
                            let on = value.get();
                            d.text(label, 166., mid, 16., WHITE, 0.);
                            if key == "ForceAdmin"
                                && let Some(error) = &self.forceAdminError
                            {
                                d.text(error, 307., mid, 14., 0xffffa9a9, 0.);
                            }
                            self.switches.get(key).map_or(on as u8 as f32, |(_, t)| *t)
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
                        &ink(blend(0xff99999e, accent, t)),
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
                        let state = controls.button(
                            bounds,
                            Action::Select(key, option),
                            option == selected,
                        );
                        let bg = blend(
                            blend(0x86000000, 0x22ffffff, state.hover),
                            accent,
                            state.position.x,
                        );
                        let fg = blend(
                            blend(MUTED, WHITE, state.hover),
                            0xff121218,
                            state.position.x,
                        );
                        d.round(bounds, 11., bg);
                        d.round(bounds, 11., blend(0, 0x40000000, state.press));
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
                        blend(0x99000000, 0x38000000 | tint, focus),
                    );
                    d.text(
                        &name,
                        right - w / 2.,
                        mid,
                        15.,
                        blend(WHITE, accent, focus),
                        0.5,
                    );
                    if bind.is_some() {
                        let clear = Rect::from_xywh(830., mid - 18., 36., 36.);
                        let state = controls.button(clear, Action::ClearBind, false);
                        d.round(clear, 11., blend(0x00ff7777, 0x44ff7777, state.hover));
                        d.icon("\u{e711}", 848., mid, 13., MUTED);
                    }
                }
                Action::Color(key) => {
                    let Some(Value::Color(value)) = setting else {
                        continue;
                    };
                    super::color_picker::draw(d, label, key, value, mid, controls);
                }
                Action::Slider(_) => {
                    let Some(Value::Number(number)) = setting else {
                        continue;
                    };
                    let bounds = Rect::from_xywh(172., mid - 1., 686., 30.);
                    let ratio = if controls.held == Some(action) {
                        self.dragRatio
                    } else {
                        (number.get() - number.minimum) / (number.maximum - number.minimum)
                    };
                    let state = controls.track(bounds, action, Point::new(ratio, 0.));
                    let x = bounds.left + bounds.width() * state.position.x;
                    d.text(label, 166., mid - 12., 15., WHITE, 0.);
                    d.text(&number.to_string(), 866., mid - 12., 14., MUTED, 1.);
                    d.line((172., mid + 14.), (858., mid + 14.), 5., 0x30ffffff);
                    d.line((172., mid + 14.), (x, mid + 14.), 5., 0x5f000000 | tint);
                    d.canvas.draw_circle(
                        (x, mid + 14.),
                        9.5 + 1.5 * state.hover + state.press,
                        &ink(accent),
                    );
                }
                _ => unreachable!(),
            }
        }
    }
}
