use super::*;
use timeline::{Key, Row};

fn date_label(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| {
            d.format(crate::lang::t("%Y年%-m月%-d日", "%b %-d, %Y"))
                .to_string()
        })
        .unwrap_or_else(|_| date.into())
}
fn row_icon(row: &Row) -> Icon {
    match row.kind.split('.').next().unwrap_or("") {
        "session" => Icon::Clock,
        "reference" => Icon::Books,
        "coverage" => Icon::Warning,
        "ai" => Icon::Spark,
        "capture" => Icon::Cam,
        _ if row.grouped.len() >= 3 => Icon::Folder,
        _ => Icon::Document,
    }
}
/// DirectWrite indexes UTF-16 units. Keep each grapheme and its decorations in
/// the same layout, including emoji and non-BMP characters.
fn paragraph_text(
    c: &essay_history::Change,
    mode: ChangeView,
    full: bool,
    colors: Palette,
) -> (String, Vec<TextMark>) {
    use essay_history::EditKind::*;
    let mut text = String::new();
    let mut marks = Vec::new();
    let mut start = 0;
    for run in &c.runs {
        if (mode == ChangeView::Before && run.kind == Add)
            || (mode == ChangeView::After && run.kind == Remove)
        {
            continue;
        }
        let value = if full {
            &run.text
        } else {
            run.compact.as_ref().unwrap_or(&run.text)
        };
        let value = if mode == ChangeView::Before {
            run.before.as_ref().unwrap_or(value)
        } else {
            value
        };
        text.push_str(value);
        let length = value.encode_utf16().count() as u32;
        if mode == ChangeView::Edits && run.kind != Same && length > 0 {
            let removed = run.kind == Remove;
            marks.push(TextMark {
                start,
                length,
                color: if removed { colors.remove } else { colors.add },
                removed,
            });
        }
        start += length;
    }
    (text, marks)
}

