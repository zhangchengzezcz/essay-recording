use super::*;

impl App {
    pub(super) fn init(&mut self, u: Ui) {
        for (id, items, sel) in [
            (
                ID_CAPTURE_INTERVAL,
                vec!["30 秒", "1 分钟", "2 分钟", "5 分钟", "自定义秒数"],
                1,
            ),
            (ID_VIDEO_RESOLUTION, vec!["1080p", "720p"], 0),
            (
                ID_FRAME_DURATION,
                vec!["0.5 秒/帧", "1 秒/帧", "1.5 秒/帧", "2 秒/帧"],
                1,
            ),
            (ID_PAGE_LAYOUT, vec!["2 × 2", "2 × 3", "3 × 3"], 1),
            (ID_EXPORT_LANGUAGE, vec!["中文", "English"], 0),
        ] {
            for s in items {
                u.add(id, s);
            }
            u.msg(id, CB_SETCURSEL, sel);
        }
        u.msg(ID_SHOW_WATERMARK, BM_SETCHECK, 1);
        self.view = ID_CAPTURE;
        for label in [
            "全部事件",
            "文件版本",
            "截图",
            "资料",
            "会话",
            "AI 声明",
            "记录缺口",
        ] {
            u.add(ID_TIMELINE_FILTER, label);
        }
        u.msg(ID_TIMELINE_FILTER, CB_SETCURSEL, 0);
        self.refresh_displays(u);
        u.msg(ID_DISPLAY_LIST, CB_SETCURSEL, 0);
        if let Ok(entries) = fs::read_dir(root()) {
            for e in entries.flatten() {
                if !e.file_type().is_ok_and(|t| t.is_dir())
                    || e.file_name().to_string_lossy().starts_with('.')
                {
                    continue;
                }
                let Ok(data) = fs::read(e.path().join("project.json")) else {
                    continue;
                };
                if let Ok(mut p) = serde_json::from_slice::<Project>(&data) {
                    if p.dir() == e.path()
                        && p.interval < 4
                        && p.frames.iter().all(Frame::valid_paths)
                    {
                        if p.recover_session() {
                            let _ = p.save();
                        }
                        self.projects.push(p)
                    }
                }
            }
        }
        self.projects.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        self.selected = self.projects.iter().position(|p| !p.archived).unwrap_or(0);
        if self.projects.iter().all(|p| p.archived) {
            self.archived = !self.projects.is_empty();
            self.view = ID_HUB;
        }
        self.list(u);
    }
    pub(super) fn list(&mut self, u: Ui) {
        self.hub_cache.clear();
        self.refresh_sidebar(u);
        self.load(u);
    }
    pub(super) fn refresh_sidebar(&mut self, u: Ui) {
        let top = u.msg(ID_PROJECT_LIST, LB_GETTOPINDEX, 0);
        self.sidebar = self
            .projects
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.archived)
            .map(|(i, _)| i)
            .collect();
        u.msg(ID_PROJECT_LIST, LB_RESETCONTENT, 0);
        for index in &self.sidebar {
            let p = &self.projects[*index];
            u.add(
                ID_PROJECT_LIST,
                &format!(
                    "{}\t{} 张截图    ·    {} 秒",
                    p.title,
                    p.frames.len(),
                    p.seconds
                ),
            );
        }
        self.select_sidebar(u);
        if top > 0 {
            u.msg(ID_PROJECT_LIST, LB_SETTOPINDEX, top as usize);
        }
    }
    fn select_sidebar(&self, u: Ui) {
        let index = self
            .sidebar
            .iter()
            .position(|i| *i == self.selected)
            .unwrap_or(usize::MAX);
        u.msg(ID_PROJECT_LIST, LB_SETCURSEL, index);
    }
    pub(super) fn load(&mut self, u: Ui) {
        self.cancel_capture();
        self.privacy.input = false;
        self.privacy.apps = false;
        if let Some(p) = self.projects.get(self.selected) {
            u.set(ID_PROJECT_HEADING, &p.title);
            u.msg(
                ID_CAPTURE_INTERVAL,
                CB_SETCURSEL,
                if p.custom_seconds.is_some() {
                    4
                } else {
                    p.interval
                },
            );
            u.set(ID_CUSTOM, &p.interval_seconds().to_string());
        } else {
            u.set(ID_PROJECT_HEADING, "创建第一个项目");
        }
        self.load_history(u);
        self.frames(u, 0);
    }
    pub(super) fn frames(&mut self, u: Ui, i: usize) {
        u.msg(ID_FRAME_LIST, LB_RESETCONTENT, 0);
        if let Some(p) = self.projects.get(self.selected) {
            for (j, f) in p.frames.iter().enumerate() {
                u.add(
                    ID_FRAME_LIST,
                    &format!(
                        "{}  {:03}   {}",
                        if f.included { "✓" } else { "–" },
                        j + 1,
                        navigation::display_time(&f.time)
                            .split_whitespace()
                            .last()
                            .unwrap_or("")
                    ),
                );
            }
            u.msg(
                ID_FRAME_LIST,
                LB_SETCURSEL,
                i.min(p.frames.len().saturating_sub(1)),
            );
        }
        self.refresh_rows(u);
        self.note(u);
        self.status(u);
    }
    pub(super) fn note(&self, u: Ui) {
        u.set(
            ID_FRAME_NOTE,
            self.projects
                .get(self.selected)
                .and_then(|p| p.frames.get(u.frame()))
                .map_or("", |f| &f.note),
        );
        u.redraw();
    }
    pub(super) fn status(&self, u: Ui) {
        self.layout(u);
        self.update_metrics(u);
    }
    pub(super) fn update_metrics(&self, u: Ui) {
        let Some(p) = self.projects.get(self.selected) else {
            u.set(ID_RECORDING_STATUS, "点击左侧新建项目");
            u.set(ID_INPUT_SUMMARY, "");
            return;
        };
        let state = if self.paused {
            "已暂停".into()
        } else if self.running && self.files_only {
            "仅记录文件".into()
        } else if self.running {
            format!(
                "录制中 · {} 秒后截图",
                self.next
                    .unwrap_or_else(Instant::now)
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    + 1
            )
        } else {
            "已停止".into()
        };
        u.set(
            ID_RECORDING_STATUS,
            &format!(
                "{}   {:02}:{:02}:{:02}",
                state,
                p.seconds / 3600,
                p.seconds / 60 % 60,
                p.seconds % 60
            ),
        );
        u.set(
            ID_INPUT_SUMMARY,
            &format!(
                "已选 {} / {} 帧     键盘 {} 次     点击 {} 次     滚动 {} 次     鼠标移动 {} px",
                p.frames.iter().filter(|f| f.included).count(),
                p.frames.len(),
                p.counts[0],
                p.counts[1],
                p.counts[2],
                p.counts[3]
            ),
        );
    }
    pub(super) fn save(&mut self, u: Ui) {
        if let Some(p) = self.projects.get_mut(self.selected) {
            p.updated_at = Some(now());
            if let Err(e) = p.save() {
                u.set(ID_EXPORT_STATUS, &format!("保存失败 {e}"));
            }
        }
    }
    pub(super) fn command(&mut self, u: Ui, id: i32, code: u32) {
        if self.history.archiving()
            && matches!(
                id,
                ID_START_RECORDING
                    | ID_FILE_RECORD
                    | ID_CAPTURE_NOW
                    | ID_TOGGLE_FRAME
                    | ID_SELECT_ALL_FRAMES
                    | ID_NONE
                    | ID_INVERT
                    | ID_DELETE_FRAME
                    | ID_SAVE_NOTE
                    | ID_CAPTURE_INTERVAL
                    | ID_CUSTOM
                    | ID_PACKAGE
                    | ID_STORAGE
            )
        {
            if id == ID_CAPTURE_INTERVAL || id == ID_CUSTOM {
                if let Some(p) = self.projects.get(self.selected) {
                    u.msg(
                        ID_CAPTURE_INTERVAL,
                        CB_SETCURSEL,
                        if p.custom_seconds.is_some() {
                            4
                        } else {
                            p.interval
                        },
                    );
                    u.set(ID_CUSTOM, &p.interval_seconds().to_string());
                }
            }
            u.set(ID_EXPORT_STATUS, "归档完成后可以继续编辑项目。");
            return;
        }
        if id == ID_PROJECT_LIST && code == 1 && self.running {
            let index = u.msg(ID_PROJECT_LIST, LB_GETCURSEL, 0) as usize;
            if self.sidebar.get(index) == Some(&self.selected) {
                self.navigate(u, ID_CAPTURE);
                return;
            }
        }
        if id == ID_GET_STARTED {
            let action = if self.projects.is_empty() || self.view == ID_HUB {
                ID_CREATE_PROJECT
            } else if self.view == ID_WORKSPACE {
                ID_BIND
            } else if self.view == ID_RESEARCH {
                ID_REFERENCE
            } else if self.running {
                ID_CAPTURE_NOW
            } else {
                ID_START_RECORDING
            };
            self.command(u, action, BN_CLICKED);
            return;
        }
        if id == ID_PROJECT_ACTIONS {
            let Some(p) = self.projects.get(self.selected) else {
                return;
            };
            let selected = dialogs::menu(
                u,
                id,
                &[
                    "打开项目文件夹",
                    "管理存储空间…",
                    "重命名…",
                    if p.archived {
                        "取消归档"
                    } else {
                        "归档项目"
                    },
                    "删除项目…",
                ],
            );
            let target = match selected {
                1 => ID_OPEN_FOLDER,
                2 => ID_STORAGE,
                3 => ID_RENAME_PROJECT,
                4 => ID_ARCHIVE,
                5 => ID_DELETE_PROJECT,
                _ => return,
            };
            self.command(u, target, BN_CLICKED);
            return;
        }
        if self.history.job.is_some()
            && matches!(
                id,
                ID_DELETE_PROJECT
                    | ID_RENAME_PROJECT
                    | ID_ARCHIVE
                    | ID_CREATE_PROJECT
                    | ID_PROJECT_LIST
                    | ID_OVERVIEW
            )
        {
            self.select_sidebar(u);
            u.set(ID_EXPORT_STATUS, "正在处理工作空间，请稍候。");
            return;
        }
        if id == ID_PRIVACY {
            self.edit_privacy(u);
            return;
        }
        if id == ID_DISPLAY_LIST && code == 1 {
            self.cancel_capture();
            return;
        }
        if id == ID_PROFILE {
            appearance::edit(u, &mut self.author, false);
            return;
        }
        if id == ID_STORAGE {
            if let Some(p) = self
                .projects
                .get(self.selected)
                .filter(|_| self.history.job.is_none())
            {
                dialogs::storage(u, &p.dir(), self.running);
                self.load_history(u);
            }
            return;
        }
        if id == ID_IMPORT {
            if !self.running && self.history.job.is_none() && self.job.is_none() {
                self.import_project(u);
            } else {
                u.set(ID_EXPORT_STATUS, "请先停止录制并等待后台操作完成。")
            }
            return;
        }
        match id {
            ID_HUB | ID_ARCHIVES | ID_CAPTURE | ID_TIMELINE | ID_EXPORT | ID_WORKSPACE
            | ID_RESEARCH => {
                self.archived = id == ID_ARCHIVES;
                self.navigate(u, if self.archived { ID_HUB } else { id });
                u.set(
                    ID_EXPORT_STATUS,
                    match id {
                        ID_WORKSPACE => "选择文件查看历史版本，录制时自动检查变动。",
                        ID_RESEARCH => "添加文件或链接，在资料详情中整理笔记、引用和关联。",
                        ID_HUB | ID_ARCHIVES => "搜索项目，双击打开。",
                        ID_TIMELINE => "双击事件查看版本、截图、资料或声明。",
                        ID_EXPORT => "导出文件将保存到当前项目文件夹。",
                        _ => "",
                    },
                );
                return;
            }
            ID_FILTER_SCOPE => {
                self.filter_session(u);
                return;
            }
            ID_TIMELINE_FILTER if code == 1 => {
                self.history.limit = 200;
                self.refresh_rows(u);
                return;
            }
            ID_FIND if code == EN_CHANGE => {
                self.history.limit = 200;
                self.refresh_rows(u);
                return;
            }
            ID_OVERVIEW | ID_ACTIVITY if code == LBN_DBLCLK => {
                let row = u.msg(id, LB_GETCURSEL, 0) as usize;
                self.open_row(u, row);
                return;
            }
            _ => {}
        }
        if (id == ID_PROJECT_LIST || id == ID_FRAME_LIST || id == ID_CAPTURE_INTERVAL) && code != 1
        {
            return;
        }
        if self.running
            && matches!(
                id,
                ID_CREATE_PROJECT
                    | ID_DELETE_PROJECT
                    | ID_RENAME_PROJECT
                    | ID_ARCHIVE
                    | ID_PROJECT_LIST
            )
        {
            self.select_sidebar(u);
            u.set(ID_EXPORT_STATUS, "请先停止录制再切换项目。");
            return;
        }
        if self.job.is_some()
            && matches!(
                id,
                ID_DELETE_PROJECT
                    | ID_DELETE_FRAME
                    | ID_EXPORT_VIDEO
                    | ID_EXPORT_PDF
                    | ID_EXPORT_PNG
            )
        {
            u.set(ID_EXPORT_STATUS, "正在导出，请稍候。");
            return;
        }
        if id == ID_CREATE_PROJECT {
            let Some(title) = dialogs::project_name(u, "") else {
                return;
            };
            let p = Project {
                id: stamp(),
                created_at: Some(now()),
                title,
                interval: u.index(ID_CAPTURE_INTERVAL).min(3),
                custom_seconds: (u.index(ID_CAPTURE_INTERVAL) == 4)
                    .then(|| u.text(ID_CUSTOM).parse().unwrap_or(60u64).clamp(5, 3600)),
                ..Default::default()
            };
            if let Err(e) = p.save() {
                u.error(&e.to_string());
                return;
            }
            self.navigate(u, ID_CAPTURE);
            self.projects.insert(0, p);
            self.selected = 0;
            self.list(u);
            return;
        }
        if id == ID_CAPTURE_INTERVAL {
            self.layout(u);
            if u.index(ID_CAPTURE_INTERVAL) == 4 {
                u.set(ID_EXPORT_STATUS, "请输入 5 至 3600 秒，离开输入框后应用。");
                if u.text(ID_CUSTOM).is_empty() {
                    u.set(ID_CUSTOM, "60");
                }
            }
        }
        if id == ID_CUSTOM
            && code == EN_KILLFOCUS
            && !u
                .text(ID_CUSTOM)
                .parse::<u64>()
                .is_ok_and(|v| (5..=3600).contains(&v))
        {
            let prior = self
                .projects
                .get(self.selected)
                .map_or(60, Project::interval_seconds);
            u.set(ID_CUSTOM, &prior.to_string());
            u.set(ID_EXPORT_STATUS, "间隔必须为 5 至 3600 秒，已保留原设置。");
            return;
        }
        if self.projects.is_empty() {
            return;
        }
        let f = u.frame();
        let p = &mut self.projects[self.selected];
        match id {
            ID_LIBRARY..=ID_COMMENT
            | ID_QUERY
            | ID_SEARCH
            | ID_CITATION
            | ID_VERSIONS
            | ID_RESOURCES
            | ID_HISTORY_MORE
            | ID_SETTINGS => self.history_command(u, id, code),
            ID_ARCHIVE => {
                p.archived = !p.archived;
                let kind = if p.archived {
                    "project.archived"
                } else {
                    "project.restored"
                };
                self.event(u, kind, "");
                self.archived = self.projects[self.selected].archived;
                self.list(u);
                if self.archived {
                    self.navigate(u, ID_HUB);
                }
            }
            ID_RENAME_PROJECT => {
                let Some(title) = dialogs::project_name(u, &p.title) else {
                    return;
                };
                p.title = title;
                self.save(u);
                self.list(u);
            }
            ID_DELETE_PROJECT => {
                let folder = p.dir().join("Managed");
                if folder.exists() && !fs::read_dir(&folder).is_ok_and(|mut f| f.next().is_none()) {
                    u.error("请先移出托管文件，再删除项目。");
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(folder)
                        .spawn();
                    return;
                }
                if u.confirm("永久删除项目及其截图、版本、资料和导出文件？") {
                    if let Err(e) = fs::remove_dir_all(p.dir()) {
                        u.error(&e.to_string());
                        return;
                    }
                    self.projects.remove(self.selected);
                    self.selected = self.projects.iter().position(|p| !p.archived).unwrap_or(0);
                    self.archived =
                        !self.projects.is_empty() && self.projects.iter().all(|p| p.archived);
                    self.list(u);
                    self.navigate(u, ID_HUB);
                }
            }
            ID_PROJECT_LIST => {
                let i = u.msg(ID_PROJECT_LIST, LB_GETCURSEL, 0) as usize;
                if let Some(&project) = self.sidebar.get(i) {
                    self.selected = project;
                    self.load(u);
                    self.navigate(u, ID_CAPTURE);
                }
            }
            ID_CAPTURE_INTERVAL | ID_CUSTOM
                if id == ID_CAPTURE_INTERVAL
                    || (code == EN_KILLFOCUS && u.index(ID_CAPTURE_INTERVAL) == 4) =>
            {
                let index = u.index(ID_CAPTURE_INTERVAL);
                if index == 4 {
                    let seconds = u
                        .text(ID_CUSTOM)
                        .parse::<u64>()
                        .unwrap_or(60)
                        .clamp(5, 3600);
                    p.custom_seconds = Some(seconds);
                    u.msg(ID_CAPTURE_INTERVAL, CB_SETCURSEL, 4);
                } else {
                    p.interval = index.min(3);
                    p.custom_seconds = None;
                }
                u.set(ID_CUSTOM, &p.interval_seconds().to_string());
                self.next = Some(Instant::now() + Duration::from_secs(p.interval_seconds()));
                self.save(u);
            }
            ID_OPEN_FOLDER => {
                let _ = std::process::Command::new("explorer.exe")
                    .arg(p.dir())
                    .spawn();
            }
            ID_FILE_RECORD
                if !self.running && !p.archived && !self.history.state.root.is_empty() =>
            {
                if !Path::new(&self.history.state.root).is_dir() {
                    u.error("工作空间离线，请重新关联。");
                    return;
                }
                self.capture_worker.invalidate();
                self.history.next = None;
                self.files_only = true;
                self.running = true;
                self.paused = false;
                self.track_input = false;
                self.session = Some(stamp());
                self.last = Some(Instant::now());
                self.event(u, "session.started", "仅记录文件");
                self.history_tick(u);
                self.status(u);
            }
            ID_START_RECORDING | ID_PAUSE_RECORDING
                if (id == ID_START_RECORDING && !self.running)
                    || (id == ID_PAUSE_RECORDING && self.paused) =>
            {
                if p.archived {
                    return;
                }
                if !self.files_only && u.msg(ID_DISPLAY_LIST, CB_GETCURSEL, 0) < 0 {
                    u.error("未找到显示器");
                    return;
                }
                self.running = true;
                self.paused = false;
                self.last = Some(Instant::now());
                self.capture_worker.invalidate();
                self.history.next = None;
                self.track_input = !self.files_only && self.privacy.input;
                unsafe {
                    if self.track_input {
                        telemetry(1, null_mut())
                    }
                };
                u.set(ID_PAUSE_RECORDING, "暂停");
                if id == ID_START_RECORDING {
                    self.session = Some(stamp());
                    self.event(u, "session.started", "");
                    self.capture(u, false);
                    self.status(u);
                } else {
                    self.next = Some(Instant::now() + Duration::from_secs(p.interval_seconds()));
                    self.event(u, "session.resumed", "");
                    if !self.files_only {
                        self.capture(u, false);
                    }
                    self.status(u);
                }
            }
            ID_PAUSE_RECORDING if self.running => self.pause(u, ""),
            ID_STOP_RECORDING => self.stop(u),
            ID_CAPTURE_NOW if !p.archived && !self.paused && !self.files_only => {
                self.capture(u, false)
            }
            ID_FRAME_LIST => self.note(u),
            ID_TOGGLE_FRAME | ID_NONE | ID_INVERT | ID_SELECT_ALL_FRAMES | ID_DELETE_FRAME
            | ID_SAVE_NOTE
                if f < p.frames.len() =>
            {
                match id {
                    ID_TOGGLE_FRAME => p.frames[f].included = !p.frames[f].included,
                    ID_NONE => p.frames.iter_mut().for_each(|x| x.included = false),
                    ID_INVERT => p.frames.iter_mut().for_each(|x| x.included = !x.included),
                    ID_SELECT_ALL_FRAMES => p.frames.iter_mut().for_each(|x| x.included = true),
                    ID_DELETE_FRAME => {
                        if !u.confirm("永久删除这张截图？") {
                            return;
                        }
                        if let Err(e) = p.delete_frame(f) {
                            u.error(&e.to_string());
                        }
                        self.refresh_sidebar(u);
                        self.frames(u, f);
                        return;
                    }
                    _ => p.frames[f].note = u.text(ID_FRAME_NOTE),
                }
                self.save(u);
                self.frames(u, f);
            }
            ID_EXPORT_VIDEO | ID_EXPORT_PDF | ID_EXPORT_PNG => {
                if !p.frames.iter().any(|x| x.included) {
                    u.error("请先选择截图。");
                    return;
                }
                let project = p.clone();
                let options = (
                    u.index(ID_VIDEO_RESOLUTION),
                    u.index(ID_FRAME_DURATION),
                    u.check(ID_SHOW_WATERMARK),
                    u.index(ID_PAGE_LAYOUT),
                    u.index(ID_EXPORT_LANGUAGE) == 0,
                );
                u.set(ID_EXPORT_STATUS, "正在导出…");
                self.job = Some(std::thread::spawn(move || {
                    export::run(project, id, options)
                }));
            }
            _ => {}
        }
    }
}
