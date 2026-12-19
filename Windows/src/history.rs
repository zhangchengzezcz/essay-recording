use super::*;
use essay_history::State;

#[derive(Default)]
pub(super) struct History {
    pub state: State,
    pub job: Option<std::thread::JoinHandle<Result<State, String>>>,
    pub next: Option<Instant>,
    monitor: Option<essay_history::watch::Monitor>,
    operation: String,
    pub search: Option<Vec<i64>>,
    pub indices: Vec<usize>,
    pub versions: Vec<usize>,
    pub focused: String,
    pub version_id: i64,
    pub query: String,
    pub diff_id: i64,
    pub session_filter: String,
    pub resource_filter: String,
    pub limit: usize,
    pub show_all: bool,
}

impl History {
    pub fn archiving(&self) -> bool {
        self.job.is_some() && self.operation == "archive"
    }
}

pub(super) fn label(kind: &str) -> &str {
    match kind {
        "file.added" => "新增文件",
        "file.deleted" => "移除文件",
        "file.renamed" => "重命名",
        "file.moved" => "移动文件",
        "version.saved" => "保存版本",
        "version.restoredCopy" => "已恢复副本",
        "reference.added" => "添加资料",
        "reference.link" => "网页资料",
        "reference.note" => "资料笔记",
        "ai.declared" => "AI 使用声明",
        "workspace.bound" => "关联工作空间",
        "workspace.unbound" => "解除关联",
        "file.modified" => "更新文件索引",
        "version.expired" => "已清理旧版本",
        "storage.cleaned" => "清理存储空间",
        "workspace.policy" => "更新记录范围",
        "reference.citation" => "编辑引用",
        "reference.associated" => "关联文档版本",
        "reference.detached" => "取消版本关联",
        "reference.removed" => "已移除资料",
        "reference.annotation" => "页面批注",
        "coverage.gap" => "记录缺口",
        "coverage.resumed" => "已恢复记录",
        "session.started" => "开始录制",
        "session.ended" => "停止录制",
        "session.paused" => "已暂停",
        "session.resumed" => "继续录制",
        "session.interrupted" => "上次会话意外中断",
        "project.archived" => "已归档",
        "project.restored" => "取消归档",
        "capture.skipped" => "跳过相似画面",
        "capture.excluded" => "隐私保护 · 跳过画面",
        "capture.failed" => "截图失败",
        _ => kind,
    }
}

pub(super) fn pick(u: Ui, mode: i32, name: &str) -> String {
    unsafe { read(choose_file(u.0, mode, cs(name).as_ptr())) }
}

