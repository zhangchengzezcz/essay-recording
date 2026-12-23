use super::*;
use anyhow::{ensure, Context};
use essay_history::{
    ai::{self, Note},
    report::{Choice, Selection},
    State,
};
use report_pdf::{Fonts, Writer};
use std::{collections::HashSet, sync::Arc};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Material {
    Text,
    Version,
    Source,
    Excerpt,
    Chat(i64),
}
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Item {
    Version(i64),
    Source(i64),
    Picture(usize),
    Note(i64, Material),
}
#[derive(Default, Clone)]
pub struct Options {
    pub alias: String,
    pub author: String,
    pub sessions: bool,
    pub names: bool,
    pub diffs: bool,
    pub redactions: String,
    pub selected: HashSet<Item>,
    pub appendix: Vec<(i64, i64)>,
    pub previous: bool,
    pub focus: i64,
    pub protected: HashSet<usize>,
    pub apps: bool,
    pub omissions: Vec<essay_history::disclosure::Omission>,
    pub reasons: BTreeMap<String, String>,
    frames: Vec<(String, String, String)>,
}
pub fn intervals(state: &State) -> Vec<(i64, i64)> {
    state
        .activity
        .visits
        .iter()
        .filter(|v| v.status != "mistake")
        .map(|v| (v.id, v.note))
        .collect()
}
pub fn materials(note: &Note, state: &State) -> Vec<Material> {
    let mut out = Vec::new();
    let s = &note.statement;
    if !s.markdown.trim().is_empty()
        || !s.purpose.is_empty()
        || matches!(s.status.as_str(), "used" | "browsed" | "none")
    {
        out.push(Material::Text)
    }
    if s.version > 0 {
        out.push(Material::Version)
    }
    if state.sources.iter().any(|o| o.id == s.source) {
        out.push(Material::Source)
    }
    if !s.excerpt.is_empty() {
        out.push(Material::Excerpt)
    }
    out.extend(note.images.iter().map(|&id| Material::Chat(id)));
    out
}
fn is_original(activity: &ai::Activity, digest: &str) -> bool {
    activity.legacy_pictures
        || !activity.protected.is_empty()
            && (digest.len() != 64 || activity.protected.contains(&digest.to_ascii_lowercase()))
}

impl Options {
    pub fn new(project: &Project, state: &State) -> Self {
        let mut o = Self {
            names: true,
            sessions: true,
            diffs: true,
            apps: true,
            appendix: intervals(state),
            ..Default::default()
        };
        o.selected.extend(
            state
                .entries
                .iter()
                .filter(|e| ai::is_version(e))
                .map(|e| Item::Version(e.id)),
        );
        o.selected
            .extend(state.sources.iter().map(|e| Item::Source(e.id)));
        for (i, frame) in project.frames.iter().enumerate() {
            o.frames
                .push((frame.time.clone(), frame.file.clone(), frame.sha256.clone()));
            if is_original(&state.activity, &frame.sha256) {
                o.protected.insert(i);
            } else {
                o.selected.insert(Item::Picture(i));
            }
        }
        for &id in &state.prepared {
            if let Some(n) = state
                .activity
                .note(id)
                .filter(|n| state.activity.eligible(n))
            {
                if o.focus == 0 {
                    o.focus = id;
                }
                o.selected.extend(
                    materials(n, state)
                        .into_iter()
                        .map(|what| Item::Note(id, what)),
                );
            }
        }
        o.normalize_focus(state);
        o
    }
    pub fn normalize_focus(&mut self, state: &State) {
        self.focus = self.focused(&self.review(state)).map_or(0, |row| row.id);
    }
    pub fn reconcile(&mut self, state: &State) {
        for (i, (_, _, hash)) in self.frames.iter().enumerate() {
            if is_original(&state.activity, hash) {
                self.protected.insert(i);
                self.selected.remove(&Item::Picture(i));
            }
        }
        let active: HashSet<_> = state.activity.review.iter().map(|row| row.note).collect();
        self.selected
            .retain(|item| !matches!(item, Item::Note(id, _) if !active.contains(id)));
        // Reading a refreshed history never selects the latest revision on its own.
        if let Some(saved) = state.activity.note(state.saved_note) {
            self.focus = saved.id;
            if state.prepared.contains(&saved.id) {
                self.selected
                    .retain(|item| !matches!(item, Item::Note(id, _) if *id == saved.prior));
                self.selected.extend(
                    materials(saved, state)
                        .into_iter()
                        .map(|what| Item::Note(saved.id, what)),
                );
            }
        }
        self.normalize_focus(state);
    }

