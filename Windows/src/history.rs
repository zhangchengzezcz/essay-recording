use super::*;
use essay_history::State;

pub(super) fn label(kind: &str) -> &str {
    if let Some(label) = essay_history::coverage::label(kind, crate::lang::english()) {
        return label;
    }
    match kind {
        "file.added" => crate::lang::t("新增文件", "File added"),
        "file.deleted" => crate::lang::t("移除文件", "File removed"),
        "file.renamed" => crate::lang::t("重命名", "Rename"),
        "file.moved" => crate::lang::t("移动文件", "File moved"),
        "version.saved" => crate::lang::t("保存版本", "Save versions"),
        "version.restoredCopy" => crate::lang::t("已恢复副本", "Copy restored"),
        "reference.added" => crate::lang::t("添加资料", "Add sources"),
        "reference.link" => crate::lang::t("网页资料", "Web source"),
        "reference.note" => crate::lang::t("资料笔记", "Source note"),
        "ai.declared" | "ai.note" => crate::lang::t("AI 使用说明", "AI notes"),
        "ai.visit" => crate::lang::t("AI 工具前台时段", "AI tool in foreground"),
        "ai.gap" => crate::lang::t("网站识别中断", "Website detection interrupted"),
        "ai.resumed" => crate::lang::t("网站识别恢复", "Website detection resumed"),
        "workspace.bound" => crate::lang::t("关联工作空间", "Link workspace"),
        "workspace.unbound" => crate::lang::t("解除关联", "Unlink"),
        "file.modified" => crate::lang::t("更新文件索引", "File index updated"),
        "version.expired" => crate::lang::t("已清理旧版本", "Older versions removed"),
        "storage.cleaned" => crate::lang::t("清理存储空间", "Storage cleanup"),
        "workspace.policy" => crate::lang::t("更新记录范围", "Tracking settings changed"),
        "reference.citation" => crate::lang::t("编辑引用", "Edit citation"),
        "reference.associated" => crate::lang::t("关联文档版本", "Linked document version"),
        "reference.detached" => crate::lang::t("取消版本关联", "Unlinked version"),
        "reference.removed" => crate::lang::t("已移除资料", "Source removed"),
        "reference.annotation" => crate::lang::t("页面批注", "Page annotation"),
        "coverage.gap" => crate::lang::t("记录缺口", "Gaps"),
        "coverage.resumed" => crate::lang::t("已恢复记录", "Recording restored"),
        "session.started" => crate::lang::t("开始录制", "Started recording"),
        "session.ended" => crate::lang::t("停止录制", "Stopped recording"),
        "session.paused" => crate::lang::t("已暂停", "Paused"),
        "session.resumed" => crate::lang::t("继续录制", "Resumed"),
        "session.interrupted" => crate::lang::t("上次会话意外中断", "Previous session interrupted"),
        "project.archived" => crate::lang::t("已归档", "Archived"),
        "project.restored" => crate::lang::t("取消归档", "Restore"),
        "capture.skipped" => crate::lang::t("跳过相似画面", "Similar image skipped"),
        "capture.excluded" => crate::lang::t("隐私保护 · 跳过画面", "Private image skipped"),
        "capture.failed" => crate::lang::t("截图失败", "Capture failed"),
        _ => kind,
    }
}

