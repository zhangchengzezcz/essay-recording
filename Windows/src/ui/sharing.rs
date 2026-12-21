use super::*;
use menus::{GRID, LANG, RESOLUTION, SPEED};
use report::{Item, Material};

impl Studio<'_> {
    pub(super) fn sharing(&mut self, r: Rect, p: &Project) {
        let a = self.a;
        let selected = p.selected_count();
        let media = selected > 0 && a.export.is_none();
        let ready = !a.history.busy();
        let items = [
            (
                Icon::Report,
                "项目报告 · PDF",
                "默认附上现存截图和已加入的说明。自选文件编辑，一次保存中英文双版。",
                "查看项目报告…",
                Action::Open(Panel::Report).when(ready),
            ),
            (
                Icon::Film,
                "视频 · MP4",
                "将已选截图合成为延时视频，可选时间水印与分辨率。",
                "导出视频…",
                Action::Open(Panel::Video).when(media),
            ),
            (
                Icon::Storyboard,
                "分镜 · PDF / PNG",
                "生成带时间、备注与统计信息的 A4 分镜页面。",
                "导出分镜…",
                Action::Open(Panel::Storyboard).when(media),
            ),
            (
                Icon::Archive,
                "完整项目归档 · ZIP",
                "未加密备份，含所有修订、AI 活动和未选画面。请妥善保管。",
                "导出归档…",
                Action::Open(Panel::Confirm(Confirm::Archive)).when(!a.locked()),
            ),
        ];
        let width = r.w - 44.;
        let cols = (((width + 14.) / 274.).floor() as usize).clamp(1, 4);
        let w = ((width + 14.) / cols as f32 - 14.).min(420.);
        let bottom = 79. + items.len().div_ceil(cols) as f32 * 166.;
        self.scroll(r, Zone::Main, bottom + 112., |u, y| {
            let c = rect(r.x + 22., y, width, r.h);
            u.d.text(c.row(18., 26.), "导出与分享", font(18).bold(), u.p.text);
            u.d.text(
                c.row(44., 19.),
                &format!(
                    "视频与分镜已选 {selected} 张截图 · {} 个版本 · {} 项资料",
                    a.history.state.usage.versions,
                    a.history.state.sources.len()
                ),
                font(12),
                u.p.secondary,
            );
            for (i, (icon, title, summary, caption, action)) in items.into_iter().enumerate() {
                let block = c.at(
                    (i % cols) as f32 * (w + 14.),
                    79. + (i / cols) as f32 * 166.,
                    w,
                    152.,
                );
                u.d.fill(block, 16., u.p.group);
                let inner = block.inset(18., 16.);
                u.d.icon(inner.at(0., 0., 27., 24.), icon, 22., u.p.accent);
                u.d.text(
                    inner.at(37., 0., inner.w - 37., 24.),
                    title,
                    font(14).bold(),
                    u.p.text,
                );
                u.d.text(inner.row(32., 55.), summary, font(12).wrap(), u.p.secondary);
                u.control(
                    inner.at(inner.w - 123., 94., 123., 26.),
                    caption,
                    None,
                    if i == 0 { Style::Primary } else { Style::Quiet },
                    action,
                );
            }
            u.divider(c.x, c.y + bottom + 4., width);
            let storage = c.row(bottom + 23., 64.);
            u.d.fill(storage, 16., u.p.group);
            u.d.text(
                storage.at(16., 13., width - 238., 21.),
                "校验与存储",
                font(13).strong(),
                u.p.text,
            );
            u.d.text(
                storage.at(16., 33., width - 238., 17.),
                "检查版本对象 SHA-256 完整性，或管理本地存储空间。",
                font(11),
                u.p.secondary,
            );
            u.button(
                storage.at(width - 209., 19., 93., 26.),
                "校验完整性",
                Action::Run("verify", String::new()).when(ready),
            );
            u.button(
                storage.at(width - 107., 19., 91., 26.),
                "管理存储…",
                Action::Open(Panel::Storage).when(ready),
            );
        });
    }
    pub(super) fn media_form(&mut self, r: Rect, panel: Panel) {
        let a = self.a;
        let f = &a.form;
        let video = panel == Panel::Video;
        let ready = a.export.is_none();
        let count = a.project().map_or(0, Project::selected_count);
        let body = r.inset(24., 22.);
        self.d.text(
            body.row(0., 25.),
            if video {
                "导出写作视频"
            } else {
                "导出分镜"
            },
            font(17).bold(),
            self.p.text,
        );
        let desc = if video {
            format!("使用 {count} 张截图。优先使用 H.265，不可用时使用 H.264。")
        } else {
            format!("将已选的 {count} 张截图排版为 A4 分镜，包含时间、备注与统计信息。")
        };
        self.d
            .text(body.row(34., 37.), &desc, font(13).wrap(), self.p.secondary);
        let labels = if video {
            ["每张持续时长", "输出分辨率", ""]
        } else {
            ["导出格式", "每页布局", "分镜语言"]
        };
        for (i, label) in labels.into_iter().enumerate() {
            self.d.text(
                body.at(0., 73. + 42. * i as f32, 154., 27.),
                label,
                font(13),
                self.p.text,
            );
        }
        let cell = |i: f32| body.at(166., 73. + i * 42., body.w - 166., 27.);
        let estimates = if video {
            self.picker(cell(0.), SPEED[f.duration], Pick::Duration, ready);
            self.picker(cell(1.), RESOLUTION[f.resolution], Pick::Resolution, ready);
            self.check(
                body.row(157., 26.),
                "在右下角显示时间戳与序号水印",
                f.marks,
                Action::Toggle(Toggle::Watermark).when(ready),
            );
            format!(
                "预计成片时长  {:.1} 秒",
                count as f64 * (f.duration + 1) as f64 * 0.5
            )
        } else {
            self.segments(cell(0.), &["PDF", "PNG"], f.format, |i| {
                Action::Choose(Pick::Format, i).when(ready)
            });
            self.picker(cell(1.), GRID[f.grid], Pick::Grid, ready);
            self.picker(cell(2.), LANG[f.language], Pick::Language, ready);
            format!("预计生成 {} 页", count.div_ceil([4, 6, 9][f.grid]))
        };
        self.d
            .text(body.row(191., 19.), &estimates, font(12), self.p.secondary);
        if !ready {
            self.d.text(
                body.row(224., 39.),
                if video {
                    "正在编码视频…"
                } else {
                    "正在生成分镜…"
                },
                font(13).center(),
                self.p.secondary,
            )
        } else if let Some(path) = &f.output {
            let out = body.row(216., 59.);
            self.d.alpha(out, 10., self.p.add, 0.09);
            self.d.text(
                out.at(13., 7., out.w - 210., 21.),
                "导出成功",
                font(13).strong(),
                self.p.add,
            );
            self.d.text(
                out.at(13., 29., out.w - 210., 20.),
                &path.file_name().unwrap_or_default().to_string_lossy(),
                font(12),
                self.p.secondary,
            );
            self.button(
                out.at(out.w - 196., 16., 116., 27.),
                "在文件夹中显示",
                Action::Exported(false),
            );
            self.button(
                out.at(out.w - 70., 16., 59., 27.),
                "打开",
                Action::Exported(true),
            );
        }
        self.button(
            body.at(body.w - 225., body.h - 29., 62., 29.),
            "关闭",
            Action::Dismiss.when(ready),
        );
        self.primary(
            body.at(body.w - 153., body.h - 29., 153., 29.),
            "选择保存位置并导出",
            Action::Save.when(ready && count > 0),
        );
    }
    pub(super) fn composer(&mut self, r: Rect) {
        let a = self.a;
        let Some(project) = a.project() else { return };
        let group = a.form.report_group;
        let state = &a.history.state;
        let s = &a.form.report;
        let body = r.inset(22., 20.);
        let notes = s.note_ids();
        let count = s
            .selected
            .iter()
            .filter(|v| matches!(v, Item::Picture(_)))
            .count();
        let ready = !a.history.busy()
            && (!s.selected.is_empty()
                || !s.appendix.is_empty()
                || (s.sessions
                    && (project
                        .events
                        .iter()
                        .any(|e| e.kind.starts_with("session."))
                        || state.entries.iter().any(|e| {
                            e.kind.starts_with("coverage.")
                                || matches!(e.kind.as_str(), "ai.gap" | "ai.resumed")
                        })))
                || !project.deleted.is_empty());
        self.d.text(
            body.at(0., 0., body.w - 215., 28.),
            &project.title,
            font(18).bold(),
            self.p.text,
        );
        self.d.text(
            body.at(0., 30., body.w - 215., 22.),
            &format!(
                "录制截图 {count}/{} 张    ·    已删除 {} 张    ·    AI 说明 {} 条",
                project.frames.len(),
                project.deleted.len(),
                notes.len()
            ),
            font(12),
            self.p.secondary,
        );
        self.button(
            body.at(body.w - 193., 8., 61., 28.),
            "取消",
            Action::Dismiss,
        );
        self.primary(
            body.at(body.w - 121., 8., 121., 28.),
            "预览中英双版",
            Action::Save.when(ready),
        );
        let groups = [1, 0, 3, 2];
        self.segments(
            body.at(0., 62., 490., 28.),
            &["AI 使用", "文件编辑", "录制截图", "参考资料"],
            groups.iter().position(|&g| g == group).unwrap_or(4),
            |index| Action::ReportGroup(groups[index]),
        );
        self.button(
            body.at(body.w - 124., 62., 124., 28.),
            if group == 4 {
                "返回选材"
            } else {
                "报告详情…"
            },
            Action::ReportGroup(if group == 4 {
                usize::from(!state.activity.review.is_empty())
            } else {
                4
            }),
        );
        let area = body.row(106., body.h - 146.);
        match group {
            1 => self.report_visits(area),
            4 => self.report_privacy(area),
            _ => self.report_items(area, project, group),
        }
        self.divider(body.x, body.bottom() - 33., body.w);
        let hint = if !project.frames.is_empty() && state.activity.legacy_pictures {
            "旧版说明没有记录原图来源，分享前请核对录制截图。"
        } else if !s.protected.is_empty() {
            "聊天截图的原图和重复副本默认不选。要分享未遮挡的原图，请逐张勾选。"
        } else if !ready {
            "请选择一条说明、一张截图、一个版本或一项资料。"
        } else if project.frames.is_empty() && project.deleted.is_empty() {
            "只分享你选择的材料。工具在前台停留不代表使用了 AI。"
        } else {
            "现存截图默认全选。报告会显示删除数量、原截图时间范围和与 AI 前台时段的重合。"
        };
        self.d.text(
            body.row(body.h - 26., 26.),
            hint,
            font(12),
            self.p.secondary,
        );
    }

    fn report_privacy(&mut self, area: Rect) {
        let a = self.a;
        let s = &a.form.report;
        let state = &a.history.state;
        let left = area.at(0., 0., area.w * 0.47, area.h);
        let right = area.at(area.w * 0.53, 0., area.w * 0.47, area.h);
        self.d.text(
            left.row(0., 26.),
            "报告详情",
            font(14).strong(),
            self.p.text,
        );
        self.field(left.row(36., 28.), Field::Alias, "作品别名（默认隐藏原名）");
        self.field(left.row(75., 28.), Field::Byline, "署名（选填）");
        if !a.author.name.is_empty() {
            self.link(left.row(108., 24.), "使用我的署名", Action::UseAuthor);
        }
        self.check(
            left.row(142., 25.),
            "显示文件名，不含路径",
            s.names,
            Action::Toggle(Toggle::Names),
        );
        self.check(
            left.row(172., 25.),
            "会话时间与记录缺口",
            s.sessions,
            Action::Toggle(Toggle::Sessions),
        );
        let ids = report::intervals(state);
        let extra = ids
            .iter()
            .filter(|(visit, _)| {
                !state.activity.notes.iter().any(|n| {
                    n.statement.visit == *visit
                        && s.selected.contains(&Item::Note(n.id, Material::Time))
                })
            })
            .count();
        self.check(
            left.row(202., 25.),
            "附上全部已识别时段",
            !s.appendix.is_empty(),
            Action::Toggle(Toggle::Appendix).when(!ids.is_empty() || !s.appendix.is_empty()),
        );
        if !ids.is_empty() {
            self.d.text(
                left.row(233., 52.),
                &format!("附录将额外显示 {extra} 个时段，包含工具、时间和确认状态。已排除误判。"),
                font(12).wrap(),
                self.p.secondary,
            );
        }
        self.d.text(
            right.row(0., 26.),
            "隐藏指定文字",
            font(14).strong(),
            self.p.text,
        );
        self.field(right.row(36., 144.), Field::Redactions, "每行一项");
        self.d.text(
            right.row(190., 54.),
            "只替换报告文字。请在说明中遮挡聊天截图里的隐私信息。",
            font(12).wrap(),
            self.p.secondary,
        );
    }

    fn report_items(&mut self, area: Rect, project: &Project, group: usize) {
        let state = &self.a.history.state;
        let s = &self.a.form.report;
        let mut items = Vec::new();
        let list =
            match group {
                0 => {
                    self.d.text(
                        area.row(0., 24.),
                        "选择文件编辑",
                        font(14).bold(),
                        self.p.text,
                    );
                    self.link(
                        area.at(area.w - 85., 0., 85., 24.),
                        "清除选择",
                        Action::ReportAll(false),
                    );
                    items.extend(state.entries.iter().filter(|e| library::is_version(e)).map(
                        |e| {
                            (
                                Item::Version(e.id),
                                format!(
                                    "{}    ·    第 {} 版    ·    {}",
                                    file_title(&e.name),
                                    e.ordinal.unwrap_or_default(),
                                    display_time(&e.time)
                                ),
                            )
                        },
                    ));
                    if s.can_compare(state) {
                        self.check(
                            area.row(area.h - 33., 26.),
                            "展示两版间的正文改动，包括新增、替换和删除的文字",
                            s.diffs,
                            Action::Toggle(Toggle::Diffs),
                        );
                    } else {
                        self.d.text(
                            area.row(area.h - 33., 26.),
                            "只列原版次和保存时间。要展示正文改动，请选同一文件的两个版本。",
                            font(12),
                            self.p.secondary,
                        );
                    }
                    area.row(32., area.h - 73.)
                }
                2 => {
                    items.extend(
                        state
                            .sources
                            .iter()
                            .map(|v| (Item::Source(v.id), v.formatted.clone())),
                    );
                    area
                }
                _ => {
                    self.link(area.at(0., 0., 65., 26.), "全选", Action::ReportAll(true));
                    self.link(
                        area.at(70., 0., 78., 26.),
                        "全不选",
                        Action::ReportAll(false),
                    );
                    self.d.text(
                        area.at(161., 0., area.w - 161., 26.),
                        "不影响视频和分镜的选图",
                        font(12),
                        self.p.secondary,
                    );
                    for (i, frame) in project.frames.iter().enumerate() {
                        let label = if s.protected.contains(&i) {
                            "   ·   分享未应用聊天遮挡的原图"
                        } else {
                            ""
                        };
                        items.push((
                            Item::Picture(i),
                            format!(
                                "截图 {:03}   ·   {}{label}",
                                i + 1,
                                display_time(&frame.time)
                            ),
                        ));
                    }
                    area.row(34., area.h - 34.)
                }
            };
        if items.is_empty() {
            self.d.text(
                list,
                ["暂无作品版本", "", "暂无参考资料", "暂无录制截图"][group],
                font(13).center(),
                self.p.secondary,
            );
        }
        let h = if group == 3 { 76. } else { 38. };
        self.scroll(list, Zone::Report, items.len() as f32 * h, |u, start| {
            for (i, (item, text)) in items.iter().enumerate() {
                let row = rect(list.x + 5., start + i as f32 * h, list.w - 17., h);
                if !row.intersection(list).visible() {
                    continue;
                }
                u.check(
                    row,
                    text,
                    s.selected.contains(item),
                    Action::ReportItem(*item),
                );
                if let Item::Picture(index) = item {
                    let frame = &project.frames[*index];
                    if frame.valid_paths() {
                        u.d.file(
                            row.at(row.w - 108., 5., 102., 66.),
                            &project.dir().join(frame.image_name()),
                            6.,
                        );
                    }
                }
                u.divider(row.x + 21., row.bottom() - 1., row.w - 21.);
            }
        });
    }

    fn report_visits(&mut self, area: Rect) {
        use activity_editor::Command as C;
        use essay_history::report::{duration, interval};
        let state = &self.a.history.state;
        let activity = &state.activity;
        let s = &self.a.form.report;
        let rows = s.review(state);
        let focus = s.focused(&rows);
        let selected = s.note_ids();
        let side = area.at(0., 0., 232., area.h);
        self.d
            .text(side.row(0., 28.), "学生选材", font(14).bold(), self.p.text);
        self.link(
            side.at(side.w - 106., 0., 102., 28.),
            "添加说明…",
            Action::Ai(C::Manual),
        );
        let history = activity.review.iter().any(|r| !r.current);
        let list = side.row(34., side.h - if history { 68. } else { 34. });
        if history {
            self.check(
                side.row(area.h - 28., 27.),
                "显示旧修订",
                s.previous,
                Action::Toggle(Toggle::PreviousNotes),
            );
        }
        let mut previous: Option<&str> = None;
        let mut offset = 0.;
        let mut layout = Vec::new();
        for row in &rows {
            let key = if row.visit == 0 {
                ""
            } else {
                row.tool.as_str()
            };
            let header = Some(key) != previous;
            previous = Some(key);
            if header {
                offset += 30.;
            }
            layout.push((*row, offset, header));
            offset += 59.;
        }
        self.scroll(list, Zone::ReportVisits, offset, |u, start| {
            for (row, top, header) in &layout {
                let cell = rect(list.x, start + top, list.w - 11., 56.);
                if *header {
                    let title = if row.visit == 0 {
                        "手动说明"
                    } else {
                        &row.tool
                    };
                    u.d.text(
                        cell.at(6., -30., cell.w - 78., 28.),
                        title,
                        font(13).strong(),
                        u.p.text,
                    );
                    if row.visit != 0 {
                        u.d.text(
                            cell.at(cell.w - 90., -30., 84., 28.),
                            &duration(row.total_ms),
                            font(11).right(),
                            u.p.secondary,
                        );
                    }
                }
                if !cell.intersection(list).visible() {
                    continue;
                }
                let marked = selected.contains(&row.note);
                let current = focus.is_some_and(|f| f.id == row.id);
                let note = activity.note(row.note);
                let visit = activity.visit(row.visit);
                let title = if let Some(v) = visit {
                    display_time(&v.observation.started)
                } else if row.tool.is_empty() {
                    "学生说明".into()
                } else {
                    row.tool.clone()
                };
                let status = if row.current {
                    note.map(|n| essay_history::ai::label(&n.statement.status))
                        .unwrap_or("未确认")
                } else {
                    "旧修订"
                };
                let detail = if let Some(v) = visit {
                    format!(
                        "{} · {} · {}",
                        if v.observation.source == "web" {
                            "网页"
                        } else {
                            "桌面应用"
                        },
                        duration(v.observation.ms),
                        status
                    )
                } else {
                    format!("{status} · 修订 {}", note.map_or(1, |n| n.revision))
                };
                u.hover(cell, current, 9.);
                let color = u.selected_text(current);
                u.d.text(
                    cell.at(10., 4., cell.w - 38., 23.),
                    &title,
                    font(12).strong(),
                    color,
                );
                u.d.text(
                    cell.at(10., 28., cell.w - 16., 22.),
                    &detail,
                    font(11),
                    if current { color } else { u.p.secondary },
                );
                if marked {
                    u.d.icon(
                        cell.at(cell.w - 23., 6., 16., 16.),
                        Icon::Check,
                        14.,
                        u.p.accent,
                    );
                }
                u.hit(
                    cell,
                    &format!("{title} · {detail}"),
                    Action::ReportFocus(row.id),
                );
            }
        });
        self.d.fill(area.at(242., 0., 1., area.h), 0., self.p.line);
        let right = area.at(261., 0., area.w - 261., area.h);
        let Some(row) = focus else {
            self.empty(
                right,
                Icon::Report,
                "暂无可选说明",
                "可直接添加 Markdown 说明或聊天截图。",
            );
            self.button(
                right.at(right.w * 0.5 - 68., right.h * 0.5 + 84., 136., 28.),
                "手动添加说明…",
                Action::Ai(C::Manual),
            );
            return;
        };
        let visit = activity.visit(row.visit);
        let note = activity.note(row.note);
        let name = if row.tool.is_empty() {
            "学生说明"
        } else {
            &row.tool
        };
        self.d.text(
            right.at(0., 0., right.w - 118., 28.),
            name,
            font(17).bold(),
            self.p.text,
        );
        self.button(
            right.at(right.w - 109., 0., 109., 28.),
            if note.is_some() {
                "修订说明…"
            } else {
                "添加说明…"
            },
            Action::Ai(if note.is_some() {
                C::Edit(row.note)
            } else {
                C::Visit(row.visit)
            }),
        );
        if let Some(v) = visit {
            self.d.text(
                right.row(32., 24.),
                &interval(v),
                font(12),
                self.p.secondary,
            );
        }
        let Some(note) = note else {
            self.empty(
                right.row(60., right.h - 60.),
                Icon::Report,
                "未确认",
                "可确认这次停留或添加说明。这段记录不会自动分享。",
            );
            return;
        };
        let st = &note.statement;
        let start = if visit.is_some() { 62. } else { 36. };
        let revision = if row.current { "修订" } else { "旧修订" };
        let heading = format!(
            "{}    ·    {}    ·    {revision} {}",
            essay_history::ai::label(&st.status),
            display_time(&note.time),
            note.revision
        );
        self.d.text(
            right.row(start, 23.),
            &heading,
            font(12).strong(),
            self.p.text,
        );
        let detail = right.row(start + 29., right.h - start - 29.);
        let mut height = 0.;
        let mut contents = Vec::new();
        for part in report::materials(note, state) {
            let (title, detail_text) = match part {
                Material::Text => (
                    if st.purpose.is_empty() {
                        "学生说明".into()
                    } else {
                        format!("学生说明 · {}", st.purpose)
                    },
                    essay_history::report::markdown(&st.markdown),
                ),
                Material::Time => ("附上此次前台时段".into(), String::new()),
                Material::Version => (
                    state
                        .entries
                        .iter()
                        .find(|e| e.id == st.version)
                        .map(|e| {
                            format!(
                                "关联作品 · 第 {} 版 · {}",
                                e.ordinal.unwrap_or_default(),
                                display_time(&e.time)
                            )
                        })
                        .unwrap_or_else(|| "关联作品".into()),
                    String::new(),
                ),
                Material::Source => (
                    "关联资料".into(),
                    state
                        .sources
                        .iter()
                        .find(|e| e.id == st.source)
                        .map(|e| e.formatted.clone())
                        .unwrap_or_default(),
                ),
                Material::Excerpt => ("作品节选".into(), st.excerpt.clone()),
                Material::Chat(id) => (
                    format!(
                        "聊天截图 {}",
                        note.images.iter().position(|&i| i == id).unwrap_or(0) + 1
                    ),
                    String::new(),
                ),
            };
            let h = if matches!(part, Material::Chat(_)) {
                96.
            } else if detail_text.is_empty() {
                36.
            } else {
                self.d
                    .measure(&detail_text, font(12).wrap(), detail.w - 48.)
                    .1
                    + 50.
            };
            contents.push((part, title, detail_text, height, h));
            height += h;
        }
        self.scroll(detail, Zone::Report, height, |u, y| {
            for (part, title, text, offset, h) in &contents {
                let r = rect(detail.x, y + offset, detail.w - 12., *h);
                if !r.intersection(detail).visible() {
                    continue;
                }
                let item = Item::Note(row.note, *part);
                u.check(
                    r.row(0., 32.),
                    title,
                    s.selected.contains(&item),
                    Action::ReportItem(item),
                );
                if let Material::Chat(id) = part {
                    if let Some(image) = u.a.thumbnails.images.get(id) {
                        u.d.raster(r.at(24., 32., 110., 60.), image);
                    } else {
                        u.d.text(
                            r.at(23., 31., r.w - 26., 30.),
                            "可在修订说明中查看图片",
                            font(11),
                            u.p.secondary,
                        );
                    }
                } else if !text.is_empty() {
                    u.d.text(
                        r.at(22., 32., detail.w - 48., h - 42.),
                        text,
                        font(12).wrap(),
                        u.p.secondary,
                    );
                }
            }
        });
    }
}

