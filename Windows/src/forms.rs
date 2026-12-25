use super::*;
use shell::PickFile;

impl App {
    pub fn open_panel(&mut self, panel: Panel) {
        self.focus = None;
        self.scroll_to(Zone::Modal, 0.);
        self.scroll_to(Zone::Report, 0.);
        match panel {
            Panel::New => {
                self.form.seconds = 60;
                self.set(Field::Title, "");
                self.focus = Some(Field::Title);
            }
            Panel::Rename(i) => {
                if let Some(p) = self.projects.get(i) {
                    self.set(Field::Title, p.title.clone());
                    self.focus = Some(Field::Title);
                }
            }
            Panel::Interval => {
                self.set(Field::Seconds, self.form.seconds.to_string());
                self.focus = Some(Field::Seconds);
            }
            Panel::Profile => self.prepare_author(),
            Panel::Frame(i) => {
                let Some(frame) = self.project().and_then(|p| p.frames.get(i)) else {
                    return;
                };
                self.set(Field::Note, frame.note.clone());
            }
            Panel::Options => {
                if self.running && !self.paused {
                    return;
                }
                self.form.seconds = self.project().map_or(60, Project::interval_seconds);
                self.form.options_tab = 0;
                self.form.options_tools = self.ai.consent.clone();
                self.set(Field::AiQuery, "");
                self.form.options = self.privacy.clone();
                self.form.target = self.targets.clone();
                self.refresh_targets();
                for (i, value) in self.privacy.rect.into_iter().enumerate() {
                    self.set(Field::Mask(i), value.to_string());
                }
            }
            Panel::Policy => {
                self.form.pending = None;
                let settings = self.history.state.policy.clone();
                self.form.mode = usize::from(settings.mode == "versions");
                self.form.automatic = settings.automatic;
                self.set(Field::Excluded, settings.exclude);
                self.set(Field::Quota, settings.quota.to_string());
            }
            Panel::Storage => {
                self.set(Field::Keep, "10");
                self.submit("storage", "");
            }
            Panel::Activity => {
                self.ai.page = 0;
                let activity = &self.history.state.activity;
                if let Some(visit) = activity
                    .visits
                    .iter()
                    .find(|v| essay_history::disclosure::needs_reason(v))
                {
                    self.ai.focus = visit.id;
                    self.ai.expanded.insert(visit.observation.tool.clone());
                } else {
                    self.ai.focus = 0;
                }
            }
            Panel::Note(_) => {
                self.set(Field::Body, "");
                self.focus = Some(Field::Body);
            }
            Panel::Citation(id) => {
                let Some(src) = self.history.source(id) else {
                    return;
                };
                let c = src.citation.clone();
                for (i, text) in [c.title, c.author, c.date, c.publisher, c.location, c.url]
                    .into_iter()
                    .enumerate()
                {
                    self.set(Field::Citation(i), text)
                }
            }
            Panel::Associate(_) => {
                self.set(Field::Associate, "");
            }
            Panel::Video | Panel::Storyboard => {
                self.form.resolution = 0;
                self.form.duration = 1;
                self.form.marks = true;
                self.form.grid = 1;
                self.form.format = 0;
                self.form.language = 0;
                self.form.output = None;
            }
            Panel::Compare => {
                self.form.change_view = ChangeView::Edits;
                self.form.full_paragraphs = false;
                self.scroll_to(Zone::Diff, 0.);
            }
            Panel::Reader => {
                for id in [Field::PageQuery, Field::Annotation, Field::Excerpt] {
                    self.set(id, "");
                }
                self.scroll_to(Zone::Reader, 0.);
            }
            Panel::Report => {
                let Some(project) = self.project().cloned() else {
                    return;
                };
                self.form.report = report::Options::new(&project, &self.history.state);
                self.form.report_group = 5;
                self.fields
                    .retain(|key, _| !matches!(key, Field::Omission(_) | Field::GapReason(_)));
                self.scroll_to(Zone::ReportVisits, 0.);
                for id in [Field::Alias, Field::Byline, Field::Redactions] {
                    self.set(id, "")
                }
                if let Ok(saved) = essay_history::coverage::load_gap_reasons(&project.dir()) {
                    let gaps = self.report_gap_rows();
                    for (i, row) in gaps.iter().enumerate() {
                        self.set(
                            Field::GapReason(i),
                            saved.get(&row.key).cloned().unwrap_or_default(),
                        );
                    }
                }
            }
            _ => {}
        }
        self.panels.push(panel);
        self.changed()
    }
    pub fn close_panel(&mut self) {
        let previous = self.panels.pop();
        self.focus = None;
        match previous {
            Some(Panel::Profile | Panel::Welcome(_)) => {
                let _ = fs::remove_file(appearance::draft());
                self.reset_images = true;
            }
            Some(Panel::Statement) => self.clear_editor(),
            Some(Panel::Picture) => {
                self.editor.picture = None;
                self.reset_images = true;
            }
            Some(Panel::Paragraphs) => self.editor.paragraphs.clear(),
            Some(Panel::Options) => self.set(Field::AiQuery, ""),
            Some(Panel::Reader) => {
                self.report_preview = Default::default();
                self.reader = Default::default();
                self.reset_images = true;
            }
            Some(Panel::Compare) => {
                self.scroll_to(Zone::Diff, 0.);
                if self.page == Page::Timeline {
                    if let Some(timeline::Key::Entry(id)) = self.timeline.expanded {
                        self.request_diff(id, -1)
                    }
                } else {
                    self.update_selection()
                }
            }
            Some(Panel::Report) => {
                self.fields
                    .retain(|key, _| !matches!(key, Field::Omission(_) | Field::GapReason(_)));
                self.form.report = Default::default();
                self.thumbnails = Default::default();
            }
            Some(Panel::Policy) => self.form.pending = None,
            _ => {}
        }
        self.changed()
    }
    pub fn wizard(&mut self, amount: i8) {
        if let Some(Panel::Welcome(step)) = self.panels.last_mut() {
            *step = step.saturating_add_signed(amount).min(3);
        }
        self.focus = None;
    }
    pub fn save_panel(&mut self, hwnd: HWND) -> Result<(), String> {
        let Some(panel) = self.panel() else {
            return Ok(());
        };
        match panel {
            Panel::Welcome(_) | Panel::Profile => return self.save_author(true),
            Panel::New => {
                let title = self.field(Field::Title).to_owned();
                self.create(&title, self.form.seconds)?;
            }
            Panel::Rename(i) => {
                let title = self.field(Field::Title).trim().to_string();
                if title.is_empty() || self.locked() {
                    return Err(crate::lang::t(
                        "请输入项目名称，并等待当前操作完成。",
                        "Enter a project name and wait for the current task to finish.",
                    )
                    .into());
                }
                let p = self
                    .projects
                    .get_mut(i)
                    .ok_or(crate::lang::t("未找到项目。", "Project not found."))?;
                let mut copy = p.clone();
                copy.title = title;
                copy.updated_at = Some(now());
                copy.save().map_err(|e| e.to_string())?;
                *p = copy;
            }
            Panel::Interval => {
                let value = self
                    .field(Field::Seconds)
                    .trim()
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (5..=3600).contains(n))
                    .ok_or(crate::lang::t(
                        "请输入 5 至 3600 秒。",
                        "Enter 5–3600 seconds.",
                    ))?;
                self.form.seconds = value;
            }
            Panel::Options => {
                if (self.running && !self.paused) || self.capture_worker.pending() {
                    return Err(crate::lang::t("请先暂停录制，等待截图完成后再更改设置。","Pause recording and wait for the current screenshot before changing settings.").into());
                }
                self.check_mask()?;
                self.form.target.selected()?;
                if self.form.options_tools != self.ai.consent {
                    self.update_ai_consent(self.form.options_tools.clone())?;
                }
                let p = self
                    .projects
                    .get_mut(self.selected)
                    .ok_or(crate::lang::t("请先选择项目。", "Select a project."))?;
                if self.form.seconds != p.interval_seconds() {
                    let mut copy = p.clone();
                    copy.set_interval(self.form.seconds)?;
                    copy.save().map_err(|e| e.to_string())?;
                    *p = copy;
                }
                self.cancel_capture();
                self.privacy = self.form.options.clone();
                self.targets = self.form.target.clone();
            }
            Panel::Policy => {
                let quota = self
                    .field(Field::Quota)
                    .trim()
                    .parse::<i64>()
                    .ok()
                    .filter(|n| (0..=1_048_576).contains(n))
                    .ok_or(crate::lang::t(
                        "版本库容量应为 0 至 1,048,576 MiB。",
                        "Enter a storage limit of 0–1,048,576 MiB.",
                    ))?;
                let policy = essay_history::Policy {
                    mode: if self.form.mode == 1 {
                        "versions"
                    } else {
                        "index"
                    }
                    .into(),
                    exclude: self.field(Field::Excluded).to_owned(),
                    automatic: self.form.automatic,
                    quota,
                };
                if let Some(path) = &self.form.pending {
                    if self.running {
                        return Err(crate::lang::t(
                            "请先停止录制再切换工作空间。",
                            "Stop recording before switching workspaces.",
                        )
                        .into());
                    }
                    self.submit(
                        "connect",
                        serde_json::json!({"path":path,"policy":policy}).to_string(),
                    );
                } else {
                    self.submit(
                        "policy",
                        serde_json::to_string(&policy).map_err(|e| e.to_string())?,
                    );
                }
            }
            Panel::Note(prompt) => {
                let text = self.field(Field::Body).trim();
                if text.is_empty() {
                    return Err(crate::lang::t("请输入内容。", "Enter some text.").into());
                }
                let (op, arg) = match prompt {
                    Prompt::Link => ("link", text.to_owned()),
                    Prompt::Note(id) => ("note", format!("{id}\n{text}")),
                };
                if op == "link" && !text.starts_with("http://") && !text.starts_with("https://") {
                    return Err(crate::lang::t(
                        "请输入完整的 HTTP 或 HTTPS 网址。",
                        "Enter a complete HTTP or HTTPS address.",
                    )
                    .into());
                }
                self.submit(op, arg);
            }
            Panel::Citation(id) => {
                let get = |i| self.field(Field::Citation(i)).trim().to_string();
                let value = essay_history::Citation {
                    title: get(0),
                    author: get(1),
                    date: get(2),
                    publisher: get(3),
                    location: get(4),
                    url: get(5),
                };
                self.submit(
                    "citation",
                    format!(
                        "{id}\n{}",
                        serde_json::to_string(&value).map_err(|e| e.to_string())?
                    ),
                );
            }
            Panel::Statement
            | Panel::Picture
            | Panel::Activity
            | Panel::Paragraphs
            | Panel::AttachFrame => return Ok(()),
            Panel::Report => {
                self.compose()?;
                return Ok(());
            }
            Panel::Video | Panel::Storyboard => {
                self.export_media(hwnd, panel)?;
                return Ok(());
            }
            Panel::Confirm(which) => {
                self.close_panel();
                return self.confirm(hwnd, which);
            }
            _ => {}
        }
        self.close_panel();
        Ok(())
    }
    fn confirm(&mut self, hwnd: HWND, which: Confirm) -> Result<(), String> {
        match which {
            Confirm::DeleteProject(i) => self.delete_project(i)?,
            Confirm::DeleteFrame(i) => {
                if self.export.is_some() {
                    return Err(
                        crate::lang::t("请等待导出完成。", "Wait for export to finish.").into(),
                    );
                }
                let current = self.panel() == Some(Panel::Frame(i));
                if current {
                    self.close_panel()
                }
                let p = self
                    .projects
                    .get_mut(self.selected)
                    .ok_or(crate::lang::t("未找到项目。", "Project not found."))?;
                if i >= p.frames.len() {
                    return Ok(());
                }
                p.delete_frame(i).map_err(|e| e.to_string())?;
                let count = p.frames.len();
                self.timeline_rows();
                self.reset_images = true;
                if current && count > 0 {
                    self.open_panel(Panel::Frame(i.min(count - 1)))
                }
            }
            Confirm::DeleteExcluded => {
                if self.export.is_some() {
                    return Err(
                        crate::lang::t("请等待导出完成。", "Wait for export to finish.").into(),
                    );
                }
                self.projects[self.selected].remove_excluded()?;
                self.filter = 0;
                self.reset_images = true;
            }
            Confirm::Managed => {
                if !self.running {
                    self.submit("managed", "")
                }
            }
            Confirm::Unbind => {
                if !self.running {
                    self.submit("unbind", "")
                }
            }
            Confirm::CopyFiles => {
                let paths = std::mem::take(&mut self.form.batch);
                self.add_batch(true, paths);
            }
            Confirm::Remove(id) => self.submit("remove-reference", format!("{id}\n")),
            Confirm::Archive => {
                if self.locked() {
                    return Err(crate::lang::t(
                        "请先结束录制并等待当前操作完成。",
                        "Stop recording and wait for the current task to finish.",
                    )
                    .into());
                }
                if let Some(path) = shell::one(hwnd, PickFile::Save("essay recording.zip"))? {
                    self.submit("archive", path);
                }
            }
            Confirm::Prune => {
                if !self.running {
                    self.submit(
                        "prune",
                        format!("{}\n{}", self.field(Field::Keep).trim(), self.form.token),
                    )
                }
            }
            Confirm::DiscardPage(page) => self.change_page(page, true),
            Confirm::DiscardNote | Confirm::LeaveReader => self.close_panel(),
        }
        Ok(())
    }
}