    pub fn review<'a>(&self, state: &'a State) -> Vec<&'a ai::ReviewRow> {
        let notes = self.note_ids();
        state
            .activity
            .review
            .iter()
            .filter(|r| r.current || self.previous || notes.contains(&r.note))
            .collect()
    }
    pub fn focused<'a>(&self, rows: &[&'a ai::ReviewRow]) -> Option<&'a ai::ReviewRow> {
        rows.iter()
            .find(|r| r.id == self.focus)
            .or_else(|| rows.first())
            .copied()
    }

    pub fn can_compare(&self, state: &State) -> bool {
        let mut seen = HashSet::new();
        state.entries.iter().any(|e| {
            ai::is_version(e)
                && !e.resource.is_empty()
                && self.selected.contains(&Item::Version(e.id))
                && !seen.insert(&e.resource)
        })
    }
    pub fn omissions(
        &self,
        p: &Project,
        state: &State,
    ) -> anyhow::Result<Vec<essay_history::disclosure::Omission>> {
        let (manifest, _) = self.manifest(p, state)?;
        essay_history::disclosure::omissions(
            &manifest,
            &state.entries,
            &state.activity,
            &state.sources,
            &state.prepared,
        )
    }
    pub fn note_ids(&self) -> HashSet<i64> {
        self.selected
            .iter()
            .filter_map(|item| {
                if let Item::Note(id, _) = item {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect()
    }
    fn manifest(&self, p: &Project, state: &State) -> anyhow::Result<(Selection, Vec<usize>)> {
        let mut result = Selection {
            alias: self.alias.clone(),
            author: self.author.clone(),
            names: self.names,
            sessions: self.sessions,
            diffs: self.diffs,
            redactions: self.redactions.clone(),
            retained: Some(p.frames.len()),
            deleted: p.deleted.clone(),
            appendix: self.appendix.clone(),
            ..Default::default()
        };
        ensure!(
            p.frames.len() == self.frames.len(),
            crate::lang::t(
                "截图列表已变化，请重新打开项目报告。",
                "Screenshots changed. Reopen the project report."
            )
        );
        result.audit = Some(essay_history::disclosure::Audit {
            apps: self.apps,
            reasons: self.reasons.clone(),
            signals: p
                .events
                .iter()
                .filter(|e| {
                    essay_history::coverage::label(&e.kind, crate::lang::english()).is_some()
                })
                .map(|e| {
                    (
                        e.time.clone(),
                        e.kind.clone(),
                        if e.kind == "scope.changed" || (self.apps && e.kind == "activity.app") {
                            e.detail.clone()
                        } else {
                            String::new()
                        },
                    )
                })
                .collect(),
            withheld: p
                .frames
                .iter()
                .enumerate()
                .filter(|(i, _)| !self.selected.contains(&Item::Picture(*i)))
                .map(|(i, f)| (format!("{}-{i}", f.time), f.time.clone(), f.sha256.clone()))
                .collect(),
        });
        let mut frames = vec![];
        for item in &self.selected {
            match *item {
                Item::Version(id) => result.versions.push(id),
                Item::Source(id) => result.sources.push(id),
                Item::Picture(i) => {
                    let current = p.frames.get(i).context(crate::lang::t(
                        "写作截图已变化，请重新选择。",
                        "Screenshot changed. Choose it again.",
                    ))?;
                    ensure!(
                        self.frames
                            .get(i)
                            .is_some_and(|(time, file, hash)| *time == current.time
                                && *file == current.file
                                && *hash == current.sha256),
                        crate::lang::t(
                            "截图列表已变化，请重新打开项目报告。",
                            "Screenshots changed. Reopen the project report."
                        )
                    );
                    frames.push(i);
                }
                Item::Note(_, _) => {}
            }
        }
        result.sources.sort_unstable();
        frames.sort_unstable();
        result.frames = frames.iter().map(|&i| p.frames[i].time.clone()).collect();
        result.frame_hashes = frames.iter().map(|&i| p.frames[i].sha256.clone()).collect();
        for n in &state.activity.notes {
            let id = n.id;
            let on = |what| self.selected.contains(&Item::Note(id, what));
            let choice = Choice {
                id,
                text: on(Material::Text),
                time: false,
                version: on(Material::Version),
                source: on(Material::Source),
                excerpt: on(Material::Excerpt),
                images: n
                    .images
                    .iter()
                    .filter(|&&v| on(Material::Chat(v)))
                    .copied()
                    .collect(),
            };
            if choice.selected() {
                result.notes.push(choice);
            }
        }
        ensure!(
            result.notes.len() == self.note_ids().len(),
            crate::lang::t(
                "说明已变化，请重新预览。",
                "Notes changed. Refresh the preview."
            )
        );
        Ok((result, frames))
    }
}

#[derive(Default)]
pub struct Thumbnails {
    pub note: i64,
    pub images: HashMap<i64, ui::Raster>,
    job: Option<JoinHandle<HashMap<i64, ui::Raster>>>,
}

impl App {
    pub fn report_thumbnails(&mut self) {
        if self.panel() != Some(Panel::Report) || self.form.report_group != 1 {
            return;
        }
        let current = &mut self.thumbnails;
        let id = self.form.report.focus;
        // A visit without a note also has a row id, but no pictures. Ignore
        // completed work for a row the reader has already left.
        if let Some(job) = &current.job {
            if !job.is_finished() {
                if current.note != id {
                    current.images.clear();
                }
                return;
            }
            let result = current.job.take().unwrap().join().unwrap_or_default();
            if current.note == id {
                current.images = result;
                self.redraw = true;
            }
        }
        if id == current.note {
            return;
        }
        current.note = id;
        current.images.clear();
        let Some(entry) = self
            .history
            .state
            .activity
            .note(id)
            .filter(|note| !note.images.is_empty())
        else {
            return;
        };
        let Some(project) = self.projects.get(self.selected) else {
            return;
        };
        let dir = project.dir();
        let ids = entry.images.clone();
        current.job = Some(std::thread::spawn(move || {
            ids.into_iter()
                .filter_map(|id| {
                    let item = essay_history::evidence::Picture {
                        id,
                        ..Default::default()
                    };
                    chat_picture::Attachment::load(&dir, item)
                        .ok()
                        .map(|a| (id, a.thumbnail))
                })
                .collect()
        }));
    }
}

#[derive(Default, Clone)]
pub struct Pair {
    pub documents: [Arc<Vec<u8>>; 2],
}
impl Pair {
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use windows_sys::Win32::Storage::FileSystem::MoveFileW;
        let stem = path
            .file_stem()
            .ok_or(std::io::ErrorKind::InvalidInput)?
            .to_string_lossy();
        let outputs =
            ["中文", "English"].map(|lang| path.with_file_name(format!("{stem}-{lang}.pdf")));
        let suffix = stamp();
        let staging = [0, 1].map(|n| path.with_file_name(format!(".essay-{suffix}-{n}.tmp")));
        for dest in &outputs {
            if dest.try_exists()? {
                return Err(std::io::ErrorKind::AlreadyExists.into());
            }
        }
        save_new(&staging[0], &self.documents[0])?;
        if let Err(e) = save_new(&staging[1], &self.documents[1]) {
            let _ = fs::remove_file(&staging[0]);
            return Err(e);
        }
        for i in 0..2 {
            let src = wide(&staging[i].to_string_lossy());
            let dst = wide(&outputs[i].to_string_lossy());
            // MoveFile (without REPLACE_EXISTING) protects files created during preview.
            if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } == 0 {
                let error = std::io::Error::last_os_error();
                if i == 1 {
                    let _ = fs::remove_file(&outputs[0]);
                }
                for tmp in &staging {
                    let _ = fs::remove_file(tmp);
                }
                return Err(error);
            }
        }
        Ok(())
    }
}
pub fn frame_bytes(dir: &Path, frame: &Frame) -> anyhow::Result<Vec<u8>> {
    use std::os::windows::fs::MetadataExt;
    ensure!(
        frame.valid_paths(),
        crate::lang::t("截图名称无效。", "Invalid screenshot name.")
    );
    let read = |name: &str| -> anyhow::Result<Vec<u8>> {
        let file = dir.join(name);
        let attr = file.symlink_metadata()?;
        ensure!(
            attr.is_file() && attr.file_attributes() & 0x400 == 0 && attr.len() <= 64 * 1024 * 1024,
            crate::lang::t(
                "请选择普通本地图片，大小不超过 64 MB。",
                "Choose a local image up to 64 MB."
            )
        );
        Ok(fs::read(file)?)
    };
    let data = read(&frame.file)?;
    ensure!(
        frame.sha256.is_empty() || essay_history::sha256(&data) == frame.sha256,
        crate::lang::t("所选画面校验失败。", "Screenshot integrity check failed.")
    );
    if let Some(name) = &frame.preview {
        return read(name);
    }
    Ok(data)
}

