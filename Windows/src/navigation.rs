use super::*;
#[derive(Default)]
pub(super) struct HubSummary {
    frames: usize,
    images: i64,
    versions: i64,
    bytes: i64,
    recent: String,
}
impl HubSummary {
    fn load(p: &Project, selected: bool) -> Self {
        let dir = p.dir();
        let mut unique = std::collections::HashSet::new();
        let images = p
            .frames
            .iter()
            .flat_map(|f| std::iter::once(&f.file).chain(f.preview.iter()))
            .filter(|name| unique.insert(*name))
            .filter_map(|name| fs::symlink_metadata(dir.join(name)).ok())
            .filter(|info| info.is_file())
            .map(|info| info.len() as i64)
            .sum();
        let mut summary = Self {
            frames: p.frames.len(),
            images,
            ..Default::default()
        };
        if !selected && dir.join("history.sqlite").is_file() {
            if let Ok(state) = essay_history::run(&dir, "summary", "") {
                summary.update(&state);
            }
        }
        summary
    }
    fn update(&mut self, state: &essay_history::State) {
        self.versions = state.usage.versions;
        self.bytes = state.bytes;
        self.recent = state
            .files
            .first()
            .map(|f| f.name.clone())
            .unwrap_or_default();
    }
}

#[derive(Clone, Copy)]
pub(super) enum Target {
    Project(usize),
    Frame(usize),
    Entry(i64),
    Event(usize),
    Removed,
    More,
}

impl App {
    pub(super) fn refresh_displays(&mut self, u: Ui) {
        self.displays.clear();
        u.msg(ID_DISPLAY_LIST, CB_RESETCONTENT, 0);
        unsafe {
            for i in 0..32 {
                let id = monitor(i, false);
                if id.is_null() {
                    break;
                }
                self.displays.push(read(id));
                u.add(
                    ID_DISPLAY_LIST,
                    &format!("{} · {}", i + 1, read(monitor(i, true))),
                );
            }
            if self.displays.len() > 1 {
                self.displays.push("*".into());
                u.add(ID_DISPLAY_LIST, "所有屏幕");
            }
            for i in 0..128 {
                let id = window_option(i, false);
                if id.is_null() {
                    break;
                }
                self.displays.push(read(id));
                u.add(
                    ID_DISPLAY_LIST,
                    &format!("窗口 · {}", read(window_option(i, true))),
                );
            }
        }
    }

    pub(super) fn event(&mut self, u: Ui, kind: &str, detail: &str) {
        if let Some(p) = self.projects.get_mut(self.selected) {
            p.events.push(ProjectEvent {
                id: stamp(),
                time: now(),
                kind: kind.into(),
                detail: detail.into(),
                session: self.session.clone(),
            });
            self.save(u);
            self.refresh_rows(u);
        }
    }

    pub(super) fn navigate(&mut self, u: Ui, view: i32) {
        if view == ID_HUB && self.view != ID_HUB {
            self.hub_cache.clear();
        }
        if self.view != view {
            self.history.query.clear();
            self.history.search = None;
            self.history.session_filter.clear();
            self.history.resource_filter.clear();
            self.history.limit = 200;
            self.history.versions.clear();
            self.history.version_id = 0;
            u.msg(ID_VERSIONS, CB_RESETCONTENT, 0);
            u.set(ID_QUERY, "");
            u.msg(ID_TIMELINE_FILTER, CB_SETCURSEL, 0);
        }
        self.view = view;
        for id in appearance::TABS
            .into_iter()
            .chain([ID_HUB, ID_ARCHIVES, ID_EXPORT])
        {
            dialogs::redraw(u, id);
        }
        self.update_library(u);
        u.set(ID_FIND, "");
        self.refresh_rows(u);
        self.status(u);
    }

