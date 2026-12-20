use super::*;
use activity_editor::Command as C;
use essay_history::{
    ai::{label, Total, Visit},
    catalog::CATALOG,
    report::{duration, interval},
};

enum Row<'a> {
    Group(&'a Total),
    Detail(&'a Visit),
    Excluded,
}
impl Studio<'_> {
    pub(super) fn ai_activity(&mut self, r: Rect) {
        let c = r.inset(22., 0.);
        let a = self.a;
        self.d
            .text(c.row(16., 31.), "活动统计", font(19).bold(), self.p.text);
        self.button(
            c.at(c.w - 215., 17., 130., 29.),
            "手动添加说明…",
            Action::Ai(C::Manual),
        );
        self.primary(c.at(c.w - 74., 17., 74., 29.), "完成", Action::Dismiss);
        self.segments(
            c.row(61., 30.),
            &["AI 使用", "学生说明", "识别设置", "其他活动"],
            a.ai.page,
            |i| Action::Ai(C::Page(i)),
        );
        let view = c.row(107., c.h - 157.);
        match a.ai.page {
            0 => self.foreground_list(view),
            1 => self.student_notes(view),
            2 => self.tool_settings(view),
            _ => self.other_activity(view),
        }
        self.d.text(
            c.row(c.h - 37., 21.),
            if a.ai.page == 3 {
                "旧版仅保存汇总数据，无法推算每次停留。"
            } else {
                "前台停留不能证明使用了 AI。你可以说明用途、标为只是浏览，或更正误判。"
            },
            font(12),
            self.p.secondary,
        );
    }
    fn foreground_list(&mut self, area: Rect) {
        let a = self.a;
        let consent = &a.ai.consent;
        let active = &a.history.state.activity;
        let head = area.row(0., 110.);
        self.d.fill(head, 13., self.p.group);
        let c = head.inset(15., 0.);
        self.d.text(
            c.row(9., 23.),
            "仅在记录此项目时识别",
            font(14).bold(),
            self.p.text,
        );
        self.link(
            c.at(c.w - 100., 8., 100., 26.),
            "识别设置…",
            Action::Ai(C::Page(2)),
        );
        self.d.text(c.row(35.,33.),"只记录工具、来源和前台时段。网站需要扩展授权。识别不读取输入或对话，屏幕截图另有隐私设置。",font(12).wrap(),self.p.secondary);
        self.check(
            c.at(0., 72., 120., 27.),
            "桌面应用",
            consent.apps,
            Action::Ai(C::Apps),
        );
        self.check(
            c.at(141., 72., 177., 27.),
            "已授权的网站",
            consent.web,
            Action::Ai(C::Web),
        );
        if !a.running
            && !a.history.state.root.is_empty()
            && a.project().is_some_and(|p| !p.archived)
        {
            self.button(
                c.at(c.w - 164., 71., 164., 28.),
                "记录文件与 AI 活动",
                Action::Ai(C::Start).when(consent.enabled()),
            );
        }
        let view = area.row(120., area.h - 120.);
        if active.visits.is_empty() {
            self.empty(
                view,
                Icon::Clock,
                "尚无前台活动",
                "可手动添加说明。「仅记录文件」不会启用识别。",
            );
            return;
        }
        let mut rows = Vec::new();
        for group in &active.totals {
            rows.push(Row::Group(group));
            if a.ai.expanded.contains(&group.tool) {
                rows.extend(
                    active
                        .visits
                        .iter()
                        .filter(|v| v.status != "mistake" && v.observation.tool == group.tool)
                        .map(Row::Detail),
                );
            }
        }
        if active.visits.iter().any(|v| v.status == "mistake") {
            rows.push(Row::Excluded);
            rows.extend(
                active
                    .visits
                    .iter()
                    .filter(|v| v.status == "mistake")
                    .map(Row::Detail),
            );
        }
        if a.ai.focus > 0 {
            if let Some(i) = rows
                .iter()
                .position(|r| matches!(r,Row::Detail(v) if v.id==a.ai.focus))
            {
                self.scene.initial = Some((Zone::Modal, (60. * i as f32 - view.h * 0.35).max(0.)));
            }
        }
        self.scroll(view, Zone::Modal, rows.len() as f32 * 60., |u, start| {
            for (i, row) in rows.iter().enumerate() {
                let cell = rect(view.x, start + i as f32 * 60., view.w - 12., 58.);
                if !cell.intersection(view).visible() {
                    continue;
                }
                match row {
                    Row::Group(g) => {
                        let expanded = a.ai.expanded.contains(&g.tool);
                        u.hover(cell, false, 9.);
                        u.d.icon(
                            cell.at(6., 0., 23., 58.),
                            if expanded { Icon::Down } else { Icon::Right },
                            13.,
                            u.p.secondary,
                        );
                        let channels = [(g.desktop, "桌面"), (g.web, "网页")]
                            .into_iter()
                            .filter(|(ms, _)| *ms > 0)
                            .map(|(ms, name)| format!("{name} {}", duration(ms)))
                            .collect::<Vec<_>>()
                            .join("   ·   ");
                        u.d.text(
                            cell.at(34., 6., cell.w - 280., 22.),
                            &g.tool,
                            font(14).strong(),
                            u.p.text,
                        );
                        u.d.text(
                            cell.at(34., 29., cell.w - 255., 20.),
                            &channels,
                            font(12),
                            u.p.secondary,
                        );
                        u.d.text(
                            cell.at(cell.w - 231., 0., 73., 58.),
                            &format!("{} 次", g.count),
                            font(13).right(),
                            u.p.secondary,
                        );
                        u.d.text(
                            cell.at(cell.w - 146., 0., 137., 58.),
                            &duration(g.ms),
                            font(14).strong().right(),
                            u.p.text,
                        );
                        u.hit(cell, &g.tool, Action::Ai(C::Expand(g.tool.clone())));
                    }
                    Row::Excluded => u.d.text(
                        cell.inset(12., 0.),
                        "识别有误 · 不计入统计与报告",
                        font(13).strong(),
                        u.p.secondary,
                    ),
                    Row::Detail(v) => {
                        let name = if v.status == "mistake" {
                            format!("{} · {}", v.observation.tool, interval(v))
                        } else {
                            interval(v)
                        };
                        let meta = [label(&v.status), &v.purpose]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        u.d.text(
                            cell.at(37., 7., cell.w - 236., 21.),
                            &name,
                            font(13),
                            u.p.text,
                        );
                        u.d.text(
                            cell.at(37., 29., cell.w - 236., 21.),
                            &meta,
                            font(12),
                            u.p.secondary,
                        );
                        if v.note > 0 {
                            u.link(
                                cell.at(cell.w - 190., 15., 73., 28.),
                                "时间线",
                                Action::Ai(C::Timeline(v.note)),
                            );
                        }
                        u.button(
                            cell.at(cell.w - 112., 15., 105., 28.),
                            if v.note == 0 {
                                "添加说明…"
                            } else {
                                "查看与编辑…"
                            },
                            Action::Ai(C::Visit(v.id)),
                        );
                    }
                }
                u.divider(cell.x, cell.bottom(), cell.w);
            }
        });
    }
    fn student_notes(&mut self, area: Rect) {
        let a = self.a;
        let state = &a.history.state;
        let activity = &state.activity;
        if activity.notes.is_empty() {
            self.empty(
                area,
                Icon::Document,
                "还没有学生说明",
                "可以手动添加，也可以从一次前台时段开始。",
            );
            return;
        }
        self.scroll(
            area,
            Zone::Modal,
            114. * activity.notes.len() as f32,
            |u, start| {
                for (i, n) in activity.notes.iter().enumerate() {
                    let r = rect(area.x + 4., start + 114. * i as f32, area.w - 16., 112.);
                    if !r.intersection(area).visible() {
                        continue;
                    }
                    let s = &n.statement;
                    let included = state.prepared.contains(&n.id);
                    let name = if s.tool.is_empty() {
                        label(&s.status)
                    } else {
                        &s.tool
                    };
                    let stamp = format!(
                        "{} · {}第 {} 稿",
                        display_time(&n.time),
                        if n.current { "" } else { "旧稿 · " },
                        n.revision
                    );
                    u.d.text(
                        r.at(0., 6., r.w - 300., 23.),
                        name,
                        font(14).bold(),
                        u.p.text,
                    );
                    u.d.text(
                        r.at(r.w - 290., 6., 288., 23.),
                        &stamp,
                        font(12).right(),
                        u.p.secondary,
                    );
                    let detail = format!(
                        "{}  {}  {}  {}",
                        label(&s.status),
                        s.purpose,
                        if n.images.is_empty() {
                            String::new()
                        } else {
                            format!("{} 张截图", n.images.len())
                        },
                        essay_history::report::markdown(&s.markdown)
                            .split_whitespace()
                            .take(24)
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                    u.d.text(
                        r.row(31., 38.),
                        detail.trim(),
                        font(13).wrap(),
                        u.p.secondary,
                    );
                    u.link(
                        r.at(0., 74., 107., 26.),
                        "查看与编辑…",
                        Action::Ai(C::Edit(n.id)),
                    );
                    u.link(
                        r.at(113., 74., 72., 26.),
                        "时间线",
                        Action::Ai(C::Timeline(n.id)),
                    );
                    if s.visit > 0 {
                        u.link(
                            r.at(193., 74., 115., 26.),
                            "查看前台时段",
                            Action::Ai(C::Locate(s.visit)),
                        );
                    }
                    if activity.eligible(n) {
                        u.check(
                            r.at(r.w - 125., 74., 125., 26.),
                            if included {
                                "已加入报告"
                            } else {
                                "加入报告"
                            },
                            included,
                            Action::Ai(C::Include(n.id, !included)).when(!a.history.busy()),
                        );
                    }
                    u.divider(r.x, r.bottom(), r.w);
                }
            },
        );
    }
    fn tool_settings(&mut self, r: Rect) {
        let a = self.a;
        self.field(r.at(0., 1., r.w - 146., 29.), Field::AiQuery, "搜索工具");
        self.button(
            r.at(r.w - 132., 1., 132., 29.),
            "浏览器扩展…",
            Action::Ai(C::Folder),
        );
        self.d.text(
            r.row(39., 24.),
            "取消勾选以停止统计该工具。空闲 5 分钟后暂停计时。截图排除需另行设置。",
            font(12),
            self.p.secondary,
        );
        let query = a.field(Field::AiQuery).trim().to_lowercase();
        let tools: Vec<_> = CATALOG
            .tools
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.name.to_lowercase().contains(&query) || t.web.iter().any(|v| v.contains(&query))
            })
            .collect();
        let list = r.row(71., r.h - 71.);
        if tools.is_empty() {
            self.empty(list, Icon::Search, "没有匹配的工具", "仍可手动添加说明。");
            return;
        }
        self.scroll(list, Zone::Modal, 41. * tools.len() as f32, |u, start| {
            for (i, (idx, t)) in tools.iter().enumerate() {
                let row = rect(list.x, start + 41. * i as f32, list.w - 15., 39.);
                if !row.intersection(list).visible() {
                    continue;
                }
                let source = match (!t.windows.is_empty(), !t.web.is_empty()) {
                    (true, true) => "桌面 · 网页",
                    (true, false) => "桌面",
                    (false, true) => "网页",
                    _ => "手动补记",
                };
                if t.windows.is_empty() && t.web.is_empty() {
                    u.d.text(
                        row.at(24., 0., row.w - 235., 39.),
                        &t.name,
                        font(13),
                        u.p.secondary,
                    );
                } else {
                    u.check(
                        row.at(0., 0., row.w - 235., 39.),
                        &t.name,
                        !a.ai.consent.excluded.contains(&t.name),
                        Action::Ai(C::Tool(*idx)),
                    );
                }
                if t.category == "multi" {
                    u.d.text(
                        row.at(row.w - 222., 0., 110., 39.),
                        "多用途工具",
                        font(12),
                        u.p.secondary,
                    );
                }
                u.d.text(
                    row.at(row.w - 110., 0., 109., 39.),
                    source,
                    font(12).right(),
                    u.p.secondary,
                );
                u.divider(row.x, row.bottom(), row.w);
            }
        });
    }
    fn other_activity(&mut self, r: Rect) {
        let Some(p) = self.a.project() else {
            return;
        };
        let [keys, clicks, scroll, distance] = p.counts;
        self.d
            .text(r.row(3., 24.), "输入统计", font(14).bold(), self.p.text);
        self.d.text(
            r.row(34., 24.),
            &format!(
                "按键 {keys} 次    点击 {clicks} 次    滚动 {scroll} 次    移动 {distance} px"
            ),
            font(13),
            self.p.secondary,
        );
        self.d.text(
            r.row(80., 24.),
            "应用使用时长 · 汇总",
            font(14).bold(),
            self.p.text,
        );
        let list = r.row(114., r.h - 114.);
        self.scroll(list, Zone::Modal, p.apps.len() as f32 * 33., |u, y| {
            for (i, (name, seconds)) in p.apps.iter().enumerate() {
                let cell = rect(list.x, y + i as f32 * 33., list.w - 16., 32.);
                if cell.intersection(list).visible() {
                    u.d.text(
                        cell.at(0., 0., cell.w - 140., cell.h),
                        name,
                        font(13),
                        u.p.text,
                    );
                    u.d.text(
                        cell.at(cell.w - 133., 0., 133., cell.h),
                        &navigation::duration(*seconds),
                        font(13).right(),
                        u.p.secondary,
                    );
                }
            }
        });
    }
}