fn pair(p: &Project, state: &State, o: &Options) -> anyhow::Result<Pair> {
    let (selection, frames) = o.manifest(p, state)?;
    let answer = essay_history::run(
        &p.dir(),
        "teacher-pair",
        &serde_json::to_string(&selection)?,
    )?;
    let (zh, en) = (answer.report, answer.english);
    ensure!(
        zh.pictures
            .iter()
            .map(|x| x.id)
            .eq(en.pictures.iter().map(|x| x.id)),
        crate::lang::t(
            "中英文的附图不一致。",
            "Attachments differ between languages."
        )
    );
    let fonts = Fonts::load()?;
    let (mut a, mut b) = (Writer::new(&fonts, false), Writer::new(&fonts, true));
    a.write(&zh.blocks)?;
    b.write(&en.blocks)?;
    let mut frames = frames.into_iter();
    for (x, y) in zh.pictures.iter().zip(&en.pictures) {
        let chat = x.id > 0;
        let data = if chat {
            essay_history::contents(&p.dir(), x.id)?
        } else {
            frame_bytes(
                &p.dir(),
                &p.frames[frames.next().context(crate::lang::t(
                    "缺少所选截图。",
                    "Selected screenshot missing.",
                ))?],
            )?
        };
        let image = essay_history::evidence::decode(&data)?;
        a.image(&image, &x.caption, chat)?;
        b.image(&image, &y.caption, chat)?;
    }
    Ok(Pair {
        documents: [Arc::new(a.finish()?), Arc::new(b.finish()?)],
    })
}
pub fn render(p: &Project, state: &State, o: &Options) -> Result<Pair, String> {
    pair(p, state, o).map_err(|e| format!("{e:#}"))
}