impl App {
    pub(super) fn import_project(&mut self, u: Ui) {
        let file = pick(u, 0, "");
        if file.is_empty() {
            return;
        }
        let result = (|| -> Result<Project, String> {
            fs::create_dir_all(root()).map_err(|e| e.to_string())?;
            let reply =
                essay_history::run(&root(), "import-windows", &file).map_err(|e| e.to_string())?;
            let data = fs::read(root().join(reply.message).join("project.json"))
                .map_err(|e| e.to_string())?;
            let p: Project = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            if p.interval >= 4 {
                return Err("无效的截图间隔".into());
            }
            Ok(p)
        })();
        match result {
            Ok(p) => {
                let heic = p
                    .frames
                    .iter()
                    .any(|f| f.file.ends_with(".heic") && f.preview.is_none());
                self.projects.insert(0, p);
                self.selected = 0;
                self.list(u);
                self.navigate(u, ID_CAPTURE);
                u.set(
                    ID_EXPORT_STATUS,
                    if heic {
                        "已保留 HEIC 原件，部分 Windows 设备无法预览。"
                    } else {
                        "已导入独立项目。"
                    },
                );
            }
            Err(e) => u.error(&e),
        }
    }
    pub(super) fn load_history(&mut self, u: Ui) {
        self.history = History::default();
        u.set(ID_QUERY, "");
        u.set(ID_FIND, "");
        u.msg(ID_TIMELINE_FILTER, CB_SETCURSEL, 0);
        u.set(ID_HISTORY_TEXT, "");
        self.update_library(u);
        if self
            .projects
            .get(self.selected)
            .is_some_and(|p| p.dir().join("history.sqlite").exists())
        {
            self.submit(u, "list", String::new());
        }
    }
    pub(super) fn submit(&mut self, u: Ui, op: &'static str, arg: String) {
        let Some(p) = self.projects.get(self.selected) else {
            return;
        };
        if self.history.job.is_some() {
            u.set(ID_EXPORT_STATUS, "请等待当前操作完成。");
            return;
        }
        let dir = p.dir();
        if op == "archive" {
            self.cancel_capture();
            u.set(ID_EXPORT_STATUS, "正在导出项目归档…");
        }
        self.history.operation = op.into();
        if op == "diff" {
            self.history.diff_id = arg
                .lines()
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or_default();
        }
        if op == "search" {
            self.history.query = arg.clone();
        }
        self.history.job = Some(std::thread::spawn(move || {
            essay_history::run(&dir, if op == "batch" { "scan" } else { op }, &arg)
                .map_err(|e| e.to_string())
        }));
    }
    pub(super) fn history_tick(&mut self, u: Ui) {
        if self.history.job.as_ref().is_some_and(|j| j.is_finished()) {
            let result = self
                .history
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("历史操作中断".into()));
            self.history.next = Some(Instant::now() + Duration::from_secs(5));
            match result {
                Ok(mut state) => {
                    for row in &mut state.entries {
                        if let Ok(time) = chrono::DateTime::parse_from_rfc3339(&row.time) {
                            row.time = time
                                .with_timezone(&Local)
                                .format("%Y-%m-%d %H:%M:%S")
                                .to_string();
                        }
                    }
                    if !state.message.is_empty() {
                        u.set(ID_EXPORT_STATUS, &state.message)
                    }
                    if self.history.operation == "search" {
                        self.history.search = if self.history.query.is_empty() {
                            None
                        } else {
                            Some(state.hits.clone())
                        };
                    }
                    if self.history.operation == "managed" {
                        let _ = std::process::Command::new("explorer.exe")
                            .arg(&state.root)
                            .spawn();
                    }
                    if self.history.operation == "diff" {
                        if self.history.diff_id == self.history.version_id
                            && matches!(self.view, ID_WORKSPACE | ID_RESEARCH)
                        {
                            unsafe {
                                show_diff(
                                    GetDlgItem(u.0, ID_HISTORY_TEXT),
                                    cs(&state.preview).as_ptr(),
                                );
                            }
                        }
                    } else {
                        let changed = self.history.operation != "scan"
                            || self.history.state.entries.len() != state.entries.len()
                            || self.history.state.more != state.more;
                        if self.history.state.root != state.root {
                            self.history.monitor = None;
                            self.history.show_all = false;
                        }
                        if matches!(
                            self.history.operation.as_str(),
                            "link" | "reference" | "add-managed" | "connect" | "managed"
                        ) {
                            self.history.focused.clear();
                            self.history.query.clear();
                            self.history.search = None;
                            u.set(ID_QUERY, "");
                        }
                        self.history.state = state;
                        if changed {
                            self.update_library(u);
                            self.refresh_rows(u);
                            self.layout(u);
                        }
                        if self.history.state.more
                            && matches!(
                                self.history.operation.as_str(),
                                "connect"
                                    | "managed"
                                    | "rescan"
                                    | "policy"
                                    | "file-policy"
                                    | "add-managed"
                                    | "batch"
                            )
                        {
                            self.submit(u, "batch", String::new());
                        }
                    }
                }
                Err(e) => u.set(ID_EXPORT_STATUS, &e),
            }
        }
        if !self.running || self.paused || self.history.state.root.is_empty() {
            self.history.monitor = None;
        } else if self.history.job.is_none() {
            if self.history.monitor.is_none()
                && self.history.next.is_none_or(|d| Instant::now() >= d)
            {
                self.history.monitor =
                    essay_history::watch::Monitor::start(Path::new(&self.history.state.root)).ok();
            }
            let due = match self.history.monitor.as_mut() {
                Some(w) => w.due(),
                None => self.history.next.is_none_or(|d| Instant::now() >= d),
            };
            if due || self.history.state.more {
                self.submit(u, "scan", self.session.clone().unwrap_or_default());
            }
        }
    }
}
