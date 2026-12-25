use super::*;
pub fn run(
    p: Project,
    mode: i32,
    (size, speed, marks, grid, zh): (usize, usize, bool, usize, bool),
) -> Result<PathBuf, String> {
    let dir = p.dir().join(format!("export-{}", stamp()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let frames: Vec<_> = p.frames.iter().filter(|f| f.included).collect();
    let files: Vec<_> = frames
        .iter()
        .map(|f| path(&p.dir().join(f.image_name())))
        .collect();
    let titles: Vec<_> = frames
        .iter()
        .enumerate()
        .map(|(i, f)| {
            cs(&if mode == ID_EXPORT_VIDEO {
                format!(
                    "{} · {} · #{}",
                    p.title,
                    navigation::display_time(&f.time),
                    i + 1
                )
            } else {
                format!(
                    "#{:03}  {}\n{}",
                    i + 1,
                    navigation::display_time(&f.time),
                    f.note
                )
            })
        })
        .collect();
    let paths: Vec<_> = files.iter().map(|s| s.as_ptr()).collect();
    let labels: Vec<_> = titles.iter().map(|s| s.as_ptr()).collect();
    if mode == ID_EXPORT_VIDEO {
        let out = path(&dir.join("essay recording.mp4"));
        unsafe {
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            let err = video(
                out.as_ptr(),
                paths.as_ptr(),
                labels.as_ptr(),
                frames.len() as i32,
                [1920, 1280][size],
                (speed + 1) as f64 * 0.5,
                marks,
            );
            CoUninitialize();
            if !err.is_null() {
                return Err(read(err));
            }
        }
    } else {
        let (cols, rows) = [(2, 2), (2, 3), (3, 3)][grid];
        let count = cols * rows;
        let total = frames.len().div_ceil(count);
        let mut pages = Vec::new();
        let apps = p
            .apps
            .iter()
            .map(|(name, t)| format!("{name} {t}s"))
            .collect::<Vec<_>>()
            .join("    ");
        let [keys, clicks, scrolls, distance] = p.counts;
        let stats = if zh {
            format!("时长 {} 秒    已选 {} / {} 帧    已删除 {} 帧\n按键 {keys}    点击 {clicks}    滚动 {scrolls}    移动 {distance} px",p.seconds,frames.len(),p.frames.len(),p.deleted.len())
        } else {
            format!("Duration {} s     Selected {} / {} frames     Deleted {}\nKeys {keys}    Clicks {clicks}    Scrolls {scrolls}    Distance {distance} px",p.seconds,frames.len(),p.frames.len(),p.deleted.len())
        };
        for (i, chunk) in paths.chunks(count).enumerate() {
            let file = dir.join(format!(
                "page-{:03}.{}",
                i + 1,
                if mode == ID_EXPORT_PNG { "png" } else { "jpg" }
            ));
            let head = cs(&format!("{}   ·   {} / {}", p.title, i + 1, total));
            let summary = cs(&format!("{stats}\n{apps}"));
            if !unsafe {
                page(
                    path(&file).as_ptr(),
                    mode == ID_EXPORT_PNG,
                    head.as_ptr(),
                    summary.as_ptr(),
                    chunk.as_ptr(),
                    labels[i * count..].as_ptr(),
                    chunk.len() as i32,
                    cols as i32,
                    rows as i32,
                )
            } {
                return Err(crate::lang::t(
                    "无法生成分镜页，请检查图片文件。",
                    "Could not create the storyboard. Check the image files.",
                )
                .into());
            }
            pages.push(file);
        }
        if mode == ID_EXPORT_PDF {
            pdf(&pages, &dir.join("Storyboard.pdf")).map_err(|e| e.to_string())?;
            for file in pages {
                let _ = fs::remove_file(file);
            }
        }
    }
    Ok(dir)
}
pub(super) fn pdf(pages: &[PathBuf], out: &Path) -> std::io::Result<()> {
    use std::io::{Seek, Write};
    let mut doc = fs::File::create(out)?;
    let mut offsets = Vec::new();
    writeln!(doc, "%PDF-1.4")?;
    macro_rules! object {
        ($s:expr) => {{
            offsets.push(doc.stream_position()?);
            writeln!(doc, "{} 0 obj\n{}\nendobj", offsets.len(), $s)?;
        }};
    }
    object!("<< /Type /Catalog /Pages 2 0 R >>");
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect::<Vec<_>>()
        .join(" ");
    object!(format!(
        "<< /Type /Pages /Count {} /Kids [{kids}] >>",
        pages.len()
    ));
    for (i, file) in pages.iter().enumerate() {
        let content = 4 + i * 3;
        let image = content + 1;
        object!(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /XObject << /Im {image} 0 R >> >> /Contents {content} 0 R >>"));
        let ops = "q 595 0 0 842 0 0 cm /Im Do Q";
        object!(format!(
            "<< /Length {} >>\nstream\n{ops}\nendstream",
            ops.len()
        ));
        let data = fs::read(file)?;
        offsets.push(doc.stream_position()?);
        writeln!(doc,"{image} 0 obj\n<< /Type /XObject /Subtype /Image /Width 1654 /Height 2339 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream",data.len())?;
        doc.write_all(&data)?;
        writeln!(doc, "\nendstream\nendobj")?;
    }
    let start = doc.stream_position()?;
    let n = offsets.len() + 1;
    writeln!(doc, "xref\n0 {n}\n0000000000 65535 f ")?;
    for o in offsets {
        writeln!(doc, "{o:010} 00000 n ")?;
    }
    writeln!(
        doc,
        "trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
    )
}

#[cfg(test)]
#[path = "tests/export.rs"]
mod tests;

fn deliver(
    project: Project,
    kind: i32,
    options: (usize, usize, bool, usize, bool),
    dest: PathBuf,
) -> Result<PathBuf, String> {
    let generated = run(project, kind, options)?;
    if kind == ID_EXPORT_PNG {
        let mut dir = dest.join(translated_format!("分镜-{}", "Storyboard-{}", stamp()));
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(&generated)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            if entry.file_type().is_ok_and(|t| t.is_file())
                && entry.path().extension() == Some("png".as_ref())
            {
                let data = fs::read(entry.path()).map_err(|e| e.to_string())?;
                report::save_new(&dir.join(entry.file_name()), &data).map_err(|e| e.to_string())?;
                let _ = fs::remove_file(entry.path());
            }
        }
        let _ = fs::remove_dir(&generated);
        dir.push("page-001.png");
        return Ok(dir);
    }
    let file = generated.join(if kind == ID_EXPORT_VIDEO {
        "essay recording.mp4"
    } else {
        "Storyboard.pdf"
    });
    let mut src = fs::File::open(&file).map_err(|e| e.to_string())?;
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&dest)
        .map_err(|e| translated_format!("请选择新的文件名。{e}", "Choose a new file name. {e}"))?;
    if let Err(e) = std::io::copy(&mut src, &mut out).and_then(|_| out.sync_all()) {
        drop(out);
        let _ = fs::remove_file(&dest);
        return Err(e.to_string());
    }
    drop(src);
    let _ = fs::remove_file(file);
    let _ = fs::remove_dir(generated);
    Ok(dest)
}
impl App {
    pub fn export_media(&mut self, hwnd: HWND, panel: Panel) -> Result<(), String> {
        use shell::PickFile;
        if self.export.is_some() {
            return Ok(());
        }
        let p = self
            .project()
            .ok_or(crate::lang::t("请先打开项目。", "Open a project first."))?;
        if p.selected_count() == 0 {
            return Err(crate::lang::t("请先选择截图。", "Select a screenshot.").into());
        }
        let f = &self.form;
        let (kind, mode) = if panel == Panel::Video {
            (ID_EXPORT_VIDEO, PickFile::Save("essay recording.mp4"))
        } else if f.format == 0 {
            (ID_EXPORT_PDF, PickFile::Save("Storyboard.pdf"))
        } else {
            (ID_EXPORT_PNG, PickFile::Folder)
        };
        if let Some(dest) = shell::one(hwnd, mode)? {
            if kind != ID_EXPORT_PNG && Path::new(&dest).exists() {
                return Err(crate::lang::t(
                    "此文件已经存在，请使用新名称。",
                    "This file already exists. Choose a new name.",
                )
                .into());
            }
            let options = (f.resolution, f.duration, f.marks, f.grid, f.language == 0);
            let project = p.clone();
            self.form.output = None;
            self.export = Some(std::thread::spawn(move || {
                deliver(project, kind, options, dest.into())
            }));
        }
        Ok(())
    }
    pub fn compose(&mut self) -> Result<(), String> {
        self.review_report(false)
    }
    pub fn report_gap_rows(&self) -> Vec<essay_history::coverage::GapRow> {
        let Some(project) = self.project() else { return Vec::new() };
        essay_history::coverage::gap_rows(
            project
                .events
                .iter()
                .map(|e| (e.time.as_str(), e.kind.as_str()))
                .chain(self.history.state.entries.iter().map(|e| (e.time.as_str(), e.kind.as_str()))),
            crate::lang::english(),
        )
        .into_iter()
        .filter(|r| r.needs_reason)
        .collect()
    }

    pub fn review_report(&mut self, review: bool) -> Result<(), String> {
        if self.report_job.is_some() || self.history.busy() {
            return Err(crate::lang::t(
                "请先等待当前操作完成。",
                "Wait for the current task to finish.",
            )
            .into());
        }
        let mut options = self.form.report.clone();
        options.alias = self.field(Field::Alias).trim().to_owned();
        options.author = self.field(Field::Byline).trim().to_owned();
        options.redactions = self.field(Field::Redactions).to_owned();
        let project = self
            .project()
            .ok_or(crate::lang::t("请先打开项目。", "Open a project first."))?
            .clone();
        let history = self.history.state.clone();
        for (i, row) in options.omissions.iter().enumerate() {
            options.reasons.insert(
                row.key.clone(),
                self.field(Field::Omission(i)).trim().to_string(),
            );
        }
        let gap_rows = self.report_gap_rows();
        let mut gap_updates = std::collections::BTreeMap::new();
        for (i, row) in gap_rows.iter().enumerate() {
            let value = self.field(Field::GapReason(i)).trim().to_string();
            if !value.is_empty() && !essay_history::disclosure::valid_reason(&value) {
                return Err(crate::lang::t("缺口理由最多 500 个字符。", "Gap reasons are limited to 500 characters.").into());
            }
            options.reasons.insert(format!("gap:{}", row.key), value.clone());
            gap_updates.insert(row.key.clone(), value);
        }
        if gap_updates.values().any(|s| !s.is_empty()) || !gap_updates.is_empty() {
            let _ = essay_history::coverage::save_gap_reasons(&project.dir(), &gap_updates);
        }
        let rows = options
            .omissions(&project, &history)
            .map_err(|e| e.to_string())?;
        let missing = rows.iter().position(|row| {
            !options
                .reasons
                .get(&row.key)
                .is_some_and(|s| essay_history::disclosure::valid_reason(s))
        });
        if review && rows.is_empty() {
            self.form.report.omissions.clear();
            self.notice = crate::lang::t(
                "所有可分享的记录都已包含。",
                "All shareable evidence is included.",
            )
            .into();
            return Ok(());
        }
        if let Some(first) = missing.or_else(|| review.then_some(0)) {
            self.fields
                .retain(|key, _| !matches!(key, Field::Omission(_) | Field::GapReason(_)));
            for (i, row) in rows.iter().enumerate() {
                self.set(
                    Field::Omission(i),
                    options.reasons.get(&row.key).cloned().unwrap_or_default(),
                );
            }
            self.form.report.omissions = rows;
            self.form.report.reasons = options.reasons;
            self.form.report_group = 6;
            self.scroll_to(Zone::Report, first as f32 * 76.);
            self.focus = Some(Field::Omission(first));
            self.changed();
            return Ok(());
        }
        self.form.report.reasons = options.reasons.clone();
        self.report_job = Some(std::thread::spawn(move || {
            report::render(&project, &history, &options)
        }));
        Ok(())
    }
    pub fn export_tick(&mut self) {
        if self.export.as_ref().is_some_and(|j| j.is_finished()) {
            match self
                .export
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(crate::lang::t("导出中断。", "Export interrupted.").into()))
            {
                Ok(path) => {
                    self.form.output = Some(path);
                    self.message(crate::lang::t("导出完成。", "Export complete."))
                }
                Err(e) => self.fail(e),
            }
        }
        if self.report_job.as_ref().is_some_and(|j| j.is_finished()) {
            match self.report_job.take().unwrap().join().unwrap_or_else(|_| {
                Err(crate::lang::t("报告生成失败。", "Report generation failed.").into())
            }) {
                Ok(bytes) => {
                    self.report_language = 0;
                    self.reader = reader::Reader::report(bytes.documents[0].clone());
                    self.report_preview = bytes;
                    self.open_panel(Panel::Reader)
                }
                Err(e) => self.fail(e),
            }
        }
    }
}
