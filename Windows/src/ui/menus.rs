use super::*;
use capture::interval;
pub(super) const CATEGORIES: [&str; 7] = [
    "全部事件",
    "文件版本",
    "截图",
    "资料",
    "AI 活动与说明",
    "记录缺口",
    "会话",
];
pub(super) const MASKS: [&str; 5] = ["无遮挡", "顶部 12%", "右侧 25%", "底部 15%", "自定义区域"];
pub(super) const METHODS: [&str; 3] = ["跟随项目", "仅索引", "保存版本"];
pub(super) const GRID: [&str; 3] = ["2 × 2", "2 × 3", "3 × 3"];
pub(super) const RESOLUTION: [&str; 2] = ["1080p (1920px)", "720p (1280px)"];
pub(super) const LANG: [&str; 2] = ["中文", "English"];
pub(super) const SPEED: [&str; 4] = ["0.5 秒", "1.0 秒", "1.5 秒", "2.0 秒"];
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
                    "自定义…",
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
                        if app.is_empty() { "无" } else { app },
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
                            if v.pinned { "已固定 · " } else { "" },
                            self.version_label(v.id)
                        ),
                        i,
                        v.id == self.library.version,
                    );
                }
            }
            Pick::Current | Pick::Base => {
                if pick == Pick::Base {
                    add("上一版", 0, f.base < 0);
                    add("显示全部正文", 1, f.base == 0)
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
                    Pick::Category => (&CATEGORIES, self.timeline.filter),
                    Pick::Mask => (&MASKS, f.options.preset),
                    Pick::FileMode => (&METHODS, self.file_mode()),
                    Pick::Resolution => (&RESOLUTION, f.resolution),
                    Pick::Duration => (&SPEED, f.duration),
                    Pick::Grid => (&GRID, f.grid),
                    Pick::Language => (&LANG, f.language),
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
                add("重命名…", Open(Panel::Rename(i)).when(idle));
                add(
                    if archived { "取消归档" } else { "归档" },
                    Archive(i).when(idle),
                );
                add(
                    "删除项目…",
                    Open(Panel::Confirm(Confirm::DeleteProject(i))).when(idle),
                );
            }
            Popup::Screenshots => {
                if let Some(p) = self.project() {
                    let count = p.selected_count();
                    let excluded = p.frames.len() - count;
                    add("全选", SelectFrames(Selection::All).when(excluded > 0));
                    add("全不选", SelectFrames(Selection::None).when(count > 0));
                    add("反选", SelectFrames(Selection::Invert));
                    if excluded > 0 {
                        add(
                            &format!("删除未选 ({excluded})…"),
                            Open(Panel::Confirm(Confirm::DeleteExcluded)),
                        );
                    }
                }
            }
            Popup::More => {
                add("管理存储空间…", Open(Panel::Storage).when(ready));
                add("重命名…", Open(Panel::Rename(self.selected)).when(idle));
                add("校验版本完整性", Run("verify", String::new()).when(ready));
                add("打开项目文件夹", Folder);
            }
            Popup::Folder => {
                add("关联本地文件夹…", Bind.when(idle));
                add(
                    "使用托管文件夹",
                    Open(Panel::Confirm(Confirm::Managed)).when(idle && !h.managed),
                );
                if !h.root.is_empty() {
                    if h.managed {
                        add(
                            "添加文件…",
                            AddFiles {
                                managed: true,
                                folder: false,
                            }
                            .when(ready),
                        );
                        add(
                            "添加文件夹…",
                            AddFiles {
                                managed: true,
                                folder: true,
                            }
                            .when(ready),
                        );
                    }
                    add("在资源管理器中打开", Reveal(usize::MAX));
                    add("记录范围与容量…", Open(Panel::Policy).when(ready));
                    add(
                        "解除关联…",
                        Open(Panel::Confirm(Confirm::Unbind)).when(idle),
                    );
                }
                add("管理存储空间…", Open(Panel::Storage).when(ready))
            }
            Popup::Version(id) => {
                if let Some(v) = self.history.entry(id) {
                    add("对比任意两版…", Compare(id));
                    add("恢复为副本…", Restore(id).when(ready));
                    add(
                        if v.pinned {
                            "取消固定"
                        } else {
                            "固定此版本"
                        },
                        Run(if v.pinned { "unpin" } else { "pin" }, id.to_string()).when(ready),
                    );
                    add("加入资料库", Run("collect", id.to_string()).when(ready));
                    add("在时间线中显示", Jump(id));
                }
            }
            Popup::File(i) => {
                if let Some(item) = h.files.get(i) {
                    add("在时间线中显示", Jump(item.latest));
                    add("在资源管理器中显示", Reveal(i));
                }
            }
            Popup::Source(id) => {
                if let Some(e) = self.history.entry(id) {
                    add("编辑引用…", Open(Panel::Citation(id)).when(ready));
                    add("在时间线中显示", Jump(id));
                    if !e.hash.is_empty() {
                        add("另存副本…", Restore(id).when(ready));
                        if e.name.to_lowercase().ends_with(".pdf") {
                            add("重新索引 PDF", IndexPdf(id).when(ready))
                        }
                    }
                    add(
                        "移除资料…",
                        Open(Panel::Confirm(Confirm::Remove(id))).when(ready),
                    );
                }
            }
            Popup::Add => {
                add(
                    "添加文件…",
                    AddFiles {
                        managed: false,
                        folder: false,
                    }
                    .when(ready),
                );
                add(
                    "添加文件夹…",
                    AddFiles {
                        managed: false,
                        folder: true,
                    }
                    .when(ready),
                );
                add("添加网页链接…", Open(Panel::Note(Prompt::Link)).when(ready))
            }
            Popup::Frame(i) => {
                add("查看大图", Open(Panel::Frame(i)));
                add(
                    if self.projects[self.selected].frames[i].included {
                        "取消选择"
                    } else {
                        "选择截图"
                    },
                    SelectFrames(Selection::Frame(i)),
                );
                add(
                    "删除此截图…",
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
            items.push(("暂无可选项目".into(), Action::None, false))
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
                } else if s.starts_with("删除") || s.starts_with("移除") {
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
