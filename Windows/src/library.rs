use super::*;
use essay_history::{Annotation, Entry};
use history::{label, pick};

pub fn is_version(e: &Entry) -> bool {
    !e.hash.is_empty() && matches!(e.kind.as_str(), "file.added" | "version.saved")
}
pub fn detail(e: &Entry) -> String {
    match e.kind.as_str() {
        "reference.annotation" => serde_json::from_str::<Annotation>(&e.detail)
            .map(|a| format!("第 {} 页 · {}", a.page, a.text))
            .unwrap_or_default(),
        "reference.citation" => serde_json::from_str::<essay_history::Citation>(&e.detail)
            .map(|c| c.format(&e.name))
            .unwrap_or_default(),
        _ => e.detail.clone(),
    }
}
fn plain_folder(dir: &str) -> &str {
    dir.strip_prefix(r"\\?\").unwrap_or(dir)
}
fn open_folder(dir: &str) {
    if Path::new(dir).is_dir() {
        let _ = std::process::Command::new("explorer.exe")
            .arg(plain_folder(dir))
            .spawn();
    }
}
impl App {
    pub(super) fn update_library(&mut self, u: Ui) {
        self.history.indices.clear();
        u.msg(ID_LIBRARY, LB_RESETCONTENT, 0);
        if !matches!(self.view, ID_WORKSPACE | ID_RESEARCH) {
            return;
        }
        let research = self.view == ID_RESEARCH;
        let h = &mut self.history;
        let state = &h.state;
        let index = state
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect::<std::collections::HashMap<_, _>>();
        if research {
            for source in &state.sources {
                if h.search
                    .as_ref()
                    .is_some_and(|hits| hits.binary_search(&source.id).is_err())
                {
                    continue;
                }
                if let Some(&i) = index.get(&source.id) {
                    let title = if source.citation.title.is_empty() {
                        &state.entries[i].name
                    } else {
                        &source.citation.title
                    };
                    h.indices.push(i);
                    u.add(
                        ID_LIBRARY,
                        &format!(
                            "{}\t{} 条笔记   ·   {} 个关联版本",
                            title,
                            source.notes,
                            source.related.len()
                        ),
                    );
                }
            }
            u.set(
                ID_LIBRARY_INFO,
                &format!(
                    "{} / {} 项资料   ·   搜索名称、笔记、引用、正文和已识别的页面",
                    h.indices.len(),
                    state.sources.len()
                ),
            );
        } else {
            if h.show_all || state.root.is_empty() {
                let mut seen = std::collections::HashSet::new();
                for (i, e) in state
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| is_version(e))
                {
                    if !e.name.to_lowercase().contains(&h.query.to_lowercase())
                        || !seen.insert(&e.resource)
                    {
                        continue;
                    }
                    u.add(
                        ID_LIBRARY,
                        &format!("{}\t最近版本   ·   {}", e.name, e.time),
                    );
                    h.indices.push(i);
                }
            } else {
                for f in &state.files {
                    if !f.name.to_lowercase().contains(&h.query.to_lowercase()) {
                        continue;
                    }
                    if let Some(&i) = index.get(&f.latest) {
                        let state = if f.pending {
                            "待保存".into()
                        } else if f.hash.is_empty() {
                            "仅索引".into()
                        } else {
                            format!("{} 版", f.versions)
                        };
                        u.add(
                            ID_LIBRARY,
                            &format!("{}\t{state}   ·   {}", f.name, dialogs::size(f.bytes)),
                        );
                        h.indices.push(i);
                    }
                }
            }
            let summary = if h.show_all && !state.root.is_empty() {
                format!(
                    "全部历史   ·   {} 个版本   ·   更多操作可返回当前目录",
                    state.usage.versions
                )
            } else if state.root.is_empty() {
                if state.usage.versions == 0 {
                    "关联已有文件夹，或创建独立的托管文件夹。".into()
                } else {
                    format!(
                        "全部历史   ·   {} 个版本   ·   重新关联文件夹后可继续记录。",
                        state.usage.versions
                    )
                }
            } else {
                format!(
                    "{}   ·   {} 个文件   ·   {} 个版本   ·   {}   ·   {}",
                    if state.managed { "托管" } else { "已关联" },
                    state.files.len(),
                    state.usage.versions,
                    dialogs::size(state.bytes),
                    plain_folder(&state.root)
                )
            };
            u.set(ID_LIBRARY_INFO, &summary);
        }
        u.set(
            ID_RESOURCES,
            if research {
                "编辑引用"
            } else {
                "版本对比"
            },
        );
        u.set(
            ID_COPY,
            if research {
                "另存为副本"
            } else {
                "恢复为副本"
            },
        );
        let selected = h
            .indices
            .iter()
            .position(|&i| state.entries[i].resource == h.focused)
            .unwrap_or(0);
        u.msg(ID_LIBRARY, LB_SETCURSEL, selected);
        self.select_library(u);
    }
    fn select_library(&mut self, u: Ui) {
        let h = &mut self.history;
        h.versions.clear();
        u.msg(ID_VERSIONS, CB_RESETCONTENT, 0);
        let list = u.msg(ID_LIBRARY, LB_GETCURSEL, 0) as usize;
        let master = h.indices.get(list).map(|&i| &h.state.entries[i]);
        let research = self.view == ID_RESEARCH;
        if let Some(item) = master {
            let same = h.focused == item.resource;
            h.focused = item.resource.clone();
            if research {
                h.versions.push(h.indices[list]);
                u.add(ID_VERSIONS, &format!("资料详情   ·   {}", item.time));
            } else {
                h.versions.extend(
                    h.state
                        .entries
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| e.resource == item.resource && is_version(e))
                        .map(|(i, _)| i),
                );
                for (j, &i) in h.versions.iter().enumerate() {
                    let e = &h.state.entries[i];
                    u.add(
                        ID_VERSIONS,
                        &format!(
                            "第 {} 版   ·   {}{}",
                            h.versions.len() - j,
                            e.time,
                            if e.pinned { "   ·   已固定" } else { "" }
                        ),
                    );
                }
                if h.versions.is_empty() {
                    h.versions.push(h.indices[list]);
                    u.add(ID_VERSIONS, "仅索引 · 暂无可恢复版本");
                }
            }
            let current = h
                .versions
                .iter()
                .position(|&i| same && h.state.entries[i].id == h.version_id)
                .unwrap_or(0);
            u.msg(ID_VERSIONS, CB_SETCURSEL, current);
        }
        for id in [ID_COMMENT, ID_CITATION] {
            dialogs::enable(u, id, master.is_some());
        }
        dialogs::enable(u, ID_VERSIONS, !research && h.versions.len() > 1);
        self.select_version(u);
    }
    fn chosen(&self, u: Ui) -> Option<&Entry> {
        self.history
            .versions
            .get(u.index(ID_VERSIONS))
            .and_then(|&i| self.history.state.entries.get(i))
    }
    fn select_version(&mut self, u: Ui) {
        self.history.version_id = self.chosen(u).map_or(0, |e| e.id);
        let selected = self.chosen(u);
        let research = self.view == ID_RESEARCH;
        let bytes = selected.is_some_and(|e| !e.hash.is_empty());
        dialogs::enable(
            u,
            ID_RESOURCES,
            if research { selected.is_some() } else { bytes },
        );
        dialogs::enable(
            u,
            ID_DETAIL,
            bytes || selected.is_some_and(|e| e.kind == "reference.link"),
        );
        dialogs::enable(u, ID_COPY, bytes);
        let Some(item) = selected else {
            u.set(
                ID_HISTORY_TEXT,
                if !self.history.query.is_empty() {
                    "没有匹配的结果。"
                } else if research {
                    "添加文件或网页链接，在这里整理引用与笔记。"
                } else {
                    "选择一个文件查看历史版本。关联目录后，录制期间将自动检测变动。"
                },
            );
            return;
        };
        let state = &self.history.state;
        u.set(
            ID_DETAIL,
            if item.kind == "reference.link" {
                "复制网址"
            } else {
                "查看内容"
            },
        );
        if research {
            if let Some(s) = state.sources.iter().find(|s| s.id == item.id) {
                let mut text = format!(
                    "{}\r\n\r\n{} 条笔记与批注   ·   {} 页可搜索\r\n{} 个关联版本",
                    s.formatted,
                    s.notes,
                    s.pages,
                    s.related.len()
                );
                for id in &s.related {
                    if let Some(v) = state.entries.iter().find(|e| e.id == *id) {
                        text.push_str(&format!("\r\n{}    {}", v.time, v.name));
                    }
                }
                for row in state.entries.iter().filter(|r| {
                    r.resource == s.resource
                        && matches!(r.kind.as_str(), "reference.note" | "reference.annotation")
                }) {
                    text.push_str(&format!(
                        "\r\n\r\n{}   ·   {}\r\n{}",
                        label(&row.kind),
                        row.time,
                        detail(row)
                    ));
                }
                u.set(ID_HISTORY_TEXT, &text);
            }
        } else {
            let digest = item.hash.chars().take(16).collect::<String>();
            let doc = state.files.iter().find(|f| f.resource == item.resource);
            if doc.is_none() {
                u.set(ID_HISTORY_TEXT,&format!("{}\r\n\r\n已保存的历史快照   ·   {}\r\n\r\nSHA-256   {digest}…\r\n\r\n可以对比版本或恢复为副本。",item.name,item.time));
                return;
            }
            let mode = doc.map_or("", |f| f.policy.as_str());
            let policy = if mode.is_empty() {
                &state.policy.mode
            } else {
                mode
            };
            let policy = if policy == "index" {
                "仅索引"
            } else {
                "保存版本"
            };
            let size = doc.map(|f| dialogs::size(f.bytes)).unwrap_or_default();
            let body = if bytes {
                format!("已保存的快照\r\n{}\r\n\r\nSHA-256   {digest}…\r\n\r\n选择“查看内容”阅读，或比较任意两版。",item.time)
            } else {
                format!("{}\r\n尚未保存正文。", item.detail)
            };
            u.set(
                ID_HISTORY_TEXT,
                &format!(
                    "{}\r\n当前文件   ·   {}   ·   {policy}\r\n\r\n{body}",
                    doc.map_or(&item.name, |d| &d.name),
                    size
                ),
            );
        }
    }
    pub(super) fn open_history(&mut self, u: Ui, id: i64) {
        let Some(item) = self
            .history
            .state
            .entries
            .iter()
            .find(|e| e.id == id)
            .cloned()
        else {
            return;
        };
        if item.kind == "ai.declared" {
            if let Some(revision) = dialogs::input(
                u,
                "修订 AI 使用声明",
                "修订将追加为新记录，原声明仍保留在时间线中。",
                &item.detail,
            ) {
                if revision != item.detail {
                    self.submit(u, "revise", format!("{id}\n{revision}"));
                }
            }
        } else if item.kind.starts_with("reference.") && item.kind != "reference.removed" {
            if let Some((source, page)) = serde_json::from_str::<Annotation>(&item.detail)
                .ok()
                .filter(|_| item.kind == "reference.annotation" && (!self.running || self.paused))
                .and_then(|a| {
                    self.history
                        .state
                        .entries
                        .iter()
                        .find(|r| r.resource == item.resource && r.kind == "reference.added")
                        .cloned()
                        .map(|r| (r, a.page))
                })
            {
                self.read_source(
                    u,
                    &self.projects[self.selected].dir(),
                    &source,
                    source.name.to_lowercase().ends_with(".pdf"),
                    page as u32,
                );
                return;
            }
            self.history.focused = item.resource;
            self.navigate(u, ID_RESEARCH);
        } else if item.kind.starts_with("file.") || item.kind.starts_with("version.") {
            let items = self
                .history
                .state
                .entries
                .iter()
                .filter(|e| is_version(e) && e.resource == item.resource)
                .collect::<Vec<_>>();
            if items.is_empty() {
                u.info(&format!(
                    "{}\n{}\n{}\n无可恢复版本。",
                    item.time,
                    item.name,
                    detail(&item)
                ));
                return;
            }
            dialogs::versions(u, &self.projects[self.selected].dir(), &items, id);
            self.submit(u, "list", String::new());
        } else {
            u.info(&format!(
                "{}\n{}\n{}",
                label(&item.kind),
                item.time,
                detail(&item)
            ));
        }
    }
    fn more_library(&mut self, u: Ui, selected: Option<&Entry>) {
        let state = &self.history.state;
        if self.view == ID_RESEARCH {
            let Some(e) = selected else {
                return;
            };
            let Some(s) = state.sources.iter().find(|s| s.id == e.id) else {
                return;
            };
            let menu = dialogs::menu(
                u,
                ID_HISTORY_MORE,
                &[
                    "关联文档版本…",
                    if s.related.is_empty() {
                        ""
                    } else {
                        "解除版本关联…"
                    },
                    "在时间线中查看",
                    "查看已识别页面…",
                    "移除资料…",
                ],
            );
            match menu {
                1 | 2 => {
                    let items = state
                        .entries
                        .iter()
                        .filter(|v| is_version(v) && (s.related.contains(&v.id) == (menu == 2)))
                        .collect::<Vec<_>>();
                    if let Some(i) = dialogs::choose(
                        u,
                        if menu == 1 {
                            "关联文档版本"
                        } else {
                            "解除关联"
                        },
                        &items
                            .iter()
                            .map(|v| format!("{}    {}", v.time, v.name))
                            .collect::<Vec<_>>(),
                    ) {
                        self.submit(
                            u,
                            if menu == 1 { "associate" } else { "detach" },
                            format!("{}\n{}", e.id, items[i].id),
                        );
                    }
                }
                3 => self.focus_timeline(u, &e.resource),
                4 => match essay_history::run(
                    &self.projects[self.selected].dir(),
                    "read-pages",
                    &e.id.to_string(),
                ) {
                    Ok(reply) => {
                        let labels = reply
                            .pages
                            .iter()
                            .map(|p| {
                                format!(
                                    "第 {} 页    {}",
                                    p.page,
                                    p.text
                                        .replace(['\r', '\n'], " ")
                                        .chars()
                                        .take(70)
                                        .collect::<String>()
                                )
                            })
                            .collect::<Vec<_>>();
                        if let Some(i) = dialogs::choose(u, "已索引的页面", &labels) {
                            let page = &reply.pages[i];
                            u.set(
                                ID_HISTORY_TEXT,
                                &format!("第 {} 页\r\n\r\n{}", page.page, page.text),
                            );
                            if !self.running || self.paused {
                                self.read_source(
                                    u,
                                    &self.projects[self.selected].dir(),
                                    e,
                                    e.name.to_lowercase().ends_with(".pdf"),
                                    page.page as u32,
                                );
                            }
                        }
                    }
                    Err(err) => u.error(&err.to_string()),
                },
                5 if u.confirm("移除这项资料和相关笔记、批注？文件版本及原文件会保留。") => {
                    self.submit(u, "remove-reference", format!("{}\n", e.id))
                }
                _ => {}
            }
        } else {
            let bound = !state.root.is_empty();
            let version = selected.filter(|e| is_version(e));
            let menu = dialogs::menu(
                u,
                ID_HISTORY_MORE,
                &[
                    if state.managed {
                        "复制文件到托管目录…"
                    } else {
                        ""
                    },
                    if bound {
                        "在资源管理器中显示"
                    } else {
                        ""
                    },
                    if selected
                        .is_some_and(|v| state.files.iter().any(|f| f.resource == v.resource))
                    {
                        "此文件的记录方式…"
                    } else {
                        ""
                    },
                    version.map_or("", |v| {
                        if v.pinned {
                            "取消固定"
                        } else {
                            "固定此版本"
                        }
                    }),
                    if version.is_some() {
                        "加入资料库"
                    } else {
                        ""
                    },
                    if selected.is_some() {
                        "在时间线中查看"
                    } else {
                        ""
                    },
                    if bound && !self.running {
                        "解除目录关联…"
                    } else {
                        ""
                    },
                    if bound {
                        if self.history.show_all {
                            "显示当前文件"
                        } else {
                            "显示全部历史"
                        }
                    } else {
                        ""
                    },
                ],
            );
            match menu {
                1 => {
                    let choice = dialogs::menu(
                        u,
                        ID_HISTORY_MORE,
                        &["选择文件夹…", "选择单个文件…"],
                    );
                    let mode = if choice == 1 {
                        1
                    } else if choice == 2 {
                        0
                    } else {
                        return;
                    };
                    let picked = pick(u, mode, "");
                    if picked.is_empty() {
                        return;
                    }
                    if mode == 1 {
                        if let Ok(entries) = fs::read_dir(&picked) {
                            if let Some(first) = entries
                                .flatten()
                                .map(|e| e.path())
                                .find(|p| p.is_file())
                            {
                                self.submit(u, "add-managed", first.to_string_lossy().into_owned());
                            } else {
                                u.set(ID_EXPORT_STATUS, "所选文件夹中没有可复制的本地文件。");
                            }
                        }
                    } else {
                        self.submit(u, "add-managed", picked);
                    }
                }
                2 => open_folder(&state.root),
                3 => {
                    if let Some(e) = selected {
                        if let Some(i) = dialogs::choose(
                            u,
                            "此文件的记录方式",
                            &[
                                "使用工作空间默认设置".into(),
                                "仅索引 · 保留已有历史".into(),
                                "保存版本".into(),
                            ],
                        ) {
                            self.submit(
                                u,
                                "file-policy",
                                format!("{}\n{}", e.resource, ["", "index", "versions"][i]),
                            );
                        }
                    }
                }
                4 => {
                    if let Some(e) = version {
                        self.submit(u, if e.pinned { "unpin" } else { "pin" }, e.id.to_string());
                    }
                }
                5 => {
                    if let Some(e) = version {
                        self.submit(u, "collect", e.id.to_string());
                    }
                }
                6 => {
                    if let Some(e) = selected {
                        self.focus_timeline(u, &e.resource);
                    }
                }
                8 => {
                    self.history.show_all = !self.history.show_all;
                    self.update_library(u);
                }
                7 if u.confirm("解除工作空间关联？已保存的历史版本将保留，原文件不会更改。") => {
                    self.submit(u, "unbind", String::new())
                }
                _ => {}
            }
        }
    }
    pub(super) fn history_command(&mut self, u: Ui, id: i32, code: u32) {
        match id {
            ID_LIBRARY if code == LBN_SELCHANGE => {
                self.history.version_id = 0;
                self.select_library(u);
                return;
            }
            ID_LIBRARY if code != LBN_DBLCLK => return,
            ID_VERSIONS => {
                if code == 1 {
                    self.select_version(u);
                }
                return;
            }
            ID_QUERY if code != EN_CHANGE => return,
            ID_QUERY if self.view == ID_RESEARCH && !u.text(ID_QUERY).is_empty() => return,
            ID_QUERY | ID_SEARCH if self.view != ID_RESEARCH || u.text(ID_QUERY).is_empty() => {
                self.history.search = None;
                self.history.query = u.text(ID_QUERY);
                self.update_library(u);
                return;
            }
            _ => {}
        }
        if self.history.job.is_some() {
            u.set(ID_EXPORT_STATUS, "正在处理上一项操作，请稍候。");
            return;
        }
        let selected = self.chosen(u).cloned();
        let state = &self.history.state;
        let dir = self.projects[self.selected].dir();
        match id {
            ID_SEARCH => self.submit(u, "search", u.text(ID_QUERY)),
            ID_CITATION => {
                if let Some(s) = selected
                    .as_ref()
                    .and_then(|e| state.sources.iter().find(|s| s.id == e.id))
                {
                    u.set(ID_HISTORY_TEXT, &s.formatted);
                    unsafe {
                        SendDlgItemMessageW(u.0, ID_HISTORY_TEXT, 0x00B1, 0, -1);
                        SendDlgItemMessageW(u.0, ID_HISTORY_TEXT, WM_COPY, 0, 0);
                    }
                    self.select_version(u);
                    u.set(ID_EXPORT_STATUS, "引用已复制。");
                }
            }
            ID_BIND if !self.running => {
                let folder = pick(u, 1, "");
                if folder.is_empty() {
                    return;
                }
                if let Some(policy) = dialogs::policy(u, &folder, state.policy.clone()) {
                    self.submit(
                        u,
                        "connect",
                        serde_json::json!({"path":folder,"policy":policy}).to_string(),
                    );
                }
            }
            ID_SETTINGS if !self.running => {
                if let Some(policy) =
                    dialogs::policy(u, plain_folder(&state.root), state.policy.clone())
                {
                    self.submit(u, "policy", serde_json::json!(policy).to_string());
                }
            }
            ID_MANAGED if !self.running => {
                if state.managed {
                    open_folder(&state.root);
                } else if state.root.is_empty()
                    || u.confirm("切换到托管文件夹？原目录不再监控，历史记录会保留。")
                {
                    self.submit(u, "managed", String::new());
                }
            }
            ID_REFRESH => self.submit(u, "rescan", self.session.clone().unwrap_or_default()),
            ID_REFERENCE => {
                let choice = dialogs::menu(
                    u,
                    ID_REFERENCE,
                    &["选择资料文件夹…", "选择单个资料文件…"],
                );
                let mode = if choice == 1 {
                    1
                } else if choice == 2 {
                    0
                } else {
                    return;
                };
                let picked = pick(u, mode, "");
                if picked.is_empty() {
                    return;
                }
                if mode == 1 {
                    if let Ok(entries) = fs::read_dir(&picked) {
                        let allowed = ["pdf", "txt", "md", "markdown", "rtf", "docx", "png", "jpg", "jpeg", "heic", "webp", "tiff", "bmp"];
                        if let Some(first) = entries
                            .flatten()
                            .map(|e| e.path())
                            .find(|p| {
                                p.is_file()
                                    && p.extension()
                                        .and_then(|s| s.to_str())
                                        .is_some_and(|ext| allowed.contains(&ext.to_ascii_lowercase().as_str()))
                            })
                        {
                            self.submit(u, "reference", first.to_string_lossy().into_owned());
                        } else {
                            u.set(ID_EXPORT_STATUS, "所选文件夹中没有可添加的资料文件。");
                        }
                    }
                } else {
                    self.submit(u, "reference", picked);
                }
            }
            ID_LINK => {
                if let Some(url) = dialogs::input(
                    u,
                    "添加网页",
                    "输入完整的 HTTP 或 HTTPS 地址。只保存链接，不下载网页。",
                    "",
                ) {
                    self.submit(u, "link", url);
                }
            }
            ID_DECLARATION => {
                if let Some(text) = dialogs::input(
                    u,
                    "AI 使用声明",
                    "记录使用的工具、用途和范围。声明可在时间线修订，并可选择是否随报告公开。",
                    "",
                ) {
                    self.submit(u, "declare", text);
                }
            }
            ID_COMMENT => {
                if let Some(e) = selected {
                    if let Some(note) = dialogs::input(u, "添加笔记", &e.name, "") {
                        self.submit(u, "note", format!("{}\n{note}", e.id));
                    }
                }
            }
            ID_HISTORY_MORE => self.more_library(u, selected.as_ref()),
            ID_RESOURCES => {
                if let Some(e) = selected {
                    if self.view == ID_RESEARCH {
                        if let Some(c) = state
                            .sources
                            .iter()
                            .find(|s| s.id == e.id)
                            .and_then(|s| dialogs::citation(u, s.citation.clone()))
                        {
                            self.submit(
                                u,
                                "citation",
                                format!("{}\n{}", e.id, serde_json::json!(c)),
                            );
                        }
                    } else {
                        self.open_history(u, e.id);
                    }
                }
            }
            ID_LIBRARY | ID_DETAIL => {
                if let Some(e) = selected {
                    if e.kind == "reference.link" {
                        u.set(ID_HISTORY_TEXT, &e.name);
                        unsafe {
                            SendDlgItemMessageW(u.0, ID_HISTORY_TEXT, 0x00B1, 0, -1);
                            SendDlgItemMessageW(u.0, ID_HISTORY_TEXT, WM_COPY, 0, 0);
                        }
                        u.set(ID_EXPORT_STATUS, "网址已复制。");
                    } else if !e.hash.is_empty() {
                        let extension = Path::new(&e.name)
                            .extension()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase();
                        if matches!(
                            extension.as_str(),
                            "pdf" | "png" | "jpeg" | "jpg" | "heic" | "webp" | "tiff" | "bmp"
                        ) {
                            if self.running && !self.paused {
                                u.error("请先暂停，再打开阅读窗口。");
                                return;
                            }
                            self.read_source(u, &dir, &e, extension == "pdf", 1);
                        } else {
                            self.submit(u, "diff", format!("{}\n0", e.id));
                        }
                    }
                }
            }
            ID_COPY => {
                if let Some(e) = selected.filter(|r| !r.hash.is_empty()) {
                    let name = Path::new(&e.name)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    let dest = pick(u, 2, &format!("副本-{name}"));
                    if !dest.is_empty() {
                        self.submit(u, "restore", format!("{}\n{dest}", e.id));
                    }
                }
            }
            ID_VERIFY => self.submit(u, "verify", String::new()),
            ID_PACKAGE => {
                if self.running {
                    u.error("请先停止录制，再导出归档。");
                    return;
                }
                if u.confirm("ZIP 未加密，包含全部已保存版本、资料、未选截图、备注及统计。未保存快照的文件和目录访问权限不会导出。继续？"){
                    let file=pick(u,2,"创作记录.zip");
                    if !file.is_empty(){self.submit(u,"archive",file);}
                }
            }
            ID_REPORT => self.process_report(u),
            _ => {}
        }
    }
}
impl App {
    fn read_source(&mut self, u: Ui, dir: &Path, e: &Entry, pdf: bool, page: u32) {
        let bytes = match essay_history::contents(dir, e.id) {
            Ok(data) => data,
            Err(err) => {
                u.error(&err.to_string());
                return;
            }
        };
        let mode = i32::from(e.kind != "reference.added");
        let result = unsafe {
            read(read_document(
                u.0,
                bytes.as_ptr(),
                bytes.len(),
                pdf,
                mode,
                page,
            ))
        };
        if mode != 0 || result.is_empty() {
            return;
        }
        let mut fields = result.splitn(3, '\n');
        let action = fields.next().unwrap_or_default();
        let page = fields
            .next()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(1);
        let text = fields.next().unwrap_or("").trim();
        if text.is_empty() {
            return;
        }
        let note = Annotation {
            id: e.id,
            page,
            source: if action == "ocr" { "ocr" } else { "user" }.into(),
            text: text.into(),
            ..Default::default()
        };
        let (op, body) = if action == "ocr" {
            ("pages", serde_json::json!([note]))
        } else {
            ("annotation", serde_json::json!(note))
        };
        self.submit(u, op, format!("{}\n{body}", e.id));
    }
}
