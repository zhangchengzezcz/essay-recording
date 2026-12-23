use super::*;

#[derive(Default)]
pub struct PagePosition {
    offsets: HashMap<Zone, f32>,
    query: String,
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

pub fn file_size(n: i64) -> String {
    match n {
        0..=999 => format!("{n} bytes"),
        1000..=999_999 => format!("{:.1} KB", n as f64 / 1e3),
        1_000_000..=999_999_999 => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{:.2} GB", n as f64 / 1e9),
    }
}
pub fn file_title(s: &str) -> &str {
    if s.starts_with("https://") || s.starts_with("http://") {
        s
    } else {
        s.rsplit(['/', '\\']).next().unwrap_or(s)
    }
}
pub fn duration(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds / 60 % 60),
    }
}
pub fn short_time(time: &str) -> String {
    let value = display_time(time);
    value.get(..16).unwrap_or(&value).replace('-', "/")
}

#[derive(Default)]
pub struct Summary {
    pub versions: i64,
    pub bytes: i64,
    pub sources: i64,
    pub recent: String,
}
impl Summary {
    fn load(p: &Project, current: Option<&essay_history::State>) -> Self {
        let dir = p.dir();
        let mut seen = std::collections::HashSet::new();
        let mut summary = Self {
            bytes: p
                .frames
                .iter()
                .flat_map(|f| std::iter::once(&f.file).chain(f.preview.iter()))
                .filter(|s| seen.insert(*s))
                .filter_map(|s| fs::symlink_metadata(dir.join(s)).ok())
                .filter(|m| m.is_file())
                .map(|m| m.len() as i64)
                .sum(),
            ..Default::default()
        };
        let loaded = if current.is_none() && dir.join("history.sqlite").exists() {
            essay_history::run(&dir, "summary", "").ok()
        } else {
            None
        };
        if let Some(state) = current.or(loaded.as_ref()) {
            summary.versions = state.usage.versions;
            summary.sources = state.usage.sources;
            summary.bytes += state.bytes;
            summary.recent = state
                .files
                .iter()
                .take(3)
                .map(|f| file_title(&f.name))
                .collect::<Vec<_>>()
                .join("  ·  ");
        }
        summary
    }
}
impl App {
    pub fn open_projects(&mut self) {
        if !self.gate.ready() {
            return;
        }
        self.author = appearance::Author::load();
        self.targets.refresh(true);
        if let Ok(entries) = fs::read_dir(root()) {
            for item in entries.flatten() {
                if !item.file_type().is_ok_and(|t| t.is_dir())
                    || item.file_name().to_string_lossy().starts_with('.')
                {
                    continue;
                }
                if let Ok(mut p) = Project::load(&item.path()) {
                    if p.recover_session() {
                        let _ = p.save();
                    }
                    self.projects.push(p);
                }
            }
        }
        self.projects
            .sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.id.cmp(&a.id)));
        let selected = self.projects.iter().position(|p| !p.archived).unwrap_or(0);
        self.activate(selected);
        if self.author.seen.is_empty()
            && self.author.name.is_empty()
            && !self.author.has_picture
            && self.projects.is_empty()
        {
            self.prepare_author();
            self.panels.push(Panel::Welcome(0));
        }
    }
    pub fn recent(&self, archived: bool) -> Vec<usize> {
        let mut items: Vec<_> = self
            .projects
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p.archived == archived).then_some(i))
            .collect();
        items.sort_by(|a, b| {
            self.projects[*b]
                .updated_at
                .cmp(&self.projects[*a].updated_at)
        });
        items
    }
    pub fn activate(&mut self, selected: usize) {
        self.cancel_capture();
        self.selected = selected;
        self.history = history::History::default();
        self.filter = 0;
        self.clear_editor();
        self.finish_ai();
        self.ai = Default::default();
        self.ai.consent = self
            .project()
            .map(activity::Consent::load)
            .unwrap_or_default();
        self.scroll.clear();
        self.positions.clear();
        self.library = Default::default();
        self.timeline = Default::default();
        self.fields.clear();
        self.page = Page::Capture;
        self.reset_images = true;
        self.navigate(Page::Capture);
        if self
            .project()
            .is_some_and(|p| p.dir().join("history.sqlite").is_file())
        {
            let archived = self.project().is_some_and(|p| p.archived);
            self.submit(if archived { "list" } else { "open" }, "")
        }
    }
    pub fn navigate(&mut self, page: Page) {
        let search = |p| match p {
            Page::Timeline => Field::Find,
            Page::Projects | Page::Archived => Field::Search,
            _ => Field::Query,
        };
        let sidebar = self.offset(Zone::Side);
        self.positions.insert(
            self.page,
            PagePosition {
                offsets: std::mem::take(&mut self.scroll),
                query: self.field(search(self.page)).to_owned(),
            },
        );
        self.fields.clear();
        self.focus = None;
        self.page = page;
        let target = self.positions.remove(&page).unwrap_or_default();
        self.set(search(page), target.query);
        self.scroll = target.offsets;
        self.scroll.insert(Zone::Side, sidebar);
        // Only restore content belonging to this project. Modal and menu
        // scroll positions are local to their individual sheets.
        self.scroll
            .retain(|z, _| matches!(z, Zone::Side | Zone::Main | Zone::Details | Zone::Diff));
        self.notice.clear();
        if page.hub() {
            self.hub.clear();
            for (i, p) in self
                .projects
                .iter()
                .enumerate()
                .filter(|(_, p)| p.archived == (page == Page::Archived))
            {
                self.hub.insert(
                    p.id.clone(),
                    Summary::load(p, (i == self.selected).then_some(&self.history.state)),
                );
            }
        }
        let offset = self.offset(Zone::Diff);
        self.update_selection();
        if page == Page::Timeline {
            if let Some(timeline::Key::Entry(id)) = self.timeline.expanded {
                if self.history.entry(id).is_some_and(library::is_version) {
                    self.request_diff(id, -1)
                }
            }
        }
        self.scroll_to(Zone::Diff, offset);
        self.changed();
    }
    pub fn event(&mut self, kind: &str, detail: &str) {
        if let Some(project) = self.projects.get_mut(self.selected) {
            project.events.push(ProjectEvent {
                id: stamp(),
                time: now(),
                kind: kind.into(),
                detail: detail.into(),
                session: self.session.clone(),
            });
            self.save();
        }
    }
    pub fn save(&mut self) {
        if let Some(p) = self.projects.get_mut(self.selected) {
            p.updated_at = Some(now());
            if let Err(e) = p.save() {
                self.fail(translated_format!(
                    "项目保存失败。{e}",
                    "Could not save project. {e}"
                ))
            }
        }
        self.timeline_rows();
        self.changed();
    }
    pub fn create(&mut self, title: &str, interval: u64) -> Result<(), String> {
        if title.trim().is_empty() || self.locked() {
            return Err(crate::lang::t(
                "请先结束录制和后台操作，并填写项目名称。",
                "Stop recording, wait for background work and enter a project name.",
            )
            .into());
        }
        let mut p = Project {
            id: stamp(),
            title: title.trim().to_owned(),
            created_at: Some(now()),
            updated_at: Some(now()),
            ..Default::default()
        };
        p.set_interval(interval)?;
        p.save().map_err(|e| e.to_string())?;
        self.projects.insert(0, p);
        self.activate(0);
        Ok(())
    }
    pub fn archive(&mut self, index: usize) -> Result<(), String> {
        if self.locked() {
            return Err(crate::lang::t(
                "请先停止录制并等待后台操作完成。",
                "Stop recording and wait for background work to finish.",
            )
            .into());
        }
        let p = self
            .projects
            .get_mut(index)
            .ok_or(crate::lang::t("找不到项目。", "Project not found."))?;
        let mut updated = p.clone();
        updated.archived = !p.archived;
        updated.events.push(ProjectEvent {
            id: stamp(),
            time: now(),
            kind: if updated.archived {
                "project.archived"
            } else {
                "project.restored"
            }
            .into(),
            detail: String::new(),
            session: None,
        });
        updated.updated_at = Some(now());
        updated.save().map_err(|e| e.to_string())?;
        *p = updated;
        let page = if self.page.hub() {
            self.page
        } else {
            Page::Projects
        };
        if self.selected == index && self.projects[index].archived {
            self.activate(self.projects.iter().position(|p| !p.archived).unwrap_or(0));
        }
        self.navigate(page);
        Ok(())
    }
    pub fn delete_project(&mut self, index: usize) -> Result<(), String> {
        if self.locked() {
            return Err(crate::lang::t(
                "请先停止录制并等待后台操作完成。",
                "Stop recording and wait for background work to finish.",
            )
            .into());
        }
        let dir = self
            .projects
            .get(index)
            .ok_or(crate::lang::t("项目不存在", "Project not found"))?
            .dir();
        let folder = dir.join("Managed");
        if folder.exists() && !fs::read_dir(&folder).is_ok_and(|mut items| items.next().is_none()) {
            return Err(crate::lang::t(
                "请先移出托管文件，再删除项目。",
                "Move managed documents before deleting this project.",
            )
            .into());
        }
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
        self.projects.remove(index);
        self.activate(self.projects.iter().position(|p| !p.archived).unwrap_or(0));
        self.navigate(Page::Projects);
        Ok(())
    }
    pub fn import(&mut self, file: &str) -> Result<(), String> {
        if self.locked() {
            return Err(crate::lang::t(
                "请先停止录制，再导入归档。",
                "Stop recording before importing an archive.",
            )
            .into());
        }
        fs::create_dir_all(root()).map_err(|e| e.to_string())?;
        let state =
            essay_history::run(&root(), "import-windows", file).map_err(|e| e.to_string())?;
        let project = Project::load(&root().join(state.message))?;
        let has_heic = project
            .frames
            .iter()
            .any(|f| f.file.to_lowercase().ends_with(".heic") && f.preview.is_none());
        self.projects.insert(0, project);
        self.activate(0);
        if has_heic {
            self.message(crate::lang::t(
                "已保留 HEIC 原件。部分设备需要安装系统 HEIF 扩展才能预览。",
                "HEIC originals retained. Previewing may require the system HEIF extension.",
            ))
        }
        Ok(())
    }
}

impl App {
    pub fn refresh_summary(&mut self) {
        if let Some(p) = self.projects.get(self.selected) {
            self.hub
                .insert(p.id.clone(), Summary::load(p, Some(&self.history.state)));
        }
    }
}