pub fn save_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn process_pdf() {
        let p = Project {
            id: format!("teacher-{}", stamp()),
            title: "PRIVATE_TITLE".into(),
            ..Default::default()
        };
        p.save().unwrap();
        let dir = p.dir();
        let old = essay_history::run(&dir, "declare", "DRAFT_PRIVATE")
            .unwrap()
            .entries[0]
            .id;
        let private = essay_history::run(&dir, "declare", "OTHER_PRIVATE").unwrap();
        assert!(pair(&p, &private, &Options::default()).is_err());
        let md="## 我问了什么\n> 如何把河边道路的变化改写为一个中性的采访问题？\n\n## 得到了什么回答\n> 河边修路后有什么变化？\n\n## 我如何核实或取舍\n- 保留了地点。\n- 删除了预设结论。\n\n[提问记录](https://SECRET_LINK)  TEST_HIDE\n\n![SECRET_ALT](file:///HIDDEN)";
        let note = json!({"prior":old,"include":true,"statement":{"tool":"Cursor","status":"used","purpose":"论文写作","markdown":md,"excerpt":"你平时怎样去河边？"}});
        let state = essay_history::run(&dir, "ai-note", &note.to_string()).unwrap();
        let mut options = Options::new(&p, &state);
        options.alias = "河流与城市".into();
        options.author = "林同学".into();
        options.redactions = "TEST_HIDE".into();
        let omissions = options.omissions(&p, &state).unwrap();
        assert_eq!(omissions.len(), 1);
        assert!(render(&p, &state, &options).is_err());
        options
            .reasons
            .insert(omissions[0].key.clone(), "研究对象要求匿名".into());
        let pair = render(&p, &state, &options).unwrap();
        let out = std::env::var_os("ESSAY_PDF_OUTPUT")
            .map(PathBuf::from)
            .unwrap_or(dir.clone());
        fs::create_dir_all(&out).unwrap();
        let target = out.join("windows-words.pdf");
        pair.save(&target).unwrap();
        assert!(pair.save(&target).is_err());
        for (n, language) in ["中文", "English"].iter().enumerate() {
            let bytes = fs::read(out.join(format!("windows-words-{language}.pdf"))).unwrap();
            assert_eq!(&bytes, pair.documents[n].as_ref());
            let doc = lopdf::Document::load_mem(&bytes).unwrap();
            let text = doc
                .extract_text(&doc.get_pages().keys().copied().collect::<Vec<_>>())
                .unwrap();
            assert!(
                text.contains("Cursor")
                    && text.contains("核实")
                    && text.contains("你平时怎样去河边")
            );
            for secret in ["PRIVATE", "HIDDEN", "SECRET", "TEST_HIDE"] {
                assert!(!text.contains(secret));
            }
            assert!(!text.contains("学生节选") && !text.contains("Student selection"));
            assert!(text.contains("研究对象要求匿名"));
            assert!(bytes.starts_with(b"%PDF"));
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn preview_image() {
        let mut target = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(630, 420)
            .write_to(&mut target, image::ImageFormat::Png)
            .unwrap();
        assert!(reader::decode(target.get_ref()).is_ok());
    }
    #[test]
    fn teacher_preview() {
        unsafe {
            assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
        }
        let fonts = Fonts::load().unwrap();
        let mut writer = Writer::new(&fonts, false);
        writer
            .write(&[essay_history::report::Block {
                style: "title".into(),
                text: "报告预览".into(),
                ..Default::default()
            }])
            .unwrap();
        let data = Arc::new(writer.finish().unwrap());
        for _ in 0..2 {
            let mut reader = reader::Reader::report(data.clone());
            let page = reader.job.take().unwrap().join().unwrap().unwrap();
            assert_eq!(page.total, 1);
            let image = page.image.unwrap();
            assert!(image.width > 1000 && image.height > 1500);
            assert!(
                image
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|px| px[0] < 128)
                    .count()
                    > 500
            );
        }
        unsafe {
            CoUninitialize();
        }
    }
}
