use super::*;
use capture::interval;
pub(super) fn categories() -> [&'static str; 7] {
    [
        crate::lang::t("全部事件", "All Events"),
        crate::lang::t("文件版本", "File Version"),
        crate::lang::t("截图", "Screenshots"),
        crate::lang::t("资料", "Sources"),
        crate::lang::t("AI 活动与说明", "AI activity"),
        crate::lang::t("记录缺口", "Gaps"),
        crate::lang::t("会话", "Session"),
    ]
}
pub(super) fn masks() -> [&'static str; 5] {
    [
        crate::lang::t("无遮挡", "No mask"),
        crate::lang::t("顶部 12%", "Top 12%"),
        crate::lang::t("右侧 25%", "Right 25%"),
        crate::lang::t("底部 15%", "Bottom 15%"),
        crate::lang::t("自定义区域", "Custom area"),
    ]
}
pub(super) fn methods() -> [&'static str; 3] {
    [
        crate::lang::t("跟随项目", "Project Default"),
        crate::lang::t("仅索引", "Index only"),
        crate::lang::t("保存版本", "Save versions"),
    ]
}
pub(super) const GRID: [&str; 3] = ["2 × 2", "2 × 3", "3 × 3"];
pub(super) const RESOLUTION: [&str; 2] = ["1080p (1920px)", "720p (1280px)"];
pub(super) fn lang() -> [&'static str; 2] {
    [crate::lang::t("中文", "Chinese"), "English"]
}
pub(super) fn speed() -> [&'static str; 4] {
    [
        crate::lang::t("0.5 秒", "0.5 s"),
        crate::lang::t("1.0 秒", "1.0 s"),
        crate::lang::t("1.5 秒", "1.5 s"),
        crate::lang::t("2.0 秒", "2.0 s"),
    ]
}
type MenuItems = Vec<(String, Action, bool)>;
impl App {
    fn choices(&self, pick: Pick) -> MenuItems {
        let mut choices = vec![];
        let mut add = |label: &str, id: usize, on: bool| {
            choices.push((label.into(), Action::Choose(pick, id), on))
        };
        let f = &self.form;
        match pick {
            Pick::AiStatus | Pick::AiPurpose | Pick::AiVersion | Pick::AiSource => {
                for (id, label, on) in self.ai_choices(pick) {
                    add(&label, id, on)
                }
            }
            Pick::Interval => {
                for (i, v) in CAPTURE_INTERVALS_SECONDS.into_iter().enumerate() {
                    add(&interval(v), i, f.seconds == v)
                }
                add(
                    crate::lang::t("自定义…", "Custom…"),
                    4,
                    !CAPTURE_INTERVALS_SECONDS.contains(&f.seconds),
                )
            }
            Pick::Display => {
                for (i, (key, label)) in f.target.screens.iter().enumerate() {
                    add(label, i, key == &f.target.screen)
                }
            }
            Pick::Window => {
                for (i, (key, label)) in f.target.windows.iter().enumerate() {
                    add(label, i, key == &f.target.window)
                }
            }
            Pick::Exclude => {
                for (i, app) in f.apps.iter().enumerate() {
                    add(
                        if app.is_empty() {
                            crate::lang::t("无", "None")
                        } else {
                            app
                        },
                        i,
                        app == &f.options.exclude,
                    )
                }
            }
            Pick::Session => {
                for (i, (id, s)) in self.sessions().iter().enumerate() {
                    add(s, i, *id == self.timeline.session)
                }
            }
            Pick::Version => {
                for (i, v) in self
                    .history
                    .versions(&self.library.resource)
                    .iter()
                    .enumerate()
                {
                    add(
                        &format!(
                            "{}{}",
                            if v.pinned {
                                crate::lang::t("已固定 · ", "Pinned · ")
                            } else {
                                ""
                            },
                            self.version_label(v.id)
                        ),
                        i,
                        v.id == self.library.version,
                    );
                }
            }
            Pick::Current | Pick::Base => {
                if pick == Pick::Base {
                    add(crate::lang::t("上一版", "Previous Version"), 0, f.base < 0);
                    add(
                        crate::lang::t("显示全部正文", "Show All Text"),
                        1,
                        f.base == 0,
                    )
                }
                for (i, v) in self.compare_versions().iter().enumerate() {
                    if pick == Pick::Base && v.id == f.version {
                        continue;
                    }
                    add(
                        &self.version_label(v.id),
                        i + if pick == Pick::Base { 2 } else { 0 },
                        v.id == if pick == Pick::Base {
                            f.base
                        } else {
                            f.version
                        },
                    )
                }
            }
            _ => {
                let (options, current): (&[&str], usize) = match pick {
                    Pick::Category => (&categories(), self.timeline.filter),
                    Pick::Mask => (&masks(), f.options.preset),
                    Pick::FileMode => (&methods(), self.file_mode()),
                    Pick::Resolution => (&RESOLUTION, f.resolution),
                    Pick::Duration => (&speed(), f.duration),
                    Pick::Grid => (&GRID, f.grid),
                    Pick::Language => (&lang(), f.language),
                    _ => (&[], 0),
                };
                for (i, label) in options.iter().enumerate() {
                    add(label, i, current == i)
                }
            }
        }
        choices
    }
    pub fn file_mode(&self) -> usize {
        self.history
            .state
            .files
            .iter()
            .find(|f| f.resource == self.library.resource)
            .map_or(0, |f| match f.policy.as_str() {
                "index" => 1,
                "versions" => 2,
                _ => 0,
            })
    }
    fn menu_items(&self, kind: Popup) -> MenuItems {
        use Action::*;
        if let Popup::Pick(pick) = kind {
            return self.choices(pick);
        }
        let mut items = vec![];
        let mut add = |s: &str, a| items.push((s.to_owned(), a, false));
        let h = &self.history.state;
        let idle = !self.locked();
        let ready = !self.history.busy();
        match kind {
            Popup::Project(i) => {
                let archived = self.projects[i].archived;
                add(
                    crate::lang::t("重命名…", "Rename…"),
                    Open(Panel::Rename(i)).when(idle),
                );
                add(
                    if archived {
                        crate::lang::t("取消归档", "Restore")
                    } else {
                        crate::lang::t("归档", "Archive")
                    },
                    Archive(i).when(idle),
                );
                add(
                    crate::lang::t("删除项目…", "Delete project…"),
                    Open(Panel::Confirm(Confirm::DeleteProject(i))).when(idle),
                );
            }
            Popup::Screenshots => {
                if let Some(p) = self.project() {
                    let count = p.selected_count();
                    let excluded = p.frames.len() - count;
                    add(
                        crate::lang::t("全选", "Select All"),
                        SelectFrames(Selection::All).when(excluded > 0),
                    );
                    add(
                        crate::lang::t("全不选", "Deselect"),
                        SelectFrames(Selection::None).when(count > 0),
                    );
                    add(
                        crate::lang::t("反选", "Invert"),
                        SelectFrames(Selection::Invert),
                    );
                    if excluded > 0 {
                        add(
                            &translated_format!(
                                "删除未选 ({excluded})…",
                                "Delete excluded ({excluded})…"
                            ),
                            Open(Panel::Confirm(Confirm::DeleteExcluded)),
                        );
                    }
                }
            }
            Popup::More => {
                add(
                    crate::lang::t("管理存储空间…", "Manage Storage…"),
                    Open(Panel::Storage).when(ready),
                );
                add(
                    crate::lang::t("重命名…", "Rename…"),
                    Open(Panel::Rename(self.selected)).when(idle),
                );
                add(
                    crate::lang::t("校验版本完整性", "Verify versions"),
                    Run("verify", String::new()).when(ready),
                );
                add(
                    crate::lang::t("打开项目文件夹", "Open project folder"),
                    Folder,
                );
            }
            Popup::Folder => {
                add(
                    crate::lang::t("关联本地文件夹…", "Link folder…"),
                    Bind.when(idle),
                );
                add(
                    crate::lang::t("使用托管文件夹", "Managed folder"),
                    Open(Panel::Confirm(Confirm::Managed)).when(idle && !h.managed),
                );
                if !h.root.is_empty() {
                    if h.managed {
                        add(
                            crate::lang::t("添加文件…", "Add files…"),
                            AddFiles {
                                managed: true,
                                folder: false,
                            }
                            .when(ready),
                        );
                        add(
                            crate::lang::t("添加文件夹…", "Add folder…"),
                            AddFiles {
                                managed: true,
                                folder: true,
                            }
                            .when(ready),
                        );
                    }
                    add(
                        crate::lang::t("在资源管理器中打开", "Open in Explorer"),
                        Reveal(usize::MAX),
                    );
                    add(
                        crate::lang::t("记录范围与容量…", "Tracking and Storage…"),
                        Open(Panel::Policy).when(ready),
                    );
                    add(
                        crate::lang::t("解除关联…", "Unlink…"),
                        Open(Panel::Confirm(Confirm::Unbind)).when(idle),
                    );
                }
                add(
                    crate::lang::t("管理存储空间…", "Manage Storage…"),
                    Open(Panel::Storage).when(ready),
                )
            }
            Popup::Version(id) => {
                if let Some(v) = self.history.entry(id) {
                    add(
                        crate::lang::t("对比任意两版…", "Compare Any Two Versions…"),
                        Compare(id),
                    );
                    add(
                        crate::lang::t("恢复为副本…", "Restore a Copy…"),
                        Restore(id).when(ready),
                    );
                    add(
                        if v.pinned {
                            crate::lang::t("取消固定", "Unpin")
                        } else {
                            crate::lang::t("固定此版本", "Pin This Version")
                        },
                        Run(if v.pinned { "unpin" } else { "pin" }, id.to_string()).when(ready),
                    );
                    add(
                        crate::lang::t("加入资料库", "Add to Research"),
                        Run("collect", id.to_string()).when(ready),
                    );
                    add(
                        crate::lang::t("在时间线中显示", "Show in Timeline"),
                        Jump(id),
                    );
                }
            }
            Popup::File(i) => {
                if let Some(item) = h.files.get(i) {
                    add(
                        crate::lang::t("在时间线中显示", "Show in Timeline"),
                        Jump(item.latest),
                    );
                    add(
                        crate::lang::t("在资源管理器中显示", "Show in Explorer"),
                        Reveal(i),
                    );
                }
            }
            Popup::Source(id) => {
                if let Some(e) = self.history.entry(id) {
                    add(
                        crate::lang::t("编辑引用…", "Edit Citation…"),
                        Open(Panel::Citation(id)).when(ready),
                    );
                    add(
                        crate::lang::t("在时间线中显示", "Show in Timeline"),
                        Jump(id),
                    );
                    if !e.hash.is_empty() {
                        add(
                            crate::lang::t("另存副本…", "Save a Copy…"),
                            Restore(id).when(ready),
                        );
                        if e.name.to_lowercase().ends_with(".pdf") {
                            add(
                                crate::lang::t("重新索引 PDF", "Reindex PDF"),
                                IndexPdf(id).when(ready),
                            )
                        }
                    }
                    add(
                        crate::lang::t("移除资料…", "Remove Source…"),
                        Open(Panel::Confirm(Confirm::Remove(id))).when(ready),
                    );
                }
            }
            Popup::Add => {
                add(
                    crate::lang::t("添加文件…", "Add files…"),
                    AddFiles {
                        managed: false,
                        folder: false,
                    }
                    .when(ready),
                );
                add(
                    crate::lang::t("添加文件夹…", "Add folder…"),
                    AddFiles {
                        managed: false,
                        folder: true,
                    }
                    .when(ready),
                );
                add(
                    crate::lang::t("添加网页链接…", "Add Web Link…"),
                    Open(Panel::Note(Prompt::Link)).when(ready),
                )
            }
            Popup::Frame(i) => {
                add(
                    crate::lang::t("查看大图", "Full size"),
                    Open(Panel::Frame(i)),
                );
                add(
                    if self.projects[self.selected].frames[i].included {
                        crate::lang::t("取消选择", "Deselect")
                    } else {
                        crate::lang::t("选择截图", "Select")
                    },
                    SelectFrames(Selection::Frame(i)),
                );
                add(
                    crate::lang::t("删除此截图…", "Delete screenshot…"),
                    Open(Panel::Confirm(Confirm::DeleteFrame(i))).when(self.export.is_none()),
                );
            }
            _ => {}
        }
        items
    }
}
impl Studio<'_> {
    pub(super) fn menu(&mut self, menu: Popup, anchor: Rect) {
        let mut items = self.a.menu_items(menu);
        if items.is_empty() {
            items.push((
                crate::lang::t("暂无可选项目", "Nothing available").into(),
                Action::None,
                false,
            ))
        }
        let w = items
            .iter()
            .take(100)
            .map(|e| self.d.measure(&e.0, font(13), 450.).0 + 54.)
            .fold(142., f32::max)
            .max(anchor.w.min(220.))
            .min(480.);
        let height = items.len() as f32 * 30. + 10.;
        let below = self.all.bottom() - anchor.bottom() - 15.;
        let above = anchor.y - 15.;
        let h = height.min(405.).min(below.max(above));
        let x = anchor.x.min(self.all.end() - w - 10.).max(10.);
        let y = if h <= below {
            anchor.bottom() + 5.
        } else {
            anchor.y - h - 5.
        };
        let r = rect(x, y, w, h);
        self.card(r, 12.);
        let area = r.inset(4., 5.);
        self.scroll(area, Zone::Menu, height - 10., |u, start| {
            for (i, (s, action, on)) in items.into_iter().enumerate() {
                let row = rect(area.x, start + i as f32 * 30., area.w, 30.);
                if !area.intersection(row).visible() {
                    continue;
                }
                let enabled = action != Action::None;
                let selected = enabled && u.hot(row);
                if selected {
                    u.d.fill(row, 7., u.p.primary);
                }
                let c = if selected {
                    u.p.on_primary
                } else if !enabled {
                    u.p.muted
                } else if s.starts_with(crate::lang::t("删除", "Delete"))
                    || s.starts_with(crate::lang::t("移除", "Remove"))
                {
                    u.p.remove
                } else {
                    u.p.text
                };
                if on {
                    u.d.icon(row.at(3., 0., 20., row.h), Icon::Check, 13., c)
                }
                u.d.text(row.at(24., 0., row.w - 34., row.h), &s, font(13), c);
                u.hit(row, &s, action);
            }
        })
    }
}