impl Studio<'_> {
    pub(super) fn change_counts(&self, r: Rect, changes: &[essay_history::Change]) {
        let mut x = 0.;
        let mut counts = [0; 3];
        for c in changes {
            counts[0] += c.added;
            counts[1] += c.replacements;
            counts[2] += c.removed;
        }
        for (value, label, color, unit) in [
            (
                counts[0],
                crate::lang::t("新增", "Added"),
                self.p.add,
                crate::lang::t("字", "chars"),
            ),
            (
                counts[1],
                crate::lang::t("修改", "Edited"),
                self.p.secondary,
                crate::lang::t("处", "places"),
            ),
            (
                counts[2],
                crate::lang::t("删除", "Delete"),
                self.p.remove,
                crate::lang::t("字", "chars"),
            ),
        ] {
            if value == 0 {
                continue;
            }
            let s = format!("{label} {value} {unit}");
            let w = self.d.measure(&s, font(12).strong(), 1000.).0 + 2.;
            if x < r.w {
                self.d.text(
                    r.at(x, 0., w.min(r.w - x), r.h),
                    &s,
                    font(12).strong(),
                    color,
                );
            }
            x += w + 10.;
        }
        if x == 0. {
            self.d.text(
                r,
                crate::lang::t("段落间距变化", "Paragraph spacing changed"),
                font(12),
                self.p.secondary,
            )
        }
    }

    pub(super) fn timeline(&mut self, r: Rect, p: &Project) {
        let a = self.a;
        let timeline = &a.timeline;
        let bar = r.inset(18., 0.).row(11., 27.);
        let session = a
            .sessions()
            .into_iter()
            .find(|(k, _)| *k == timeline.session)
            .map_or_else(
                || crate::lang::t("全部会话", "All Sessions").into(),
                |(_, label)| label,
            );
        let left = bar.w - 422.;
        self.field(
            bar.at(0., 0., left - 15., 27.),
            Field::Find,
            crate::lang::t("搜索事件和备注", "Search events and notes"),
        );
        self.picker(
            bar.at(left, 0., 103., 26.),
            menus::categories()[timeline.filter],
            Pick::Category,
            true,
        );
        self.picker(
            bar.at(left + 116., 0., 145., 26.),
            &session,
            Pick::Session,
            true,
        );
        self.check(
            bar.at(left + 275., 0., 63., 26.),
            crate::lang::t("含索引", "Include index entries"),
            timeline.index,
            Action::Toggle(Toggle::Index),
        );
        self.button(
            bar.at(left + 344., 0., 78., 26.),
            crate::lang::t("AI 活动…", "AI activity…"),
            Action::Open(Panel::Activity),
        );
        self.divider(r.x, r.y + 49., r.w);
        let view = r.row(50., r.h - 50.);
        if timeline.rows.is_empty() {
            self.empty(
                view,
                Icon::Clock,
                crate::lang::t("暂无记录", "No events"),
                "",
            );
            return;
        }
        let mut height: f32 = 0.;
        let mut previous = None;
        let mut visible = Vec::new();
        let offset = a.offset(Zone::Main);
        for row in timeline.rows.iter().take(timeline.limit) {
            let date = row.time.split_whitespace().next().unwrap_or("");
            let section = previous != Some(date);
            previous = Some(date);
            if section {
                height += 38.;
            }
            let expanded = timeline.expanded == Some(row.key);
            let mut head: f32 = if matches!(row.key, Key::Frame(_)) {
                58.
            } else {
                52.
            };
            if expanded && !row.detail.is_empty() {
                head = head.max(
                    35. + self
                        .d
                        .measure(&row.detail, font(12).wrap(), view.w - 235.)
                        .1,
                );
            }
            let body = if expanded {
                self.expanded_height(row)
            } else {
                0.
            };
            if timeline.focus == Some(row.key) && self.active {
                self.scene.initial = Some((Zone::Main, (height - view.h * 0.35).max(0.)));
            }
            if (height + head + body) > offset && height - 38. < offset + view.h {
                visible.push((row, height, head, body, section.then_some(date)));
            }
            height += head + body;
        }
        let more = timeline.limit < timeline.rows.len();
        let dir = p.dir();
        self.scroll(
            view,
            Zone::Main,
            height + if more { 60. } else { 12. },
            |u, y| {
                // Draw only the rows in the viewport, including a variable-height expanded item.
                for (row, top, h, extra, section) in visible {
                    if let Some(date) = section {
                        let title = rect(view.x + 16., y + top - 38., view.w - 32., 28.);
                        u.d.text(title, &date_label(date), font(12).strong(), u.p.secondary);
                        u.divider(title.x, title.bottom(), title.w);
                    }
                    let head = rect(view.x + 16., y + top, view.w - 32., h);
                    let open = timeline.expanded == Some(row.key);
                    let actionable =
                        matches!(row.key, Key::Frame(_) | Key::Entry(_)) || !row.detail.is_empty();
                    if actionable {
                        u.hover(head, false, 8.);
                        u.hit(head, &row.title, Action::Expand(row.key));
                        u.d.icon(
                            head.at(head.w - 17., 0., 17., h),
                            if open { Icon::Down } else { Icon::Right },
                            12.,
                            u.p.secondary,
                        );
                    }
                    u.d.text(
                        head.at(0., 0., 78., h),
                        row.time.split_whitespace().nth(1).unwrap_or(""),
                        font(12).right(),
                        u.p.secondary,
                    );
                    let mut left = 162.;
                    if let Key::Frame(i) = row.key {
                        if let Some(f) = p.frames.get(i) {
                            let img = head.at(92., 7., 76., 44.);
                            if !u.d.file(img, &dir.join(f.image_name()), 5.) {
                                u.d.icon(img, Icon::Image, 18., u.p.secondary)
                            }
                            left += 20.;
                        }
                    } else {
                        u.d.icon(head.at(92., 0., 56., h), row_icon(row), 19., u.p.accent);
                    }
                    let text = head.at(left, 0., head.w - left - 38., h);
                    if row.detail.is_empty() {
                        u.d.text(text, &row.title, font(12).strong(), u.p.text);
                    } else {
                        u.d.text(text.row(6., 19.), &row.title, font(12).strong(), u.p.text);
                        u.d.text(
                            text.row(26., h - 29.),
                            &row.detail,
                            if open { font(12).wrap() } else { font(12) },
                            u.p.secondary,
                        );
                    }
                    if extra > 0. {
                        u.expanded(head.at(92., h, head.w - 92., extra - 10.), row);
                    }
                    u.divider(head.x + 25., head.bottom() + extra - 1., head.w - 25.);
                }
                if more {
                    u.link(
                        rect(view.x + 25., y + height + 10., 160., 29.),
                        crate::lang::t("载入更早的记录", "Load Earlier Events"),
                        Action::Older,
                    );
                }
            },
        );
    }
    fn expanded_height(&self, row: &Row) -> f32 {
        if row.grouped.len() >= 3 {
            return 34. + (row.grouped.len() as f32 * 30.).min(300.);
        }
        let Key::Entry(id) = row.key else { return 0. };
        if row.kind.starts_with("reference.") {
            return if row.kind == "reference.removed" {
                0.
            } else {
                62.
            };
        }
        if row.kind == "ai.declared" {
            return 62.;
        }
        if self.a.history.entry(id).is_some_and(library::is_version) {
            let n = self
                .a
                .history
                .preview(id, -1)
                .map_or(0, |s| s.changes.len().min(8));
            return 73. + (n as f32 * 34.).clamp(48., 260.);
        }
        0.
    }
    fn expanded(&mut self, r: Rect, row: &Row) {
        let a = self.a;
        let ready = !a.history.busy();
        let Key::Entry(id) = row.key else { return };
        let Some(e) = a.history.entry(id) else { return };
        self.d.fill(r, 12., self.p.group);
        let body = r.inset(12., 12.);
        if row.grouped.len() >= 3 {
            self.scroll(
                body,
                Zone::Details,
                row.grouped.len() as f32 * 30.,
                |u, y| {
                    for (i, &key) in row.grouped.iter().enumerate() {
                        let cell = rect(body.x, y + i as f32 * 30., body.w, 30.);
                        if !cell.intersection(body).visible() {
                            continue;
                        }
                        if let Some(v) = a.history.entry(key) {
                            u.d.icon(
                                cell.at(0., 0., 20., 30.),
                                Icon::Document,
                                16.,
                                u.p.secondary,
                            );
                            u.d.text(
                                cell.at(29., 0., cell.w - 128., 30.),
                                &v.name,
                                font(13),
                                u.p.text,
                            );
                            if library::is_version(v) {
                                u.link(
                                    cell.at(cell.w - 89., 2., 89., 26.),
                                    crate::lang::t("查看版本", "Show Version"),
                                    Action::Compare(key),
                                )
                            }
                        }
                    }
                },
            );
        } else if e.kind.starts_with("reference.") {
            self.button(
                body.at(0., 0., 89., 27.),
                crate::lang::t("查看资料", "Show Source"),
                Action::Source(id),
            );
        } else if matches!(e.kind.as_str(), "ai.visit" | "ai.note" | "ai.declared") {
            let visit = e.kind == "ai.visit";
            self.button(
                body.at(0., 0., 122., 27.),
                if visit {
                    crate::lang::t("查看前台时段…", "Foreground activity…")
                } else {
                    crate::lang::t("查看与修订…", "Edit…")
                },
                Action::Ai(if visit {
                    activity_editor::Command::Locate(id)
                } else {
                    activity_editor::Command::Edit(id)
                })
                .when(ready),
            );
        } else if library::is_version(e) {
            self.diff(
                body.row(0., body.h - 39.),
                a.history.preview(id, -1),
                e.parent.is_empty(),
                8,
                Some(id),
            );
            self.button(
                body.at(0., body.h - 27., 95., 27.),
                crate::lang::t("比较版本…", "Compare…"),
                Action::Compare(id),
            );
            self.button(
                body.at(105., body.h - 27., 112., 27.),
                crate::lang::t("恢复为副本…", "Restore a Copy…"),
                Action::Restore(id).when(ready),
            );
        }
    }
    pub(super) fn diff(
        &mut self,
        r: Rect,
        preview: Option<&essay_history::State>,
        plain: bool,
        limit: usize,
        more: Option<i64>,
    ) {
        let Some(state) = preview else {
            self.d.text(
                r,
                crate::lang::t("正在对比…", "Comparing…"),
                font(13).center(),
                self.p.secondary,
            );
            return;
        };
        let changes = &state.changes;
        if changes.is_empty() {
            let s = if state.preview.is_empty() {
                crate::lang::t("暂无可显示的正文差异", "No text changes to show")
            } else {
                &state.preview
            };
            let h = self.d.measure(s, font(13).wrap(), r.w - 10.).1;
            self.scroll(r, Zone::Diff, h, |u, y| {
                u.d.text(
                    rect(r.x + 4., y, r.w - 10., h),
                    s,
                    font(13).wrap(),
                    u.p.secondary,
                )
            });
            return;
        }
        let full_view = more.is_none() && !plain;
        let mode = if plain {
            ChangeView::After
        } else if full_view {
            self.a.form.change_view
        } else {
            ChangeView::Edits
        };
        let full = plain || (full_view && self.a.form.full_paragraphs);
        let width = (r.w - 44.).max(20.);
        let mut rows = Vec::new();
        let mut height = 0f32;
        for c in changes.iter().take(limit) {
            let number = match mode {
                ChangeView::Edits if c.current == 0 => c.original,
                ChangeView::Before => c.original,
                _ => c.current,
            };
            if number == 0 {
                continue;
            }
            let (text, marks) = paragraph_text(c, mode, full, self.p);
            let blank = text.is_empty();
            let layout = self.d.paragraph(
                if blank {
                    crate::lang::t("空段落", "Empty paragraph").to_owned()
                } else {
                    text
                },
                marks,
                width,
                self.p.mode == Mode::HighContrast,
            );
            let Ok(layout) = layout else {
                self.d.text(
                    r,
                    crate::lang::t(
                        "此段暂时无法排版，请恢复副本查看。",
                        "Cannot display this paragraph. Restore a copy to view it.",
                    ),
                    font(13).wrap(),
                    self.p.secondary,
                );
                return;
            };
            let h = layout.height + 12.;
            rows.push((height, h, number, layout, blank));
            height += h;
        }
        if rows.is_empty() {
            self.d.text(
                r,
                if mode == ChangeView::Before {
                    crate::lang::t(
                        "这些段落是本次新增的。",
                        "These paragraphs were added in this version.",
                    )
                } else {
                    crate::lang::t(
                        "这些段落已在此版删除。",
                        "These paragraphs were removed in this version.",
                    )
                },
                font(13).center(),
                self.p.secondary,
            );
            return;
        }
        let footer = more.filter(|_| changes.len() > limit);
        self.scroll(
            r,
            Zone::Diff,
            height + if footer.is_some() { 32. } else { 0. },
            |u, y| {
                for (top, h, number, layout, blank) in rows {
                    let line = rect(r.x, y + top, r.w, h);
                    if !line.intersection(r).visible() {
                        continue;
                    }
                    u.d.text(
                        line.at(0., 4., 28., 20.),
                        &number.to_string(),
                        font(11).right(),
                        u.p.secondary,
                    );
                    u.d.draw_paragraph(
                        line.at(37., 5., width, h - 9.),
                        &layout,
                        if blank { u.p.secondary } else { u.p.text },
                    );
                }
                if let Some(id) = footer {
                    u.link(
                        rect(r.x, y + height, r.w, 28.),
                        &translated_format!(
                            "查看全部 {} 段",
                            "Show all {} paragraphs",
                            changes.len()
                        ),
                        Action::Compare(id),
                    );
                }
            },
        )
    }
    pub(super) fn compare(&mut self, r: Rect) {
        let a = self.a;
        let f = &a.form;
        let body = r.inset(22., 22.);
        self.primary(
            body.at(body.w - 62., 0., 62., 28.),
            crate::lang::t("完成", "Done"),
            Action::Dismiss,
        );
        let Some(e) = a.history.entry(f.version) else {
            self.d.text(
                body,
                crate::lang::t("此版本已移除。", "This version was removed."),
                font(14).center(),
                self.p.secondary,
            );
            return;
        };
        let version = library::is_version(e);
        let ready = !a.history.busy();
        self.d.icon(
            body.at(0., 0., 24., 28.),
            Icon::Versions,
            21.,
            self.p.accent,
        );
        self.d.text(
            body.at(33., 0., body.w - 236., 28.),
            file_title(&e.name),
            font(18).bold(),
            self.p.text,
        );
        let mut top = 43.;
        if version {
            self.control(
                body.at(body.w - 180., 0., 107., 28.),
                if e.pinned {
                    crate::lang::t("取消固定", "Unpin")
                } else {
                    crate::lang::t("固定版本", "Pin")
                },
                Some(Icon::Pin),
                Style::Regular,
                Action::Run(if e.pinned { "unpin" } else { "pin" }, e.id.to_string()).when(ready),
            );
            self.d.text(
                body.at(0., 43., 39., 27.),
                crate::lang::t("基准", "Compare with"),
                font(13),
                self.p.text,
            );
            let base = match f.base {
                -1 => crate::lang::t("上一版", "Previous Version").into(),
                0 => crate::lang::t("显示全部正文", "Show All Text").into(),
                id => a.version_label(id),
            };
            self.picker(body.at(42., 43., 260., 27.), &base, Pick::Base, true);
            self.d.icon(
                body.at(314., 43., 42., 27.),
                Icon::Right,
                15.,
                self.p.secondary,
            );
            self.d.text(
                body.at(368., 43., 40., 27.),
                crate::lang::t("查看", "View"),
                font(13),
                self.p.text,
            );
            self.picker(
                body.at(412., 43., body.w - 412., 27.),
                &a.version_label(e.id),
                Pick::Current,
                true,
            );
            top += 41.;
        }
        let state = a.history.preview(e.id, f.base);
        let plain = !version || f.base == 0 || (e.parent.is_empty() && f.base < 0);
        if let Some(data) = state.filter(|s| !plain && !s.changes.is_empty()) {
            let modes = [ChangeView::Edits, ChangeView::Before, ChangeView::After];
            self.segments(
                body.at(0., top, 178., 27.),
                &[
                    crate::lang::t("改动", "Changes"),
                    crate::lang::t("改前", "Before"),
                    crate::lang::t("改后", "After"),
                ],
                f.change_view as usize,
                |i| Action::ShowChanges(modes[i]),
            );
            self.change_counts(body.at(193., top, body.w - 306., 27.), &data.changes);
            if data
                .changes
                .iter()
                .flat_map(|c| &c.runs)
                .any(|run| run.compact.is_some())
            {
                self.check(
                    body.at(body.w - 103., top, 103., 27.),
                    crate::lang::t("完整段落", "Full text"),
                    f.full_paragraphs,
                    Action::Toggle(Toggle::FullParagraphs),
                );
            }
            top += 39.;
        }
        let block = body.row(top, body.h - top - 65.);
        self.d.fill(block, 14., self.p.group);
        let read = reader::readable(&e.name);
        let content = block.inset(12., 12.);
        let h = content.h - if read { 40. } else { 0. };
        self.diff(content.row(0., h), state, plain, usize::MAX, None);
        if read {
            self.button(
                content.at(0., h + 11., 111., 28.),
                crate::lang::t("打开此版预览", "Preview this version"),
                Action::Read(e.id, 1),
            )
        }
        let foot = body.row(body.h - 54., 54.);
        if e.name.to_lowercase().ends_with(".docx") {
            self.d.text(
                foot.at(0., 0., 421., 17.),
                crate::lang::t("仅比较正文和表格，忽略已删除修订、页眉、批注和样式。","Compares body text and tables. Skips tracked deletions, headers, comments and formatting."),
                font(11),
                self.p.secondary,
            );
        }
        if state.is_some_and(|s| {
            s.preview
                .contains(crate::lang::t("预览已截断", "Partial preview"))
        }) {
            self.d.text(
                foot.at(0., 17., 421., 17.),
                crate::lang::t(
                    "预览已截断，可另存完整原件。",
                    "Partial preview. Save a copy to see the complete original.",
                ),
                font(11),
                self.p.secondary,
            );
        }
        let hash = foot.at(0., 34., 276., 20.);
        self.d.text(
            hash,
            &format!("SHA-256   {:.16}…", e.hash),
            font(11).mono(),
            self.p.secondary,
        );
        self.hit(
            hash,
            crate::lang::t("复制 SHA-256", "Copy SHA-256"),
            Action::Copy(e.hash.clone()),
        );
        if version {
            self.button(
                foot.at(foot.w - 216., 19., 92., 29.),
                crate::lang::t("加入资料库", "Add to Research"),
                Action::Run("collect", e.id.to_string()).when(ready),
            )
        }
        self.control(
            foot.at(foot.w - 113., 19., 113., 29.),
            crate::lang::t("恢复为副本…", "Restore a Copy…"),
            None,
            Style::Primary,
            Action::Restore(e.id).when(ready),
        );
    }
}
