use super::*;
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Style {
    Regular,
    Primary,
    Quiet,
    Icon,
    Link,
    Danger,
}
impl Studio<'_> {
    pub(super) fn layer(&mut self, active: bool) {
        self.scene = Scene::default();
        self.active = active;
        self.clip = self.all;
        self.zone = None;
    }
    pub(super) fn dim(&self) {
        self.d.alpha(
            self.all,
            0.,
            0,
            if self.p.mode == Mode::Dark { 0.55 } else { 0.2 },
        );
    }
    pub(super) fn card(&self, r: Rect, radius: f32) {
        for i in 1..=9 {
            let v = i as f32;
            self.d.alpha(
                r.at(-v, v * 0.1, r.w + v * 2., r.h + v * 1.7),
                radius + v,
                0,
                0.018,
            );
        }
        self.d.fill(r, radius, self.p.canvas);
        self.d.border(r, radius, self.p.line, 1.);
    }
    pub(super) fn divider(&self, x: f32, y: f32, w: f32) {
        self.d.fill(rect(x, y, w, 1.), 0., self.p.line)
    }
    pub(super) fn register(&mut self, r: Rect, name: &str, action: Action, context: Option<Popup>) {
        let hit = r.intersection(self.clip);
        if !self.active || action == Action::None || !hit.visible() {
            return;
        }
        if self.pointer.keyboard == action {
            self.d.border(r.inset(-2., -2.), 9., self.p.accent, 2.);
        }
        self.scene.hits.push(Hit {
            rect: hit,
            label: name.to_owned(),
            action,
            context,
            zone: self.zone,
        })
    }
    pub(super) fn hit(&mut self, r: Rect, name: &str, action: Action) {
        self.register(r, name, action, None)
    }
    pub(super) fn hot(&self, r: Rect) -> bool {
        self.active && r.intersection(self.clip).contains(self.pointer.pos)
    }
    pub(super) fn hover(&self, r: Rect, active: bool, radius: f32) {
        if active {
            self.d.fill(r, radius, self.p.selected)
        } else if self.hot(r) {
            self.d.alpha(r, radius, self.p.text, 0.055)
        }
    }
    pub(super) fn selected_text(&self, selected: bool) -> Color {
        if selected && self.p.mode == Mode::HighContrast {
            self.p.on_primary
        } else {
            self.p.text
        }
    }
    pub(super) fn button(&mut self, r: Rect, label: &str, action: Action) {
        self.control(r, label, None, Style::Regular, action)
    }
    pub(super) fn primary(&mut self, r: Rect, label: &str, action: Action) {
        if action != Action::None && self.active {
            self.scene.default = action.clone()
        }
        self.control(r, label, None, Style::Primary, action)
    }
    pub(super) fn link(&mut self, r: Rect, label: &str, action: Action) {
        self.control(r, label, None, Style::Link, action)
    }
    pub(super) fn icon_button(&mut self, r: Rect, icon: Icon, label: &str, action: Action) {
        self.control(r, label, Some(icon), Style::Icon, action)
    }
    pub(super) fn control(
        &mut self,
        r: Rect,
        label: &str,
        icon: Option<Icon>,
        style: Style,
        action: Action,
    ) {
        let p = self.p;
        let enabled = action != Action::None;
        let hot = enabled && self.hot(r);
        let pressed = hot && self.pointer.pressed == action;
        let bg = match style {
            Style::Regular | Style::Quiet => Some(p.control),
            Style::Primary => Some(if enabled { p.primary } else { p.control }),
            _ => None,
        };
        if let Some(bg) = bg {
            let radius = if r.h >= 29. { r.h / 2. } else { 7. };
            self.d.fill(
                r,
                radius,
                if pressed {
                    mix(bg, p.text, 0.15)
                } else if hot {
                    mix(bg, p.text, 0.06)
                } else {
                    bg
                },
            );
            if p.mode == Mode::HighContrast || style == Style::Quiet {
                self.d.border(r, radius, p.line, 1.)
            }
        } else if hot {
            self.d
                .alpha(r, 7., p.text, if pressed { 0.12 } else { 0.055 })
        }
        let c = if !enabled {
            p.muted
        } else {
            match style {
                Style::Primary => p.on_primary,
                Style::Link => p.accent,
                Style::Danger => p.remove,
                Style::Icon => p.secondary,
                _ => p.text,
            }
        };
        let size = if r.h < 23. { 12 } else { 13 };
        let f = if style == Style::Primary {
            font(size).strong()
        } else {
            font(size)
        };
        if let Some(icon) = icon {
            let icon_size = if icon == Icon::Record {
                18.
            } else if r.h < 23. {
                14.
            } else {
                16.
            };
            if style == Style::Icon || label.is_empty() {
                self.d.icon(r, icon, icon_size, c);
            } else {
                let gap = 6.;
                let width = self
                    .d
                    .measure(label, f, 1000.)
                    .0
                    .min(r.w - 12. - icon_size - gap);
                let row = r.center(width + icon_size + gap, r.h);
                self.d
                    .icon(row.at(0., 0., icon_size, r.h), icon, icon_size, c);
                self.d
                    .text(row.at(icon_size + gap, 0., width + 1., r.h), label, f, c);
            }
        } else {
            self.d.text(r.inset(4., 0.), label, f.center(), c)
        }
        self.hit(r, label, action)
    }
    pub(super) fn picker(&mut self, r: Rect, label: &str, pick: Pick, enabled: bool) {
        self.popup(r, label, None, Popup::Pick(pick), enabled)
    }
    pub(super) fn popup(
        &mut self,
        r: Rect,
        label: &str,
        icon: Option<Icon>,
        popup: Popup,
        enabled: bool,
    ) {
        let c = if enabled { self.p.text } else { self.p.muted };
        self.d.fill(
            r,
            7.,
            if enabled && self.hot(r) {
                self.p.selected
            } else {
                self.p.control
            },
        );
        if self.p.mode == Mode::HighContrast {
            self.d.border(r, 7., self.p.line, 1.)
        }
        let left = if let Some(icon) = icon {
            self.d.icon(r.at(8., 0., 18., r.h), icon, 16., c);
            30.
        } else {
            10.
        };
        self.d
            .text(r.at(left, 0., r.w - left - 24., r.h), label, font(13), c);
        self.d.icon(
            r.at(r.w - 22., 0., 18., r.h),
            if matches!(popup, Popup::Pick(_)) {
                Icon::UpDown
            } else {
                Icon::Down
            },
            14.,
            c,
        );
        self.hit(
            r,
            if label.is_empty() {
                crate::lang::t("更多操作", "More actions")
            } else {
                label
            },
            Action::Menu(popup).when(enabled),
        )
    }
    pub(super) fn check(&mut self, r: Rect, label: &str, on: bool, action: Action) {
        let b = rect(r.x, r.cy() - 7., 14., 14.);
        if on {
            self.d.fill(b, 4., self.p.primary);
            self.d.icon(b, Icon::Check, 12., self.p.on_primary)
        } else {
            self.d.fill(b, 4., self.p.canvas);
            self.d.border(
                b,
                4.,
                if self.hot(r) {
                    self.p.accent
                } else {
                    self.p.muted
                },
                1.,
            )
        }
        self.d.text(
            r.at(21., 0., r.w - 21., r.h),
            label,
            font(13),
            if action == Action::None {
                self.p.muted
            } else {
                self.p.text
            },
        );
        self.hit(r, label, action)
    }
    pub(super) fn segments(
        &mut self,
        r: Rect,
        labels: &[&str],
        selection: usize,
        action: impl Fn(usize) -> Action,
    ) {
        self.d.fill(r, 8., self.p.control);
        let w = (r.w - 4.) / labels.len() as f32;
        for (i, label) in labels.iter().enumerate() {
            let cell = r.at(2. + w * i as f32, 2., w, r.h - 4.);
            if i == selection {
                self.d.fill(
                    cell,
                    6.,
                    if self.p.mode == Mode::Light {
                        self.p.canvas
                    } else {
                        self.p.selected
                    },
                );
                self.d.border(cell, 6., self.p.line, 0.8);
            } else if self.hot(cell) {
                self.d.alpha(cell, 6., self.p.text, 0.05)
            }
            self.d.text(
                cell,
                label,
                font(12).center(),
                self.selected_text(i == selection),
            );
            self.hit(cell, label, action(i));
        }
    }
    pub(super) fn field(&mut self, r: Rect, id: Field, hint: &str) {
        let focused = self.a.focus == Some(id) && self.active;
        let search = matches!(
            id,
            Field::Search | Field::Query | Field::Find | Field::Associate | Field::AiQuery
        );
        let multi = id.multi() && r.h > 40.;
        let radius = if search && id == Field::Query {
            r.h / 2.
        } else {
            7.
        };
        let bg = if search { self.p.group } else { self.p.canvas };
        self.d.fill(r, radius, bg);
        if !search || self.p.mode == Mode::HighContrast {
            self.d.border(r, radius, self.p.line, 1.)
        }
        if focused {
            self.d
                .border(r.inset(-1.5, -1.5), radius + 1.5, self.p.accent, 1.8)
        }
        let value = self.a.field(id);
        let padding = if search { 29. } else { 9. };
        let clear = search && !value.is_empty();
        let mut text = r.at(
            padding,
            0.,
            r.w - padding - if clear { 28. } else { 8. },
            r.h,
        );
        if multi {
            text = text.inset(0., 7.);
        }
        if search {
            self.d
                .icon(r.at(7., 0., 18., r.h), Icon::Search, 14., self.p.secondary)
        }
        if !focused {
            let f = if multi { font(13).wrap() } else { font(13) };
            self.d.text(
                text,
                if value.is_empty() { hint } else { value },
                f,
                if value.is_empty() {
                    self.p.muted
                } else {
                    self.p.text
                },
            )
        } else {
            self.scene.edit = Some(EditBox {
                rect: text,
                id,
                background: bg,
                multiline: multi,
            })
        }
        self.hit(r, hint, Action::Focus(id));
        if clear {
            self.icon_button(
                r.at(r.w - 26., 2., 22., r.h - 4.),
                Icon::Close,
                crate::lang::t("清空搜索", "Clear search"),
                Action::Clear(id),
            )
        }
    }
    pub(super) fn scroll(
        &mut self,
        area: Rect,
        zone: Zone,
        height: f32,
        body: impl FnOnce(&mut Self, f32),
    ) {
        let (clip, previous) = (self.clip, self.zone);
        self.clip = clip.intersection(area);
        self.zone = Some(zone);
        let max = (height - area.h).max(0.);
        let offset = self.a.offset(zone).min(max);
        let thumb_h = (area.h * area.h / height.max(1.)).max(26.).min(area.h);
        let thumb = rect(
            area.end() - 7.,
            area.y + (area.h - thumb_h) * offset / max.max(1.),
            4.,
            thumb_h,
        );
        if self.active {
            self.scene.scrolls.push(Scroll {
                area,
                zone,
                max,
                thumb,
            });
        }
        self.d.clip(self.clip);
        body(self, area.y - offset);
        if max > 0. && (self.hot(area) || !self.a.gate.ready() || self.a.gate.reading.is_some()) {
            self.d.alpha(thumb, 2., self.p.secondary, 0.6);
        }
        self.d.unclip();
        self.clip = clip;
        self.zone = previous;
    }
    pub(super) fn empty(&self, area: Rect, icon: Icon, title: &str, hint: &str) {
        let cy = area.cy() + if hint.is_empty() { 18. } else { 6. };
        self.d.icon(
            rect(area.x, cy - 57., area.w, 46.),
            icon,
            40.,
            self.p.secondary,
        );
        self.d.text(
            rect(area.x, cy, area.w, 26.),
            title,
            font(16).strong().center(),
            self.p.secondary,
        );
        self.d.text(
            rect(area.x, cy + 30., area.w, 48.),
            hint,
            font(12).center().wrap(),
            self.p.secondary,
        )
    }
}