type Job = JoinHandle<Result<State, String>>;
#[derive(Default)]
pub struct History {
    pub state: State,
    pub next: Option<Instant>,
    pub diff: State,
    pub diff_for: Option<(i64, i64)>,
    diff_job: Option<((i64, i64), Job)>,
    job: Option<Job>,
    operation: &'static str,
    argument: String,
    pub search: Option<(String, Vec<i64>)>,
    pub search_due: Option<Instant>,
    pending: std::collections::VecDeque<(&'static str, String)>,
    pub batch_count: usize,
}
impl History {
    pub fn busy(&self) -> bool {
        self.job.is_some() || !self.pending.is_empty()
    }
    pub fn archiving(&self) -> bool {
        self.operation == "archive" && self.busy()
    }
    pub fn entry(&self, id: i64) -> Option<&essay_history::Entry> {
        self.state.entries.iter().find(|e| e.id == id)
    }
    pub fn source(&self, id: i64) -> Option<&essay_history::Source> {
        self.state.sources.iter().find(|s| s.id == id)
    }
    pub fn versions(&self, resource: &str) -> Vec<&essay_history::Entry> {
        self.state
            .entries
            .iter()
            .filter(|e| library::is_version(e) && e.resource == resource)
            .collect()
    }
    pub fn preview(&self, id: i64, base: i64) -> Option<&State> {
        (self.diff_for == Some((id, base)) && self.diff_job.is_none()).then_some(&self.diff)
    }
}
fn start_diff(dir: PathBuf, (id, base): (i64, i64)) -> Job {
    std::thread::spawn(move || {
        let arg = if base >= 0 {
            format!("{id}\n{base}")
        } else {
            id.to_string()
        };
        essay_history::run(&dir, "diff", &arg).map_err(|e| e.to_string())
    })
}
impl App {
    pub fn request_diff(&mut self, id: i64, base: i64) {
        let key = (id, base);
        if self.history.diff_for == Some(key) {
            return;
        }
        self.history.diff_for = Some(key);
        self.history.diff = State::default();
        self.scroll_to(Zone::Diff, 0.);
        if self.history.diff_job.is_none() {
            if let Some(p) = self.project() {
                self.history.diff_job = Some((key, start_diff(p.dir(), key)));
            }
        }
    }
    pub fn submit(&mut self, op: &'static str, arg: impl Into<String>) {
        let Some(project) = self.project() else {
            return;
        };
        let dir = project.dir();
        let arg = arg.into();
        if self.history.busy() {
            if !matches!(op, "search" | "scan" | "batch") {
                if self.history.archiving() {
                    self.message(crate::lang::t(
                        "请等待归档完成。",
                        "Wait for archiving to finish.",
                    ));
                    return;
                }
                self.history.pending.push_back((op, arg));
            }
            return;
        }
        if op == "archive" {
            if self.running || self.capture_worker.pending() {
                self.fail(crate::lang::t(
                    "请先停止录制并等待截图完成。",
                    "Stop recording and wait for the screenshot to finish.",
                ));
                return;
            }
            self.message(crate::lang::t(
                "正在导出项目归档…",
                "Exporting project archive…",
            ));
        }
        self.history.operation = op;
        self.history.argument = if op == "search" {
            arg.clone()
        } else {
            String::new()
        };
        self.history.job = Some(std::thread::spawn(move || {
            essay_history::run(&dir, if op == "batch" { "scan" } else { op }, &arg)
                .map_err(|e| e.to_string())
        }));
        self.changed();
    }
    pub fn add_batch(&mut self, managed: bool, paths: Vec<PathBuf>) {
        if self.busy() {
            self.fail(crate::lang::t(
                "请等待当前操作完成。",
                "Wait for the current task to finish.",
            ));
            return;
        }
        let Some(p) = self.project() else { return };
        let dir = p.dir();
        self.history.batch_count = paths.len();
        let op = if managed { "add-managed" } else { "reference" };
        self.history.operation = op;
        self.history.job = Some(std::thread::spawn(move || {
            let mut last = None;
            let mut errors = vec![];
            let count = paths.len();
            for path in paths {
                match essay_history::run(&dir, op, &path.to_string_lossy()) {
                    Ok(state) => last = Some(state),
                    Err(e) => errors.push(format!(
                        "{} · {e}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )),
                }
            }
            let Some(mut state) = last else {
                return Err(errors.join("\n"));
            };
            state.message = translated_format!(
                "已添加 {} 个文件。",
                "Files added: {}.",
                count - errors.len()
            );
            if !errors.is_empty() {
                state.message += &translated_format!(
                    "另有 {} 个未添加。{}",
                    " Skipped: {}. {}",
                    errors.len(),
                    errors[0]
                )
            }
            Ok(state)
        }));
        self.message(translated_format!(
            "正在添加 {} 个文件…",
            "Adding {} files…",
            self.history.batch_count
        ));
    }
    fn complete(&mut self, op: &str, state: State) {
        if op == "ai-note" && self.panel() == Some(Panel::Statement) {
            self.close_panel();
            if self.panel() == Some(Panel::Activity) {
                self.ai.page = 1;
                self.scroll_to(Zone::Modal, 0.);
            }
        }
        if op == "search" {
            self.history.search = Some((self.history.argument.clone(), state.hits));
            self.update_selection();
            return;
        }
        let changed = op != "scan"
            || self.history.state.entries.len() != state.entries.len()
            || self.history.state.more != state.more
            || self.history.state.root != state.root;
        if !state.message.is_empty() {
            self.message(state.message.clone())
        }
        if self.history.state.root != state.root {
            self.library = Default::default();
        }
        if matches!(
            op,
            "link" | "reference" | "add-managed" | "connect" | "managed"
        ) {
            self.set(Field::Query, "");
            self.history.search = None;
            self.library = Default::default();
        }
        if matches!(op, "prune" | "remove-reference" | "clear-cache") {
            self.history.diff_for = None;
            self.history.diff = State::default();
        }
        if op == "estimate" && self.panel() == Some(Panel::Storage) {
            if state.usage.expiring > 0 && !state.token.is_empty() {
                self.form.token = state.token.clone();
                self.open_panel(Panel::Confirm(Confirm::Prune));
            } else {
                self.message(crate::lang::t(
                    "当前策略下没有可清理的版本。",
                    "There are no versions to remove with these settings.",
                ))
            }
        }
        let more = state.more
            && matches!(
                op,
                "connect"
                    | "managed"
                    | "open"
                    | "rescan"
                    | "policy"
                    | "file-policy"
                    | "add-managed"
                    | "batch"
            );
        if (self.panel() == Some(Panel::Reader) && matches!(op, "annotation" | "collect"))
            || (op == "associate" && matches!(self.panel(), Some(Panel::Associate(_))))
        {
            self.close_panel();
        }
        if self.panels.contains(&Panel::Report) {
            self.form.report.reconcile(&state);
            if state.saved_note != 0 {
                self.scroll_to(Zone::Report, 0.);
            }
        }
        if self.panels.contains(&Panel::Report)
            && !self.form.report.appendix.is_empty()
            && report::intervals(&self.history.state) != report::intervals(&state)
        {
            let previous = &self.form.report.appendix;
            self.form.report.appendix = report::intervals(&state)
                .into_iter()
                .filter(|(id, _)| previous.iter().any(|(old, _)| id == old))
                .collect();
            self.message(crate::lang::t(
                "活动已更新，请核对新的时段。",
                "Activity changed. Review the updated intervals.",
            ));
        }
        self.history.state = state;
        if changed {
            self.update_selection();
            if self.page.hub() {
                self.refresh_summary()
            }
        }
        if more && self.history.pending.is_empty() {
            self.submit("batch", self.session.clone().unwrap_or_default());
        }
    }
    pub fn history_tick(&mut self) {
        self.editor_tick();
        if self
            .history
            .diff_job
            .as_ref()
            .is_some_and(|(_, j)| j.is_finished())
        {
            let (tag, job) = self.history.diff_job.take().unwrap();
            if Some(tag) == self.history.diff_for {
                self.history.diff = job
                    .join()
                    .unwrap_or_else(|_| {
                        Err(crate::lang::t("对比中断", "Comparison interrupted").into())
                    })
                    .unwrap_or_else(|e| State {
                        preview: e,
                        ..Default::default()
                    });
            } else if let (Some(tag), Some(p)) = (self.history.diff_for, self.project()) {
                self.history.diff_job = Some((tag, start_diff(p.dir(), tag)))
            }
            self.changed()
        }
        if self.history.job.as_ref().is_some_and(|j| j.is_finished()) {
            let result = self.history.job.take().unwrap().join().unwrap_or_else(|_| {
                Err(crate::lang::t("历史操作异常中断。", "History operation interrupted.").into())
            });
            let op = self.history.operation;
            if op == "ai-note" {
                self.editor.saving = false;
            }
            self.history.next = Some(Instant::now() + Duration::from_secs(5));
            self.history.batch_count = 0;
            match result {
                Ok(state) => self.complete(op, state),
                Err(e) => {
                    self.notice.clear();
                    self.fail(e)
                }
            }
            self.changed();
        }
        if self.history.job.is_none() && !self.history.pending.is_empty() {
            let (op, arg) = self.history.pending.pop_front().unwrap();
            let rest = std::mem::take(&mut self.history.pending);
            self.submit(op, arg);
            self.history.pending = rest;
        }
        if !self.history.busy() && self.history.search_due.is_some_and(|t| t <= Instant::now()) {
            self.history.search_due = None;
            if self.page == Page::Research && !self.field(Field::Query).is_empty() {
                self.submit("search", self.field(Field::Query).to_owned())
            }
        }
        self.workspace_tick();
    }
    fn workspace_tick(&mut self) {
        if self
            .background_at
            .is_some_and(|at| at.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        let wake = std::mem::take(&mut self.recheck_workspaces)
            || self
                .background_at
                .is_some_and(|at| at.elapsed() > Duration::from_secs(8));
        self.background_at = Some(Instant::now());
        let projects = self
            .projects
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.archived)
            .map(|(i, p)| {
                let active = i == self.selected;
                essay_history::monitor::Project {
                    dir: p.dir(),
                    session: if active && self.running && !self.paused {
                        self.session.clone().unwrap_or_default()
                    } else {
                        String::new()
                    },
                    refresh: if active {
                        format!(
                            "{}:{}",
                            self.history.state.root, self.history.state.policy.automatic
                        )
                    } else {
                        String::new()
                    },
                }
            })
            .collect();
        let notices = self
            .background
            .get_or_insert_with(Default::default)
            .poll(projects, wake);
        for n in notices {
            if n.changed {
                if self.project().is_some_and(|p| p.dir() == n.dir) {
                    self.refresh_workspace = true;
                }
                if self.page.hub() {
                    self.refresh_summary();
                }
            }
            if !n.warning.is_empty() {
                let title = self
                    .projects
                    .iter()
                    .find(|p| p.dir() == n.dir)
                    .map_or("", |p| &p.title);
                self.message(format!("{title} · {}", n.warning));
            }
        }
        if self.refresh_workspace && !self.history.busy() {
            self.refresh_workspace = false;
            self.submit("list", "");
        }
    }
}

impl App {
    pub fn index_pdf(&mut self, id: i64) -> Result<(), String> {
        if self.history.busy() {
            return Err(crate::lang::t(
                "请等待当前操作完成。",
                "Wait for the current task to finish.",
            )
            .into());
        }
        let dir = self
            .project()
            .ok_or(crate::lang::t("请先打开项目。", "Open a project first."))?
            .dir();
        self.history.operation = "pages";
        self.history.job = Some(std::thread::spawn(move || {
            let bytes = essay_history::contents(&dir, id).map_err(|e| e.to_string())?;
            let pages = reader::extract(&bytes, id)?;
            let json = serde_json::to_string(&pages).map_err(|e| e.to_string())?;
            essay_history::run(&dir, "pages", &format!("{id}\n{json}")).map_err(|e| e.to_string())
        }));
        Ok(())
    }
}
