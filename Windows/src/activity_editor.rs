//! One immutable note per saved revision. The editor holds only unsaved changes.
use super::*;
use anyhow::{ensure, Context};
use chat_picture::{Attachment, Clipboard, Editing};
use essay_history::{
    ai::{self, Draft, Statement},
    catalog::CATALOG,
    evidence::Picture,
};
use shell::PickFile;
pub const PURPOSES: [&str; 9] = [
    "",
    "论文写作",
    "文档编辑",
    "表格制作",
    "资料检索",
    "核实信息",
    "语言润色",
    "编程",
    "其他",
];
pub fn template() -> &'static str {
    crate::lang::t("## 我问了什么\n\n\n## 得到了什么回答\n\n\n## 我如何核实和取舍\n\n\n## 我在作品中改了什么\n\n","## What I asked\n\n\n## What I received\n\n\n## How I checked the response\n\n\n## What I changed in my work\n\n")
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Page(usize),
    Tool(usize),
    Folder,
    Expand(String),
    Locate(i64),
    Timeline(i64),
    Manual,
    Visit(i64),
    Edit(i64),
    Include(i64, bool),
    Tab(usize),
    Outline,
    Import,
    SaveMd,
    Preview,
    Save(bool),
    Clear,
    Files,
    Paste,
    Frames,
    Frame(usize),
    Move(usize, usize),
    Remove(usize),
    EditPicture(usize),
    Mask(bool),
    Undo,
    ResetCrop,
    Zoom,
    Apply,
    Paragraphs,
    Insert(usize),
}
enum Ready {
    Begin(i64, Statement, Vec<Attachment>),
    Added(Vec<Attachment>),
    Edit(Editing),
    Edited(usize, Attachment),
    Excerpts(Vec<String>),
}
#[derive(Default)]
pub struct Editor {
    pub dirty: bool,
    pub saving: bool,
    pub prior: i64,
    pub statement: Statement,
    pub pictures: Vec<Attachment>,
    pub picture: Option<Editing>,
    pub page: usize,
    pub preview: Option<essay_history::report::Document>,
    pub paragraphs: Vec<String>,
    job: Option<JoinHandle<anyhow::Result<Ready>>>,
}
impl Editor {
    pub fn working(&self) -> bool {
        self.saving || self.job.is_some()
    }
    fn statuses(&self) -> &'static [&'static str] {
        if self.statement.visit > 0 {
            &["pending", "used", "browsed", "mistake"]
        } else {
            &["manual", "used", "none"]
        }
    }
    fn start(&mut self, work: impl FnOnce() -> anyhow::Result<Ready> + Send + 'static) {
        self.job = Some(std::thread::spawn(work))
    }
}
impl App {
    pub fn clear_editor(&mut self) {
        self.editor = Editor::default();
        for id in [Field::AiMarkdown, Field::AiTool, Field::AiExcerpt] {
            self.fields.remove(&id);
        }
        self.reset_images = true;
    }
    fn begin_editor(&mut self, prior: i64, mut statement: Statement, pictures: Vec<Attachment>) {
        self.clear_editor();
        if self.history.source(statement.source).is_none() {
            statement.source = 0;
        }
        self.set(Field::AiTool, std::mem::take(&mut statement.tool));
        self.set(Field::AiMarkdown, std::mem::take(&mut statement.markdown));
        self.set(Field::AiExcerpt, std::mem::take(&mut statement.excerpt));
        self.editor.prior = prior;
        self.editor.statement = statement;
        self.editor.pictures = pictures;
        self.open_panel(Panel::Statement);
    }
    fn current_statement(&self) -> Statement {
        Statement {
            tool: self.field(Field::AiTool).to_owned(),
            markdown: self.field(Field::AiMarkdown).to_owned(),
            excerpt: self.field(Field::AiExcerpt).to_owned(),
            ..self.editor.statement.clone()
        }
    }
    pub fn valid_statement(&self, include: bool) -> bool {
        let s = &self.editor.statement;
        let text = self.field(Field::AiMarkdown).trim();
        if self.history.busy() || self.editor.working() || text == template().trim() {
            return false;
        }
        match s.status.as_str() {
            "none" => {
                self.field(Field::AiTool).trim().is_empty()
                    && s.purpose.is_empty()
                    && self.editor.pictures.is_empty()
            }
            "mistake" => !include,
            "pending" if include => {
                !s.purpose.is_empty() || !text.is_empty() || !self.editor.pictures.is_empty()
            }
            _ => s.visit > 0 || !text.is_empty() || !self.editor.pictures.is_empty(),
        }
    }
    pub fn editor_tick(&mut self) {
        if !self.editor.job.as_ref().is_some_and(|j| j.is_finished()) {
            return;
        }
        let result = self.editor.job.take().unwrap().join().unwrap_or_else(|_| {
            Err(anyhow::anyhow!(crate::lang::t(
                "无法读取材料。",
                "Could not read this material."
            )))
        });
        match result {
            Err(e) => self.fail(format!("{e:#}")),
            Ok(Ready::Begin(prior, s, pics)) => self.begin_editor(prior, s, pics),
            Ok(Ready::Edit(edit)) => {
                self.editor.picture = Some(edit);
                self.open_panel(Panel::Picture);
            }
            Ok(Ready::Edited(index, picture)) => {
                self.editor.pictures[index] = picture;
                self.editor.dirty = true;
                self.close_panel();
            }
            Ok(Ready::Added(pics)) => {
                let total = self
                    .editor
                    .pictures
                    .iter()
                    .chain(&pics)
                    .map(|p| p.settings.data.len())
                    .sum::<usize>();
                if total > 126 * 1024 * 1024 || self.editor.pictures.len() + pics.len() > 20 {
                    self.fail(crate::lang::t("每条说明最多 20 张图片。请分次添加，原文件总计需小于 94 MB。","Add up to 20 pictures per note, totaling under 94 MB. Try adding fewer at a time."));
                } else {
                    if self.panel() == Some(Panel::AttachFrame) {
                        self.close_panel();
                    }
                    self.editor.pictures.extend(pics);
                    self.editor.dirty = true;
                }
            }
            Ok(Ready::Excerpts(parts)) => {
                self.editor.paragraphs = parts;
                self.open_panel(Panel::Paragraphs);
            }
        }
        self.changed();
    }
    pub fn ai_choices(&self, pick: Pick) -> Vec<(usize, String, bool)> {
        let e = &self.editor;
        let s = &e.statement;
        match pick {
            Pick::AiStatus => e
                .statuses()
                .iter()
                .enumerate()
                .map(|(i, v)| (i, crate::lang::status(v).into(), s.status == *v))
                .collect(),
            Pick::AiPurpose => PURPOSES
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    (
                        i,
                        if i == 0 {
                            crate::lang::t("未指定用途", "Purpose unspecified")
                        } else {
                            crate::lang::purpose(v)
                        }
                        .to_string(),
                        s.purpose == *v,
                    )
                })
                .collect(),
            Pick::AiVersion => std::iter::once((
                0,
                crate::lang::t("不关联文件", "No linked file").into(),
                s.version == 0,
            ))
            .chain(
                self.history
                    .state
                    .entries
                    .iter()
                    .filter(|e| ai::is_version(e))
                    .map(|e| {
                        (
                            e.id as usize,
                            format!("{} · {}", file_title(&e.name), self.version_label(e.id)),
                            s.version == e.id,
                        )
                    }),
            )
            .collect(),
            Pick::AiSource => std::iter::once((
                0,
                crate::lang::t("不关联资料", "No linked source").into(),
                s.source == 0,
            ))
            .chain(
                self.history
                    .state
                    .sources
                    .iter()
                    .map(|a| (a.id as usize, a.formatted.clone(), s.source == a.id)),
            )
            .collect(),
            _ => vec![],
        }
    }
    pub fn ai_choose(&mut self, pick: Pick, i: usize) {
        if self.panel() != Some(Panel::Statement) {
            return;
        }
        let e = &mut self.editor;
        match pick {
            Pick::AiStatus => {
                if let Some(status) = e.statuses().get(i) {
                    e.statement.status = (*status).into();
                }
            }
            Pick::AiPurpose => {
                if let Some(p) = PURPOSES.get(i) {
                    e.statement.purpose = (*p).into();
                }
            }
            Pick::AiVersion => e.statement.version = i as i64,
            Pick::AiSource => e.statement.source = i as i64,
            _ => return,
        }
        e.dirty = true;
    }
    fn append_text(&mut self, id: Field, content: &str) -> anyhow::Result<()> {
        let old = self.field(id);
        let text = if old.trim().is_empty() {
            content.into()
        } else {
            format!("{old}\n\n{content}")
        };
        ensure!(
            text.len() <= id.limit(),
            crate::lang::t(
                "文字过长，请缩短后再试。",
                "Shorten the text and try again."
            )
        );
        self.set_field(id, text);
        self.editor.preview = None;
        Ok(())
    }
    pub fn ai_action(&mut self, hwnd: HWND, cmd: Command) -> Result<(), String> {
        self.execute_ai(hwnd, cmd).map_err(|e| format!("{e:#}"))
    }
    fn execute_ai(&mut self, hwnd: HWND, cmd: Command) -> anyhow::Result<()> {
        use Command::*;
        let dir = self
            .project()
            .context(crate::lang::t("请先选择项目。", "Select a project."))?
            .dir();
        let activity = &self.history.state.activity;
        match cmd {
            Page(i) => {
                self.ai.page = i;
                self.scroll_to(Zone::Modal, 0.);
            }
            Tool(i) => {
                ensure!(
                    self.panel() == Some(Panel::Options),
                    crate::lang::t(
                        "请在录制设置中更改工具。",
                        "Change tools in recording settings."
                    )
                );
                let consent = &mut self.form.options_tools;
                let name = &CATALOG
                    .tools
                    .get(i)
                    .context(crate::lang::t("未知工具", "Unknown tool"))?
                    .name;
                if !consent.excluded.remove(name) {
                    consent.excluded.insert(name.clone());
                }
            }
            Folder => {
                let path = std::env::current_exe()?
                    .parent()
                    .context(crate::lang::t("无法定位应用", "Application not found"))?
                    .join("Browser");
                ensure!(
                    path.is_dir(),
                    crate::lang::t(
                        "此构建未附带浏览器扩展。",
                        "This build does not include the browser extension."
                    )
                );
                shell::folder(&path, false).map_err(anyhow::Error::msg)?;
            }
            Expand(name) => {
                if !self.ai.expanded.remove(&name) {
                    self.ai.expanded.insert(name);
                }
            }
            Timeline(id) => {
                self.close_panel();
                self.jump(id);
            }
            Locate(id) => {
                let name = activity
                    .visit(id)
                    .context(crate::lang::t(
                        "找不到前台时段。",
                        "Foreground interval not found.",
                    ))?
                    .observation
                    .tool
                    .clone();
                if self.panel() != Some(Panel::Activity) {
                    self.open_panel(Panel::Activity);
                }
                self.ai.page = 0;
                self.ai.expanded.insert(name);
                self.ai.focus = id;
            }
            Manual => self.begin_editor(
                0,
                Statement {
                    status: "manual".into(),
                    ..Default::default()
                },
                vec![],
            ),
            Visit(id) => {
                let visit = activity.visit(id).context(crate::lang::t(
                    "找不到前台时段。",
                    "Foreground interval not found.",
                ))?;
                if visit.note > 0 {
                    return self.execute_ai(hwnd, Edit(visit.note));
                }
                self.begin_editor(
                    0,
                    Statement {
                        visit: id,
                        tool: visit.observation.tool.clone(),
                        status: visit.status.clone(),
                        ..Default::default()
                    },
                    vec![],
                );
            }
            Edit(id) => {
                let note = activity
                    .note(id)
                    .context(crate::lang::t("找不到说明。", "Note not found."))?
                    .clone();
                if note.images.is_empty() {
                    self.begin_editor(id, note.statement, vec![]);
                } else {
                    self.editor.start(move || {
                        let pics = note
                            .images
                            .into_iter()
                            .map(|id| {
                                Attachment::load(
                                    &dir,
                                    Picture {
                                        id,
                                        ..Default::default()
                                    },
                                )
                            })
                            .collect::<anyhow::Result<_>>()?;
                        Ok(Ready::Begin(id, note.statement, pics))
                    });
                }
            }
            Include(id, on) => self.submit("report-note", format!("[{id},{on}]")),
            Tab(i) => {
                self.editor.page = i;
                self.scroll_to(Zone::Modal, 0.);
            }
            Outline => self.append_text(Field::AiMarkdown, template())?,
            Import => {
                if let Some(path) =
                    shell::one(hwnd, PickFile::Markdown).map_err(anyhow::Error::msg)?
                {
                    let bytes = chat_picture::local(Path::new(&path), 100_000)?;
                    let text = std::str::from_utf8(&bytes)
                        .context(crate::lang::t(
                            "请选择 UTF-8 文件。",
                            "Choose a UTF-8 file.",
                        ))?
                        .trim_start_matches('\u{feff}')
                        .replace("\r\n", "\n");
                    ensure!(
                        !text.contains('\0'),
                        crate::lang::t(
                            "文件含有无效字符。",
                            "This file contains invalid characters."
                        )
                    );
                    self.append_text(Field::AiMarkdown, &text)?;
                }
            }
            SaveMd => {
                if let Some(path) = shell::one(
                    hwnd,
                    PickFile::Save(crate::lang::t("AI 使用说明.md", "AI use note.md")),
                )
                .map_err(anyhow::Error::msg)?
                {
                    let markdown = self.current_statement().markdown_document();
                    report::save_new(Path::new(&path), markdown.as_bytes()).context(
                        crate::lang::t(
                            "无法保存 Markdown。请使用新文件名。",
                            "Could not save Markdown. Choose a new file name.",
                        ),
                    )?;
                    self.message(crate::lang::t(
                        "已另存为 Markdown。",
                        "Markdown file saved.",
                    ));
                }
            }
            Preview => {
                if self.editor.preview.take().is_none() {
                    self.editor.preview = Some(essay_history::report::preview(
                        self.field(Field::AiMarkdown),
                    ));
                }
                self.scroll_to(Zone::Modal, 0.);
            }
            Save(include) => {
                ensure!(
                    self.valid_statement(include),
                    crate::lang::t(
                        "请先填写说明或添加截图。",
                        "Add a note or screenshot first."
                    )
                );
                let draft = Draft {
                    prior: self.editor.prior,
                    statement: self.current_statement(),
                    pictures: self
                        .editor
                        .pictures
                        .iter()
                        .map(|p| p.settings.clone())
                        .collect(),
                    include,
                };
                let data = serde_json::to_string(&draft)?;
                self.editor.saving = true;
                self.submit("ai-note", data);
            }
            Clear => {
                self.set_field(Field::AiTool, String::new());
                self.editor.statement.purpose.clear();
            }
            Files => {
                let paths = shell::pick(hwnd, PickFile::Chat).map_err(anyhow::Error::msg)?;
                if paths.is_empty() {
                    return Ok(());
                }
                ensure!(
                    paths.len() + self.editor.pictures.len() <= 20,
                    crate::lang::t(
                        "每条说明最多 20 张图片。",
                        "Add up to 20 pictures per note."
                    )
                );
                let known: std::collections::HashSet<_> = self
                    .project()
                    .unwrap()
                    .frames
                    .iter()
                    .map(|frame| frame.sha256.clone())
                    .collect();
                self.editor.start(move || {
                    let mut pics = vec![];
                    let mut total = 0;
                    for path in paths {
                        let bytes = chat_picture::local(Path::new(&path), chat_picture::MAX_BYTES)?;
                        total += bytes.len();
                        ensure!(
                            total <= 94 * 1024 * 1024,
                            crate::lang::t(
                                "图片总大小超过 94 MB。",
                                "Pictures exceed 94 MB in total."
                            )
                        );
                        let mut attachment = Attachment::from_file(&bytes)?;
                        let hash = essay_history::sha256(&bytes);
                        if known.contains(&hash) {
                            attachment.settings.origin = hash;
                        }
                        pics.push(attachment);
                    }
                    Ok(Ready::Added(pics))
                });
            }
            Paste => {
                let content = Clipboard::open(hwnd)?;
                self.editor
                    .start(move || Ok(Ready::Added(vec![content.attachment()?])));
            }
            Frames => self.open_panel(Panel::AttachFrame),
            Frame(i) => {
                let p = self.project().unwrap();
                let item = p
                    .frames
                    .get(i)
                    .context(crate::lang::t("截图已变化。", "Screenshot changed."))?
                    .clone();
                self.editor.start(move || {
                    let data = report::frame_bytes(&dir, &item)?;
                    let mut copy = Attachment::from_file(&data)?;
                    copy.settings.origin = if item.sha256.is_empty() {
                        essay_history::sha256(&fs::read(dir.join(&item.file))?)
                    } else {
                        item.sha256
                    };
                    Ok(Ready::Added(vec![copy]))
                });
            }
            Move(i, j) => {
                ensure!(
                    i.max(j) < self.editor.pictures.len(),
                    crate::lang::t("请重新选择截图。", "Select the screenshot again.")
                );
                self.editor.pictures.swap(i, j);
                self.editor.dirty = true;
            }
            Remove(i) => {
                ensure!(
                    i < self.editor.pictures.len(),
                    crate::lang::t("请重新选择截图。", "Select the screenshot again.")
                );
                self.editor.pictures.remove(i);
                self.editor.dirty = true;
                self.reset_images = true;
            }
            EditPicture(i) => {
                let pic = self
                    .editor
                    .pictures
                    .get(i)
                    .context(crate::lang::t("截图不存在", "Screenshot missing"))?
                    .settings
                    .clone();
                self.editor
                    .start(move || Ok(Ready::Edit(Editing::open(&dir, i, pic)?)));
            }
            Mask(_) | Undo | ResetCrop | Zoom | Apply => {
                let edit = self
                    .editor
                    .picture
                    .as_mut()
                    .context(crate::lang::t("请先选择截图。", "Select a screenshot."))?;
                match cmd {
                    Mask(masking) => edit.masking = masking,
                    Undo => {
                        edit.settings.masks.pop();
                    }
                    ResetCrop => edit.settings.crop = None,
                    Zoom => {
                        edit.zoom = !edit.zoom;
                        self.scroll_to(Zone::Modal, 0.);
                    }
                    Apply => {
                        let (i, settings) = (edit.index, edit.settings.clone());
                        self.editor
                            .start(move || Ok(Ready::Edited(i, Attachment::load(&dir, settings)?)));
                    }
                    _ => unreachable!(),
                }
            }
            Paragraphs => {
                let id = self.editor.statement.version;
                self.editor.start(move || {
                    let state = essay_history::run(&dir, "excerpt", &id.to_string())?;
                    let lines: Vec<_> = state
                        .preview
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .map(str::to_owned)
                        .collect();
                    ensure!(
                        !lines.is_empty(),
                        crate::lang::t(
                            "无法提取段落，请手动填写节选。",
                            "No paragraphs found. Enter an excerpt manually."
                        )
                    );
                    Ok(Ready::Excerpts(lines))
                });
            }
            Insert(i) => {
                let text = self
                    .editor
                    .paragraphs
                    .get(i)
                    .context(crate::lang::t("请选择段落。", "Select a paragraph."))?
                    .clone();
                self.append_text(Field::AiExcerpt, &text)?;
                self.close_panel();
            }
        }
        Ok(())
    }
}