    pub(super) fn layout(&self, u: Ui) {
        let show = |id, visible| unsafe {
            ShowWindow(
                GetDlgItem(u.0, id),
                if visible { SW_SHOWNA } else { SW_HIDE },
            );
        };
        unsafe { lock_scope(u.0, self.running && !self.paused) }
        let project = self.projects.get(self.selected);
        let has_frames = project.is_some_and(|p| !p.frames.is_empty());
        let hub = self.view == ID_HUB;
        unsafe { set_hub_layout(u.0, hub, self.running) }
        show(ID_RECORDING_STATUS, !hub || self.running);
        let capture = self.view == ID_CAPTURE && has_frames;
        let show_sections = project.is_some() && !hub;
        show(ID_SECTIONS_LABEL, show_sections);
        for id in appearance::TABS {
            show(id, show_sections);
        }
        for id in [ID_DISPLAY_LIST, ID_CAPTURE_INTERVAL, ID_PRIVACY, ID_PROJECT_ACTIONS] {
            show(id, !hub && project.is_some());
        }
        u.set(
            ID_PROJECT_HEADING,
            if hub {
                if self.archived {
                    "已归档"
                } else {
                    "所有项目"
                }
            } else {
                project.map_or("新建项目", |p| p.title.as_str())
            },
        );
        let empty = if hub && self.rows.is_empty() {
            Some((
                if self.archived {
                    "还没有已归档的项目"
                } else if u.text(ID_FIND).is_empty() {
                    "开始记录你的创作"
                } else {
                    "没有匹配的项目"
                },
                "在 Word、Pages 或 WPS 中继续写作。\r\n从一个项目开始，随时回看截图和文件的变化。",
                "新建项目",
            ))
        } else if self.view == ID_CAPTURE && !has_frames {
            Some((
                "还没有截图",
                if self.files_only {
                    "仅记录文件期间不会获取屏幕画面。"
                } else {
                    "选择屏幕或窗口，检查录制选项后开始。\r\n也可以在工作空间中仅记录文件。"
                },
                "",
            ))
        } else if self.view == ID_WORKSPACE
            && self.history.state.root.is_empty()
            && self.history.state.usage.versions == 0
        {
            Some((
                "从写作文件夹开始",
                "关联本地文件夹，在这里查看保存的变化。\r\n原件留在原处，也可以选择独立托管。",
                "关联文件夹…",
            ))
        } else if self.view == ID_RESEARCH && self.history.state.sources.is_empty() {
            Some((
                "整理参考资料",
                "在这里保存文件、链接、引用和笔记。",
                "添加文件…",
            ))
        } else if self.view == ID_TIMELINE && self.rows.is_empty() {
            Some((
                "还没有匹配的记录",
                "截图、会话和文档保存记录将按时间显示。",
                "",
            ))
        } else {
            None
        };
        show(ID_EMPTY_TITLE, empty.is_some());
        show(ID_EMPTY_BODY, empty.is_some());
        show(
            ID_GET_STARTED,
            empty.is_some_and(|(_, _, s)| !s.is_empty()) && !self.running,
        );
        if let Some((title, text, button)) = empty {
            u.set(ID_EMPTY_TITLE, title);
            u.set(ID_EMPTY_BODY, text);
            u.set(ID_GET_STARTED, button);
        }
        let available = self
            .projects
            .get(self.selected)
            .is_some_and(|p| !p.archived);
        let workspace = self.view == ID_WORKSPACE;
        let research = self.view == ID_RESEARCH;
        for id in [ID_BIND, ID_MANAGED, ID_SETTINGS, ID_REFRESH, ID_FILE_RECORD] {
            show(id, workspace);
        }
        for id in [ID_REFERENCE, ID_LINK, ID_COMMENT, ID_CITATION] {
            show(id, research);
        }
        for id in [
            ID_LIBRARY,
            ID_VERSIONS,
            ID_LIBRARY_INFO,
            ID_RESOURCES,
            ID_HISTORY_MORE,
            ID_QUERY,
            ID_SEARCH,
            ID_DETAIL,
            ID_COPY,
            ID_HISTORY_TEXT,
            ID_DECLARATION,
        ] {
            show(
                id,
                (workspace || research)
                    && (empty.is_none() || matches!(id, ID_LIBRARY_INFO | ID_DECLARATION)),
            );
        }
        for id in [ID_REPORT, ID_PACKAGE, ID_VERIFY, ID_STORAGE] {
            show(id, self.view == ID_EXPORT);
        }
        show(ID_INPUT_SUMMARY, capture);
        show(ID_TIMELINE_FILTER, self.view == ID_TIMELINE);
        show(ID_FILTER_SCOPE, self.view == ID_TIMELINE);
        dialogs::enable(
            u,
            ID_SETTINGS,
            !self.running && available && !self.history.state.root.is_empty(),
        );
        dialogs::enable(u, ID_REFRESH, !self.history.state.root.is_empty());
        for id in [
            ID_REPORT,
            ID_PACKAGE,
            ID_VERIFY,
            ID_STORAGE,
            ID_PROJECT_ACTIONS,
            ID_REFERENCE,
            ID_LINK,
            ID_DECLARATION,
        ] {
            dialogs::enable(u, id, self.selected < self.projects.len());
        }
        dialogs::enable(
            u,
            ID_PRIVACY,
            (!self.running || self.paused) && !self.files_only,
        );
        dialogs::enable(
            u,
            ID_FILE_RECORD,
            !self.running && available && !self.history.state.root.is_empty(),
        );
        dialogs::enable(u, ID_BIND, !self.running && available);
        dialogs::enable(u, ID_MANAGED, !self.running && available);
        show(ID_CUSTOM, !hub && u.index(ID_CAPTURE_INTERVAL) == 4);
        show(ID_START_RECORDING, !hub && !self.running && available);
        show(ID_STOP_RECORDING, self.running);
        show(ID_PAUSE_RECORDING, self.running);
        show(
            ID_CAPTURE_NOW,
            !hub && !self.paused && available && !self.files_only,
        );
        show(ID_FIND, matches!(self.view, ID_TIMELINE | ID_HUB));
        show(ID_ACTIVITY, self.view == ID_TIMELINE && empty.is_none());
        show(ID_OVERVIEW, hub && empty.is_none());
        for id in [
            ID_FRAME_LIST,
            ID_FRAME_PREVIEW,
            ID_FRAME_NOTE,
            ID_SAVE_NOTE,
            ID_TOGGLE_FRAME,
            ID_DELETE_FRAME,
            ID_SELECT_ALL_FRAMES,
            ID_NONE,
            ID_INVERT,
        ] {
            show(id, capture);
        }
        for id in ID_VIDEO_RESOLUTION..=ID_EXPORT_PNG {
            show(id, self.view == ID_EXPORT);
        }
        show(ID_EXPORT_BOX, self.view == ID_EXPORT);
    }