impl Studio<'_> {
    pub(super) fn reading(&mut self, r: Rect) {
        let a = self.a;
        let doc = &a.reader;
        let report = doc.id == 0;
        let ready = doc.job.is_none() && doc.image.is_some();
        let body = r.inset(20., 20.);
        let bar = body.row(0., 28.);
        if report {
            self.d.text(
                bar.at(0., 0., 147., 28.),
                "老师收到的 PDF",
                font(17).bold(),
                self.p.text,
            );
            self.segments(
                bar.at(160., 0., 171., 28.),
                &["中文", "English"],
                a.report_language,
                Action::ReportLanguage,
            );
            self.button(
                bar.at(bar.w - 227., 0., 92., 28.),
                "调整内容",
                Action::Dismiss,
            );
            self.primary(
                bar.at(bar.w - 125., 0., 125., 28.),
                "保存两份 PDF…",
                Action::SaveReport.when(ready),
            );
        } else {
            self.d.text(
                bar.at(0., 0., if doc.pdf { 271. } else { 548. }, 28.),
                &doc.name,
                font(15).bold(),
                self.p.text,
            );
            if doc.pdf {
                self.field(
                    bar.at(280., 0., 152., 28.),
                    Field::PageQuery,
                    "查找 PDF 正文",
                );
                self.button(
                    bar.at(442., 0., 59., 28.),
                    "查找",
                    Action::FindPage.when(
                        ready && !doc.finding() && !a.field(Field::PageQuery).trim().is_empty(),
                    ),
                );
                self.button(
                    bar.at(510., 0., 56., 28.),
                    "摘录",
                    Action::Excerpt.when(ready && !doc.text().is_empty()),
                );
            }
            self.button(
                bar.at(576., 0., 115., 28.),
                "识别当前页文字",
                Action::Ocr.when(ready),
            );
            self.primary(bar.at(701., 0., 63., 28.), "完成", Action::Dismiss);
        }
        let show = doc.show_text && !report && doc.pdf;
        let h = if report { 454. } else { 336. };
        let view = body.at(0., 42., if show { body.w - 245. } else { body.w }, h);
        self.d.fill(view, 12., self.p.group);
        let inner = view.inset(8., 8.);
        if let Some(image) = &doc.image {
            let full = inner.w * image.height as f32 / image.width as f32;
            let height = if doc.zoom { full.max(inner.h) } else { inner.h };
            self.scroll(inner, Zone::Reader, height, |u, y| {
                u.d.raster(rect(inner.x, y, inner.w, height), image);
            });
            self.hit(
                inner,
                if doc.zoom {
                    "显示整页"
                } else {
                    "适合宽度"
                },
                Action::Zoom,
            );
        } else {
            self.d.text(
                inner,
                if doc.job.is_some() {
                    "正在载入…"
                } else {
                    "无法显示预览"
                },
                font(13).center(),
                self.p.secondary,
            )
        }
        if show {
            let side = body.at(view.w + 12., 42., 233., h);
            self.d.text(
                side.row(0., 23.),
                "当前页正文",
                font(13).strong(),
                self.p.text,
            );
            self.icon_button(
                side.at(side.w - 28., 0., 28., 23.),
                Icon::Close,
                "关闭正文",
                Action::HideText,
            );
            let list = side.row(29., side.h - 29.);
            let width = list.w - 10.;
            let text = doc.text();
            let height = self.d.measure(text, font(13).wrap(), width).1;
            let query = a.field(Field::PageQuery).trim();
            let hit = reader::match_range(text, query);
            self.scroll(list, Zone::Details, height, |u, y| {
                let target = rect(list.x, y, width, height);
                if let Some(range) = hit {
                    u.d.change(target, text, range, u.p.text, u.p.accent, false)
                } else {
                    u.d.text(target, text, font(13).wrap(), u.p.text)
                }
            });
        }
        let nav = body.row(h + 47., 28.);
        if doc.pdf {
            self.icon_button(
                nav.at(0., 0., 29., 28.),
                Icon::Left,
                "上一页",
                Action::ReadPage(doc.page.saturating_sub(1)).when(ready && doc.page > 1),
            );
            self.d.text(
                nav.at(31., 0., 101., 28.),
                &format!("{} / {} 页", doc.page, doc.total),
                font(12).center(),
                self.p.secondary,
            );
            self.icon_button(
                nav.at(133., 0., 29., 28.),
                Icon::Right,
                "下一页",
                Action::ReadPage(doc.page + 1).when(ready && doc.page < doc.total),
            );
        }
        if doc.job.is_some() && doc.image.is_some() {
            self.d.text(
                nav.at(180., 0., 339., 28.),
                "正在识别文字…",
                font(12),
                self.p.secondary,
            )
        } else if doc.finding() {
            self.d.text(
                nav.at(180., 0., 339., 28.),
                "正在读取 PDF 正文…",
                font(12),
                self.p.secondary,
            )
        }
        self.link(
            nav.at(nav.w - 78., 0., 78., 28.),
            if doc.zoom {
                "显示整页"
            } else {
                "适合宽度"
            },
            Action::Zoom.when(ready),
        );
        if report {
            self.d.text(
                body.at(92., body.h - 26., body.w - 230., 25.),
                "相同材料，保留学生原文。文件名分别以 -中文.pdf 和 -English.pdf 结尾。",
                font(11).center(),
                self.p.secondary,
            );
            return;
        }
        let excerpt = !a.field(Field::Excerpt).is_empty() || a.focus == Some(Field::Excerpt);
        let note = body.row(419., 73.);
        if excerpt {
            self.field(note.at(0., 0., 286., note.h), Field::Excerpt, "摘录");
            self.field(
                note.at(298., 0., note.w - 298., note.h),
                Field::Annotation,
                "输入批注",
            );
        } else {
            self.field(note, Field::Annotation, "输入批注");
        }
        let foot = body.row(body.h - 28., 28.);
        let available = !a.history.busy() && ready;
        self.d.text(
            foot.at(0., 0., 528., 28.),
            if doc.reference {
                "批注单独保存，可从资料库回到这一页。"
            } else {
                "将此版本加入资料库后可以保存批注。"
            },
            font(12),
            self.p.secondary,
        );
        if doc.reference {
            let can_save = available
                && (!a.field(Field::Annotation).trim().is_empty()
                    || !a.field(Field::Excerpt).trim().is_empty());
            if doc.ocr {
                self.button(
                    foot.at(foot.w - 206., 0., 104., 28.),
                    "索引识别文字",
                    Action::IndexPage
                        .when(available && !a.field(Field::Annotation).trim().is_empty()),
                );
            }
            self.control(
                foot.at(foot.w - 90., 0., 90., 28.),
                "保存批注",
                None,
                Style::Primary,
                Action::Annotate.when(can_save),
            );
        } else {
            self.button(
                foot.at(foot.w - 94., 0., 94., 28.),
                "加入资料库",
                Action::Run("collect", doc.id.to_string()).when(available),
            );
        }
    }
}
