use super::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Page {
    #[default]
    Capture,
    Timeline,
    Files,
    Research,
    Export,
    Projects,
    Archived,
}
impl Page {
    pub fn hub(self) -> bool {
        matches!(self, Self::Projects | Self::Archived)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Welcome(u8),
    Profile,
    Update,
    New,
    Rename(usize),
    Interval,
    Options,
    Frame(usize),
    Policy,
    Storage,
    Activity,
    Statement,
    Picture,
    Paragraphs,
    AttachFrame,
    Note(Prompt),
    Citation(i64),
    Associate(i64),
    Compare,
    Reader,
    Video,
    Storyboard,
    Report,
    Confirm(Confirm),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    Link,
    Note(i64),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    DeleteProject(usize),
    DeleteFrame(usize),
    DeleteExcluded,
    Managed,
    CopyFiles,
    Unbind,
    Remove(i64),
    Archive,
    Prune,
    DiscardPage(u32),
    LeaveReader,
    DiscardNote,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    OptionsTab,
    Display,
    Scope,
    Window,
    Exclude,
    Mask,
    Interval,
    Filter,
    Category,
    Session,
    Policy,
    FileMode,
    Version,
    Base,
    Current,
    Resolution,
    Duration,
    Grid,
    Language,
    Format,
    Avatar,
    AiPurpose,
    AiStatus,
    AiVersion,
    AiSource,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    Automatic,
    Smart,
    Index,
    Details,
    FullParagraphs,
    AllHistory,
    Watermark,
    Sessions,
    Foreground,
    Appendix,
    PreviousNotes,
    Names,
    Diffs,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    All,
    None,
    Invert,
    Frame(usize),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popup {
    Project(usize),
    More,
    Screenshots,
    Folder,
    Version(i64),
    Source(i64),
    Add,
    File(usize),
    Frame(usize),
    Pick(Pick),
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Action {
    #[default]
    None,
    Consent(consent::Command),
    Focus(Field),
    Menu(Popup),
    Dismiss,
    Back,
    Next,
    Save,
    Clear(Field),
    CloseNotice,
    ClearError,
    Open(Panel),
    Go(Page),
    Choose(Pick, usize),
    Toggle(Toggle),
    Import,
    Select(usize),
    Archive(usize),
    Folder,
    PickPhoto(bool),
    Start,
    Pause,
    Stop,
    Capture,
    RefreshTargets,
    MaskDrag,
    ChatDrag,
    Ai(activity_editor::Command),
    Update(updates::Command),
    SelectFrames(Selection),
    SaveNote,
    FrameStep(usize),
    Expand(timeline::Key),
    Older,
    Jump(i64),
    Bind,
    AddFiles {
        managed: bool,
        folder: bool,
    },
    Run(&'static str, String),
    File(usize),
    Reveal(usize),
    Source(i64),
    Compare(i64),
    ShowChanges(ChangeView),
    Restore(i64),
    Copy(String),
    Visit(i64),
    Read(i64, u32),
    ReadPage(u32),
    Ocr,
    FindPage,
    HideText,
    Excerpt,
    Zoom,
    IndexPage,
    Annotate,
    IndexPdf(i64),
    SaveReport,
    UseAuthor,
    ReportItem(report::Item),
    ReportGroup(usize),
    ReportFocus(i64),
    ReportVisit(i64),
    ReportLanguage(usize),
    ReportAll(bool),
    Exported(bool),
}
impl Action {
    pub fn when(self, available: bool) -> Self {
        if available {
            self
        } else {
            Self::None
        }
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ChangeView {
    #[default]
    Edits,
    Before,
    After,
}
#[derive(Default)]
pub struct Form {
    pub author: appearance::Author,
    pub new_photo: bool,
    pub seconds: u64,
    pub options_tab: usize,
    pub options_tools: activity::Consent,
    pub options: privacy::Privacy,
    pub apps: Vec<String>,
    pub target: privacy::Targets,
    pub pending: Option<String>,
    pub mode: usize,
    pub automatic: bool,
    pub batch: Vec<PathBuf>,
    pub version: i64,
    pub base: i64,
    pub change_view: ChangeView,
    pub full_paragraphs: bool,
    pub token: String,
    pub resolution: usize,
    pub duration: usize,
    pub grid: usize,
    pub language: usize,
    pub format: usize,
    pub marks: bool,
    pub report_group: usize,
    pub report: report::Options,
    pub output: Option<PathBuf>,
}

use shell::PickFile;
impl App {
    pub fn perform(&mut self, hwnd: HWND, action: Action) -> Result<(), String> {
        self.changed();
        if let Action::Consent(cmd) = action {
            return self.agreement(hwnd, cmd);
        }
        if self.gate.browser_setup {
            if action == Action::Dismiss {
                self.gate.browser_setup = false;
            }
            return Ok(());
        }
        if action == Action::ClearError {
            self.error.clear();
            return Ok(());
        }
        if !self.gate.ready() {
            return Ok(());
        }
        if self.gate.reading.is_some() {
            if action == Action::Dismiss {
                return self.agreement(hwnd, consent::Command::Read(3));
            }
            return Ok(());
        }
        if self.history.archiving() || self.report_job.is_some() || self.editor.working() {
            return Ok(());
        }
        match action {
            Action::Consent(_)
            | Action::None
            | Action::Menu(_)
            | Action::MaskDrag
            | Action::ChatDrag => {}
            Action::Update(command) => self.update_command(hwnd, command)?,
            Action::Ai(command) => self.ai_action(hwnd, command)?,
            Action::ShowChanges(view) => {
                self.form.change_view = view;
                self.scroll_to(Zone::Diff, 0.);
            }
            Action::Focus(id) => self.focus = Some(id),
            Action::Clear(id) => {
                self.set_field(id, String::new());
                self.focus = Some(id)
            }
            Action::CloseNotice => self.notice.clear(),
            Action::ClearError => self.error.clear(),
            Action::Open(panel) => self.open_panel(panel),
            Action::Dismiss => match self.panel() {
                Some(Panel::Video | Panel::Storyboard) if self.export.is_some() => return Ok(()),
                Some(Panel::Statement) if self.editor.dirty => {
                    self.open_panel(Panel::Confirm(Confirm::DiscardNote))
                }
                Some(Panel::Welcome(0)) => self.save_author(false)?,
                Some(Panel::Welcome(_)) => self.wizard(-1),
                Some(Panel::Frame(_)) => {
                    self.save_note();
                    self.close_panel();
                }
                Some(Panel::Reader)
                    if self.reader.reference
                        && (!self.field(Field::Annotation).is_empty()
                            || !self.field(Field::Excerpt).is_empty()) =>
                {
                    self.open_panel(Panel::Confirm(Confirm::LeaveReader))
                }
                _ => self.close_panel(),
            },
            Action::Back => self.wizard(-1),
            Action::Next => {
                if self.panel() == Some(Panel::Welcome(3)) {
                    self.save_author(true)?
                } else {
                    self.wizard(1)
                }
            }
            Action::Save => self.save_panel(hwnd)?,
            Action::Go(page) => self.navigate(page),
            Action::Select(i) => {
                if self.projects.get(i).is_none() {
                    return Ok(());
                }
                if self.selected == i {
                    self.navigate(Page::Capture);
                    self.filter = 0;
                } else if !self.locked() {
                    self.activate(i)
                }
            }
            Action::Archive(i) => self.archive(i)?,
            Action::Import => {
                if let Some(file) = shell::one(hwnd, PickFile::Zip)? {
                    self.import(&file)?
                }
            }
            Action::Folder => {
                if let Some(p) = self.project() {
                    shell::folder(&p.dir(), false)?
                }
            }
            Action::PickPhoto(library) => {
                if let Some(path) = shell::one(hwnd, PickFile::Photo(library))? {
                    appearance::select(Path::new(&path))?;
                    self.form.author.has_picture = true;
                    self.form.new_photo = true;
                    self.reset_images = true;
                }
            }
            Action::Choose(pick, id) => self.choose(pick, id)?,
            Action::Toggle(option) => self.toggle(option),
            Action::Start => self.start()?,
            Action::Pause => {
                if self.paused {
                    self.start()?
                } else {
                    self.pause("")
                }
            }
            Action::Stop => self.stop(),
            Action::Capture => {
                if self.project().is_some_and(|p| !p.archived) {
                    self.capture(false)
                }
            }
            Action::RefreshTargets => self.refresh_targets(),
            Action::SelectFrames(s) => self.selection(s),
            Action::SaveNote => self.save_note(),
            Action::FrameStep(i) => {
                self.save_note();
                self.close_panel();
                self.open_panel(Panel::Frame(i));
            }
            Action::Expand(key) => self.expand_row(key),
            Action::Older => self.timeline.limit += 250,
            Action::Jump(id) => self.jump(id),
            Action::Bind => {
                if !self.running {
                    if let Some(folder) = shell::one(hwnd, PickFile::Folder)? {
                        self.open_panel(Panel::Policy);
                        self.form.pending = Some(folder);
                    }
                }
            }
            Action::AddFiles { managed, folder } => {
                let selection = shell::pick(
                    hwnd,
                    if folder {
                        PickFile::Folder
                    } else {
                        PickFile::Files
                    },
                )?;
                if selection.is_empty() {
                    return Ok(());
                }
                let paths = shell::expand(selection, managed)?;
                if managed {
                    self.form.batch = paths;
                    self.open_panel(Panel::Confirm(Confirm::CopyFiles));
                } else {
                    self.add_batch(false, paths)
                }
            }
            Action::Run(op, arg) => self.submit(op, arg),
            Action::File(i) => self.file_select(i),
            Action::Reveal(i) => {
                let dir = Path::new(&self.history.state.root);
                if let Some(file) = self.history.state.files.get(i) {
                    let path = dir.join(&file.name);
                    if !path.starts_with(dir)
                        || Path::new(&file.name)
                            .components()
                            .any(|v| !matches!(v, std::path::Component::Normal(_)))
                    {
                        return Err(crate::lang::t(
                            "无效的工作空间路径。",
                            "Invalid workspace path.",
                        )
                        .into());
                    }
                    shell::folder(&path, true)?
                } else {
                    shell::folder(dir, false)?
                }
            }
            Action::Source(id) => self.source_select(id),
            Action::Compare(id) => self.compare(id),
            Action::Restore(id) => {
                let entry = self
                    .history
                    .entry(id)
                    .ok_or(crate::lang::t("未找到该版本。", "Version not found."))?;
                let name = file_title(&entry.name);
                if let Some(file) = shell::one(hwnd, PickFile::Save(name))? {
                    self.submit("restore", format!("{id}\n{file}"))
                }
            }
            Action::Copy(text) => {
                shell::clipboard(hwnd, &text)?;
                self.message(crate::lang::t("已复制。", "Copied."));
            }
            Action::Visit(id) => {
                let link = &self
                    .history
                    .entry(id)
                    .ok_or(crate::lang::t("未找到资料。", "Source not found."))?
                    .name;
                if !link.starts_with("https://") && !link.starts_with("http://")
                    || link.contains(['\0', '\\', '"'])
                    || link.contains(char::is_whitespace)
                {
                    return Err(crate::lang::t(
                        "仅可打开有效的网页链接。",
                        "Only valid web links can be opened.",
                    )
                    .into());
                }
                shell::open(hwnd, link)?
            }
            Action::Read(id, page) => self.read_item(id, page)?,
            Action::ReadPage(page) => self.change_page(page, false),
            Action::Ocr => {
                if !self.field(Field::Annotation).is_empty() {
                    return Err(crate::lang::t(
                        "请先保存或清空当前批注。",
                        "Save or clear the annotation first.",
                    )
                    .into());
                }
                self.reader.start(self.reader.page, true);
            }
            Action::HideText => self.reader.show_text = false,
            Action::FindPage => {
                let query = self.field(Field::PageQuery).trim().to_lowercase();
                let pages = &self.reader.pages;
                let next = pages
                    .iter()
                    .filter(|p| p.page > self.reader.page as i64)
                    .chain(pages.iter().filter(|p| p.page <= self.reader.page as i64))
                    .find(|p| p.text.to_lowercase().contains(&query))
                    .ok_or(crate::lang::t(
                        "未找到匹配的文字。扫描件可按页识别。",
                        "Text not found. Try recognizing text on this page.",
                    ))?;
                let target = next.page as u32;
                if self.reader.page != target {
                    self.change_page(target, false)
                }
                self.reader.show_text = true;
                self.scroll_to(Zone::Details, 0.);
                self.focus = Some(Field::PageQuery);
            }
            Action::Excerpt => {
                let value = self.reader.text().trim().to_string();
                if value.is_empty() {
                    return Err(crate::lang::t(
                        "此页没有可提取的文字，可尝试识别当前页。",
                        "No extractable text. Try recognizing text on this page.",
                    )
                    .into());
                }
                if self.reader.reference {
                    self.set(Field::Excerpt, value);
                    self.focus = Some(Field::Excerpt);
                } else {
                    shell::clipboard(hwnd, &value)?;
                }
                self.reader.show_text = true;
            }
            Action::Zoom => {
                self.reader.zoom = !self.reader.zoom;
                self.scroll_to(Zone::Reader, 0.);
            }
            Action::IndexPage => self.save_annotation(true)?,
            Action::Annotate => self.save_annotation(false)?,
            Action::IndexPdf(id) => self.index_pdf(id)?,
            Action::SaveReport => {
                if self.panel() != Some(Panel::Reader)
                    || self.reader.id != 0
                    || self.reader.image.is_none()
                    || self.reader.data.is_empty()
                {
                    return Err(crate::lang::t(
                        "请先检查 PDF 预览。",
                        "Review the PDF preview first.",
                    )
                    .into());
                }
                let title = if self.form.report.note_ids().is_empty()
                    && self.form.report.appendix.is_empty()
                {
                    crate::lang::t("写作过程报告.pdf", "Writing process report.pdf")
                } else {
                    crate::lang::t(
                        "写作过程与 AI 使用说明.pdf",
                        "Writing process and AI use.pdf",
                    )
                };
                if let Some(path) = shell::one(hwnd, PickFile::Save(title))? {
                    self.report_preview.save(Path::new(&path)).map_err(|e| {
                        translated_format!(
                            "请换一个文件名，已有 PDF 不会被覆盖。{e}",
                            "Choose a new file name. Existing PDFs are kept. {e}"
                        )
                    })?;
                    self.close_panel();
                    self.close_panel();
                    self.message(crate::lang::t(
                        "中英文 PDF 已保存。",
                        "Chinese and English PDFs saved.",
                    ));
                }
            }
            Action::ReportLanguage(index) if index < 2 => {
                self.report_language = index;
                self.reader = reader::Reader::report(self.report_preview.documents[index].clone());
                self.scroll_to(Zone::Reader, 0.);
                self.reset_images = true;
            }
            Action::ReportLanguage(_) => {}
            Action::ReportAll(add) => {
                use report::Item;
                if self.form.report_group == 5 {
                    if let Some(p) = self.project() {
                        self.form.report = report::Options::new(p, &self.history.state);
                    }
                } else if self.form.report_group == 0 {
                    self.form
                        .report
                        .selected
                        .retain(|item| !matches!(item, Item::Version(_)));
                    if add {
                        self.form.report.selected.extend(
                            self.history
                                .state
                                .entries
                                .iter()
                                .filter(|e| essay_history::ai::is_version(e))
                                .map(|e| Item::Version(e.id)),
                        );
                    }
                } else if self.form.report_group == 3 {
                    let count = self.project().map_or(0, |p| p.frames.len());
                    self.form
                        .report
                        .selected
                        .retain(|item| !matches!(item, Item::Picture(_)));
                    if add {
                        let report = &mut self.form.report;
                        report.selected.extend(
                            (0..count)
                                .filter(|i| !report.protected.contains(i))
                                .map(Item::Picture),
                        );
                    }
                }
            }
            Action::UseAuthor => self.set(Field::Byline, self.author.name.clone()),
            Action::ReportVisit(id) => {
                let previous = &self.form.report.appendix;
                self.form.report.appendix = report::intervals(&self.history.state)
                    .into_iter()
                    .filter(|pair| previous.contains(pair) != (pair.0 == id))
                    .collect();
            }
            Action::ReportFocus(id) => {
                self.form.report.focus = id;
                self.scroll_to(Zone::Report, 0.);
            }
            Action::ReportItem(item) => {
                if let report::Item::Picture(i) = item {
                    if self.form.report.protected.contains(&i) {
                        return Ok(());
                    }
                }
                if !self.form.report.selected.insert(item) {
                    self.form.report.selected.remove(&item);
                }
                if matches!(item, report::Item::Note(_, _)) {
                    self.form.report.normalize_focus(&self.history.state);
                }
            }
            Action::ReportGroup(group) => {
                self.focus = None;
                if group == 6 {
                    return self.review_report(true);
                }
                self.form.report_group = group;
                self.scroll_to(Zone::Report, 0.);
                self.scroll_to(Zone::Modal, 0.);
            }
            Action::Exported(open) => {
                if let Some(path) = &self.form.output {
                    if open && path.is_file() {
                        shell::open(hwnd, &path.to_string_lossy())?
                    } else {
                        shell::folder(path, path.is_file())?
                    }
                }
            }
        }
        Ok(())
    }
    fn selection(&mut self, selection: Selection) {
        let Some(p) = self.projects.get_mut(self.selected) else {
            return;
        };
        for (i, f) in p.frames.iter_mut().enumerate() {
            f.included = match selection {
                Selection::All => true,
                Selection::None => false,
                Selection::Invert => !f.included,
                Selection::Frame(id) => {
                    if id == i {
                        !f.included
                    } else {
                        f.included
                    }
                }
            };
        }
        self.save()
    }
    fn save_note(&mut self) {
        if let Some(Panel::Frame(i)) = self.panel() {
            let note = self.field(Field::Note).to_owned();
            if let Some(f) = self
                .projects
                .get_mut(self.selected)
                .and_then(|p| p.frames.get_mut(i))
            {
                if f.note != note {
                    f.note = note;
                    self.save();
                }
            }
        }
    }
    fn toggle(&mut self, t: Toggle) {
        let o = &mut self.form;
        match t {
            Toggle::Smart => o.options.smart = !o.options.smart,
            Toggle::Index => {
                self.timeline.index = !self.timeline.index;
                self.timeline_rows();
                self.scroll_to(Zone::Main, 0.)
            }
            Toggle::Details => self.library.details = !self.library.details,
            Toggle::FullParagraphs => {
                o.full_paragraphs = !o.full_paragraphs;
                self.scroll_to(Zone::Diff, 0.);
            }
            Toggle::AllHistory => {
                self.library.all = !self.library.all;
                self.scroll_to(Zone::Main, 0.);
                self.update_selection();
            }
            Toggle::Automatic => o.automatic = !o.automatic,
            Toggle::Watermark => o.marks = !o.marks,
            Toggle::Foreground => o.report.apps = !o.report.apps,
            Toggle::Sessions => o.report.sessions = !o.report.sessions,
            Toggle::Appendix => {
                let all = report::intervals(&self.history.state);
                o.report.appendix = if o.report.appendix != all {
                    all
                } else {
                    vec![]
                };
            }
            Toggle::PreviousNotes => {
                o.report.previous = !o.report.previous;
                o.report.normalize_focus(&self.history.state);
            }
            Toggle::Names => o.report.names = !o.report.names,
            Toggle::Diffs => o.report.diffs = !o.report.diffs,
        }
    }
    pub fn sessions(&self) -> Vec<(String, String)> {
        let mut items = vec![(
            String::new(),
            crate::lang::t("全部会话", "All Sessions").to_owned(),
        )];
        if let Some(p) = self.project() {
            for e in p
                .events
                .iter()
                .rev()
                .filter(|e| e.kind == "session.started")
            {
                if let Some(id) = &e.session {
                    items.push((id.clone(), display_time(&e.time)))
                }
            }
        }
        items
    }
    fn choose(&mut self, picker: Pick, i: usize) -> Result<(), String> {
        let f = &mut self.form;
        match picker {
            Pick::OptionsTab => {
                f.options_tab = i;
                self.focus = None;
                self.scroll_to(Zone::Modal, 0.);
            }
            Pick::Display => {
                if let Some(s) = f.target.screens.get(i) {
                    f.target.screen = s.0.clone();
                }
            }
            Pick::Scope => {
                f.target.scope = i;
            }
            Pick::Window => {
                if let Some(w) = f.target.windows.get(i) {
                    f.target.window = w.0.clone();
                }
            }
            Pick::Exclude => {
                if let Some(app) = f.apps.get(i) {
                    f.options.exclude = app.clone();
                }
            }
            Pick::Mask => {
                f.options.preset = i;
            }
            Pick::Interval => {
                if let Some(s) = CAPTURE_INTERVALS_SECONDS.get(i) {
                    f.seconds = *s
                } else {
                    self.open_panel(Panel::Interval)
                }
            }
            Pick::Filter => {
                self.filter = i;
                self.scroll_to(Zone::Main, 0.)
            }
            Pick::Category | Pick::Session => {
                if picker == Pick::Category {
                    self.timeline.filter = i
                } else if let Some((id, _)) = self.sessions().get(i) {
                    self.timeline.session = id.clone()
                }
                self.timeline.limit = 250;
                self.timeline.expanded = None;
                self.timeline_rows();
                self.scroll_to(Zone::Main, 0.);
            }
            Pick::Policy => f.mode = i,
            Pick::FileMode => self.submit(
                "file-policy",
                format!(
                    "{}\n{}",
                    self.library.resource,
                    ["", "index", "versions"][i]
                ),
            ),
            Pick::Version => {
                if let Some(entry) = self.history.versions(&self.library.resource).get(i) {
                    self.library.browsing_older = i != 0;
                    self.library.version = entry.id;
                    self.request_diff(entry.id, -1)
                }
            }
            Pick::Base | Pick::Current => {
                let ids: Vec<_> = self.compare_versions().iter().map(|v| v.id).collect();
                if picker == Pick::Base {
                    self.form.base = match i {
                        0 => -1,
                        1 => 0,
                        _ => *ids.get(i - 2).ok_or(crate::lang::t(
                            "请重新选择版本。",
                            "Select the version again.",
                        ))?,
                    };
                } else {
                    self.form.version = *ids.get(i).ok_or(crate::lang::t(
                        "请重新选择版本。",
                        "Select the version again.",
                    ))?;
                    if self.form.base == self.form.version {
                        self.form.base = -1;
                    }
                }
                self.form.change_view = ChangeView::Edits;
                self.form.full_paragraphs = false;
                self.request_diff(self.form.version, self.form.base);
            }
            Pick::Resolution => f.resolution = i,
            Pick::Duration => f.duration = i,
            Pick::Grid => f.grid = i,
            Pick::Language => f.language = i,
            Pick::Format => f.format = i,
            Pick::AiStatus | Pick::AiPurpose | Pick::AiVersion | Pick::AiSource => {
                self.ai_choose(picker, i)
            }
            Pick::Avatar => {
                f.author.symbol = i;
                f.author.has_picture = false;
                f.new_photo = false;
            }
        }
        Ok(())
    }
}