    pub(super) fn focus_timeline(&mut self, u: Ui, resource: &str) {
        self.navigate(u, ID_TIMELINE);
        self.history.resource_filter = resource.into();
        self.refresh_rows(u);
    }
    pub(super) fn filter_session(&mut self, u: Ui) {
        let Some(p) = self.projects.get(self.selected) else {
            return;
        };
        let mut sessions = vec![(String::new(), "显示全部会话和文件".into())];
        for e in p
            .events
            .iter()
            .rev()
            .filter(|e| e.kind == "session.started")
        {
            if let Some(id) = &e.session {
                sessions.push((
                    id.clone(),
                    format!("{}   {}", display_time(&e.time), e.detail),
                ));
            }
        }
        if let Some(i) = dialogs::choose(
            u,
            "按会话查看",
            &sessions
                .iter()
                .map(|(_, label)| label.clone())
                .collect::<Vec<_>>(),
        ) {
            self.history.session_filter = sessions[i].0.clone();
            self.history.resource_filter.clear();
            self.history.limit = 200;
            self.refresh_rows(u);
        }
    }
    pub(super) fn open_row(&mut self, u: Ui, row: usize) {
        let Some(target) = self.rows.get(row).copied() else {
            return;
        };
        match target {
            Target::Project(i) => {
                if self.running && self.selected == i {
                    self.navigate(u, ID_CAPTURE);
                    return;
                }
                if self.running || self.history.job.is_some() {
                    u.error("请先停止录制并等待后台操作完成。");
                    return;
                }
                self.selected = i;
                self.list(u);
                self.navigate(u, ID_CAPTURE);
            }
            Target::Frame(i) => {
                u.msg(ID_FRAME_LIST, LB_SETCURSEL, i);
                self.note(u);
                self.navigate(u, ID_CAPTURE);
            }
            Target::Entry(id) => self.open_history(u, id),
            Target::Event(i) => {
                let event = &self.projects[self.selected].events[i];
                u.info(&format!(
                    "{}\n{}\n{}",
                    history::label(&event.kind),
                    display_time(&event.time),
                    event.detail
                ));
            }
            Target::Removed => u.info("原截图已删除，仅保留原始记录时间。"),
            Target::More => {
                let first = self.history.limit.max(200);
                self.history.limit = first + 200;
                self.refresh_rows(u);
                u.msg(ID_ACTIVITY, LB_SETTOPINDEX, first);
            }
        }
    }
    pub(super) fn refresh_rows(&mut self, u: Ui) {
        if !matches!(self.view, ID_HUB | ID_TIMELINE) {
            return;
        }
        let query = u.text(ID_FIND).to_lowercase();
        self.rows.clear();
        if self.view == ID_HUB {
            u.msg(ID_OVERVIEW, LB_RESETCONTENT, 0);
            for (i, p) in self
                .projects
                .iter()
                .enumerate()
                .filter(|(_, p)| p.archived == self.archived)
            {
                let summary = self
                    .hub_cache
                    .entry(p.id.clone())
                    .or_insert_with(|| HubSummary::load(p, i == self.selected));
                if summary.frames != p.frames.len() {
                    *summary = HubSummary::load(p, i == self.selected);
                }
                if i == self.selected {
                    summary.update(&self.history.state);
                }
                let recent = &summary.recent;
                let versions = summary.versions;
                let size = summary.images + summary.bytes;
                let badge = if p.archived {
                    "[已归档] "
                } else if i == self.selected && self.running {
                    if self.paused {
                        "[暂停] "
                    } else {
                        "[录制] "
                    }
                } else {
                    ""
                };
                let updated = p
                    .updated_at
                    .as_deref()
                    .map(display_time)
                    .unwrap_or_default();
                let text=format!("{badge}{}     {updated}\t{} 秒    ·    {} 张截图    ·    {versions} 个版本   {}    {}",p.title,p.seconds,p.frames.len(),dialogs::size(size),recent);
                if text.to_lowercase().contains(&query) {
                    u.add(ID_OVERVIEW, &text);
                    self.rows.push(Target::Project(i));
                }
            }
            self.layout(u);
            return;
        }
        let list = ID_ACTIVITY;
        let top = u.msg(list, LB_GETTOPINDEX, 0).max(0) as usize;
        u.msg(list, LB_RESETCONTENT, 0);
        let Some(p) = self.projects.get(self.selected) else {
            return;
        };
        let filter = u.index(ID_TIMELINE_FILTER);
        let h = &self.history;
        u.set(
            ID_FILTER_SCOPE,
            if !h.resource_filter.is_empty() {
                "当前文件…"
            } else if !h.session_filter.is_empty() {
                "选定会话…"
            } else {
                "全部会话…"
            },
        );
        let mut results = Vec::new();
        let mut add = |time: &str,
                       kind: &str,
                       text: String,
                       target: Target,
                       session: &str,
                       resource: &str| {
            if !h.session_filter.is_empty() && h.session_filter != session {
                return;
            }
            if !h.resource_filter.is_empty() && h.resource_filter != resource {
                return;
            }
            let show = match filter {
                1 => kind.starts_with("file.") || kind.starts_with("version."),
                2 => kind.starts_with("capture."),
                3 => kind.starts_with("reference."),
                4 => kind.starts_with("session."),
                5 => kind == "ai.declared",
                6 => {
                    kind.starts_with("coverage.")
                        || matches!(
                            kind,
                            "session.paused"
                                | "session.interrupted"
                                | "capture.failed"
                                | "capture.excluded"
                        )
                }
                _ => true,
            };
            if !show {
                return;
            }
            let time = display_time(time);
            let text = format!("{time}\t{}", text.replace(['\r', '\n'], " "));
            if text.to_lowercase().contains(&query) {
                results.push((time, text, target));
            }
        };
        for (i, f) in p.frames.iter().enumerate().rev() {
            add(
                &f.time,
                "capture.saved",
                format!(
                    "{}    {}",
                    if f.included {
                        "已保存截图"
                    } else {
                        "已排除截图"
                    },
                    f.note
                ),
                Target::Frame(i),
                f.session.as_deref().unwrap_or(""),
                "",
            );
        }
        for t in &p.deleted {
            add(
                t,
                "capture.removed",
                "已删除截图 · 原截图时间".into(),
                Target::Removed,
                "",
                "",
            );
        }
        for (i, e) in p.events.iter().enumerate().rev() {
            add(
                &e.time,
                &e.kind,
                format!("{}    {}", history::label(&e.kind), e.detail),
                Target::Event(i),
                e.session.as_deref().unwrap_or(""),
                "",
            );
        }
        for e in &h.state.entries {
            add(
                &e.time,
                &e.kind,
                format!(
                    "{}    {}    {}",
                    history::label(&e.kind),
                    e.name,
                    library::detail(e)
                ),
                Target::Entry(e.id),
                &e.session,
                &e.resource,
            );
        }
        results.sort_by(|a, b| b.0.cmp(&a.0));
        let limit = h.limit.max(200);
        let more = results.len().saturating_sub(limit);
        for (_, text, target) in results.into_iter().take(limit) {
            u.add(list, &text);
            self.rows.push(target);
        }
        if more > 0 {
            u.add(list, &format!("更多\t加载更多   ·   剩余 {more} 条"));
            self.rows.push(Target::More);
        }
        u.msg(
            list,
            LB_SETTOPINDEX,
            top.min(self.rows.len().saturating_sub(1)),
        );
        self.layout(u);
    }
}
pub fn display_time(time: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(time)
        .map(|t| {
            t.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| time.into())
}
