use super::*;
use dialogs::Action;
use essay_history::State;
use navigation::display_time;
use std::collections::HashSet;

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Item {
    Version(i64),
    Source(i64),
    Picture(usize),
}
#[derive(Default)]
struct Options {
    alias: String,
    author: String,
    sessions: bool,
    ai: bool,
    names: bool,
    diffs: bool,
    redactions: String,
    selected: HashSet<Item>,
}
fn redacted(text: &str, terms: &str) -> String {
    let mut output = text.to_owned();
    for term in terms.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = term.to_lowercase();
        let mut next = String::new();
        let mut start = 0;
        let mut bytes = Vec::new();
        let mut lowered = String::new();
        for (i, c) in output.char_indices() {
            for l in c.to_lowercase() {
                bytes.extend(std::iter::repeat_n(i, l.len_utf8()));
                lowered.push(l);
            }
        }
        bytes.push(output.len());
        for (at, _) in lowered.match_indices(&pattern) {
            if bytes[at] < start {
                continue;
            }
            next.push_str(&output[start..bytes[at]]);
            next.push_str("•••");
            start = bytes[at + pattern.len()];
        }
        next.push_str(&output[start..]);
        output = next;
    }
    output
}
fn summary(project: &Project, state: &State, options: &Options) -> Result<String, String> {
    let versions = state
        .entries
        .iter()
        .rev()
        .filter(|v| library::is_version(v))
        .collect::<Vec<_>>();
    let selected = versions
        .iter()
        .filter(|v| options.selected.contains(&Item::Version(v.id)))
        .collect::<Vec<_>>();
    let sources = state
        .sources
        .iter()
        .rev()
        .filter(|s| options.selected.contains(&Item::Source(s.id)))
        .collect::<Vec<_>>();
    let pictures = project
        .frames
        .iter()
        .enumerate()
        .filter(|(i, f)| f.included && options.selected.contains(&Item::Picture(*i)))
        .count();
    let count = |kind: &str| project.events.iter().filter(|e| e.kind == kind).count();
    let dates = project
        .events
        .iter()
        .map(|e| &e.time)
        .chain(project.frames.iter().map(|f| &f.time))
        .chain(state.entries.iter().map(|e| &e.time))
        .map(|s| display_time(s))
        .collect::<Vec<_>>();
    let mut lines = vec![
        if options.alias.is_empty() {
            "未署名项目".into()
        } else {
            options.alias.clone()
        },
        appearance::SLOGAN.into(),
        appearance::SLOGAN_ZH.into(),
        String::new(),
    ];
    if !options.author.is_empty() {
        lines.push(format!("署名    {}", options.author));
    }
    if let (Some(first), Some(last)) = (dates.iter().min(), dates.iter().max()) {
        lines.push(format!("记录范围    {first} 至 {last}"));
    }
    lines.extend([
        format!("生成时间    {}", display_time(&now())),
        format!("累计记录 {} 秒    分享截图 {pictures} 张", project.seconds),
        format!(
            "分享版本 {} 个    引用资料 {} 项",
            selected.len(),
            sources.len()
        ),
        "本报告汇总用户选择分享的本机记录。暂停、未授权和未保存的时段可能没有记录。".into(),
        "\n记录覆盖与缺口".into(),
        format!(
            "暂停 {} 次    非正常结束 {} 次    文件检查异常 {} 次",
            count("session.paused"),
            count("session.interrupted"),
            state
                .entries
                .iter()
                .filter(|e| e.kind == "coverage.gap")
                .count()
        ),
        format!(
            "跳过相似画面 {} 次    隐私排除 {} 次    已删除 {} 张",
            count("capture.skipped"),
            count("capture.excluded"),
            project.deleted.len()
        ),
        format!(
            "未分享 {} 张截图、{} 个版本和 {} 项资料。",
            project.frames.len() - pictures,
            versions.len() - selected.len(),
            state.sources.len() - sources.len()
        ),
    ]);
    if project
        .events
        .iter()
        .rev()
        .find(|e| e.kind.starts_with("session."))
        .is_some_and(|e| !matches!(e.kind.as_str(), "session.ended" | "session.interrupted"))
    {
        lines.push("最后一次记录尚未结束，报告仅包含生成前已保存的部分。".into());
    }
    if !state.usage.last_check.is_empty() {
        lines.push(format!(
            "版本库上次本地校验    {}",
            display_time(&state.usage.last_check)
        ));
    }
    if options.sessions {
        lines.push("\n会话与文件检查".into());
        let mut events = project
            .events
            .iter()
            .filter(|e| e.kind.starts_with("session."))
            .map(|e| format!("{}    {}", display_time(&e.time), history::label(&e.kind)))
            .collect::<Vec<_>>();
        events.extend(
            state
                .entries
                .iter()
                .filter(|e| e.kind.starts_with("coverage."))
                .map(|e| format!("{}    {}", display_time(&e.time), history::label(&e.kind))),
        );
        events.sort();
        if events.is_empty() {
            lines.push("没有已保存的会话边界。".into());
        }
        lines.extend(events);
    }
    if !selected.is_empty() {
        lines.push("\n文件版本".into());
    }
    for (i, v) in selected.into_iter().enumerate() {
        let name = if options.names {
            v.name
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_owned()
        } else {
            format!("版本 {}", i + 1)
        };
        lines.push(format!(
            "{name}    {}    SHA-256 {}…",
            display_time(&v.time),
            v.hash.chars().take(16).collect::<String>()
        ));
        if options.diffs {
            lines.push(if v.parent.is_empty() {
                "首版未附全文。".into()
            } else {
                essay_history::run(&project.dir(), "diff", &v.id.to_string())
                    .map_err(|e| e.to_string())?
                    .preview
            });
        }
    }
    if !sources.is_empty() {
        lines.push("\n参考资料".into());
    }
    for (i, s) in sources.into_iter().enumerate() {
        lines.push(format!("[{}]    {}", i + 1, s.formatted));
    }
    lines.push("\nAI 使用声明 · 用户自述".into());
    if options.ai {
        let revised = state
            .entries
            .iter()
            .filter(|e| e.kind == "ai.declared")
            .map(|e| e.related)
            .collect::<HashSet<_>>();
        let notes = state
            .entries
            .iter()
            .rev()
            .filter(|e| e.kind == "ai.declared" && !revised.contains(&e.id))
            .map(|e| e.detail.clone())
            .collect::<Vec<_>>();
        if notes.is_empty() {
            lines.push("未声明".into());
        }
        lines.extend(notes);
    } else {
        lines.push("本次未分享声明。".into());
    }
    lines.push(
        "\n说明\n本机记录和摘要可供核对，无法证明未使用 AI 或独立原创。报告不提供原创率评分。"
            .into(),
    );
    Ok(redacted(&lines.join("\n"), &options.redactions))
}
fn render(project: &Project, state: &State, options: &Options) -> Result<Vec<u8>, String> {
    let text = summary(project, state, options)?;
    let dir = std::env::temp_dir().join(format!("essay-report-{}-{}", std::process::id(), stamp()));
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let result = (|| -> Result<Vec<u8>, String> {
        let mut pages = Vec::new();
        let mut lines = Vec::new();
        for line in text.lines() {
            if line.is_empty() {
                lines.push(String::new());
            }
            for chunk in line
                .replace('\t', "    ")
                .chars()
                .collect::<Vec<_>>()
                .chunks(42)
            {
                lines.push(chunk.iter().collect());
            }
        }
        for chunk in lines.chunks(38) {
            let file = dir.join(format!("{}.jpg", pages.len()));
            if !unsafe { report_page(path(&file).as_ptr(), cs(&chunk.join("\n")).as_ptr()) } {
                return Err("生成报告失败。".into());
            }
            pages.push(file);
        }
        let pictures = project
            .frames
            .iter()
            .enumerate()
            .filter(|(i, f)| f.included && options.selected.contains(&Item::Picture(*i)))
            .collect::<Vec<_>>();
        for group in pictures.chunks(2) {
            let file = dir.join(format!("{}.jpg", pages.len()));
            let paths = group
                .iter()
                .map(|(_, f)| path(&project.dir().join(f.image_name())))
                .collect::<Vec<_>>();
            let labels = group
                .iter()
                .map(|(_, f)| cs(&display_time(&f.time)))
                .collect::<Vec<_>>();
            let images = paths.iter().map(|s| s.as_ptr()).collect::<Vec<_>>();
            let titles = labels.iter().map(|s| s.as_ptr()).collect::<Vec<_>>();
            if !unsafe {
                page(
                    path(&file).as_ptr(),
                    false,
                    cs("创作过程报告").as_ptr(),
                    cs("已选画面").as_ptr(),
                    images.as_ptr(),
                    titles.as_ptr(),
                    group.len() as i32,
                    1,
                    2,
                )
            } {
                return Err("无法生成部分画面，请检查文件格式。".into());
            }
            pages.push(file);
        }
        let pdf = dir.join("report.pdf");
        export::pdf(&pages, &pdf).map_err(|e| e.to_string())?;
        fs::read(pdf).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_dir_all(dir);
    result
}
fn save_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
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
impl App {
    pub(super) fn process_report(&self, u: Ui) {
        if self.running && !self.paused {
            u.error("请先暂停录制，再预览过程报告。");
            return;
        }
        let p = &self.projects[self.selected];
        let s = &self.history.state;
        let mut items = Vec::new();
        for e in s.entries.iter().filter(|v| library::is_version(v)) {
            items.push((
                Item::Version(e.id),
                format!("版本   {}   {}", display_time(&e.time), e.name),
            ));
        }
        for source in &s.sources {
            items.push((
                Item::Source(source.id),
                format!("资料   {}", source.formatted),
            ));
        }
        for (i, f) in p.frames.iter().enumerate().filter(|(_, f)| f.included) {
            items.push((
                Item::Picture(i),
                format!("画面   #{:03}    {}", i + 1, display_time(&f.time)),
            ));
        }
        let done = dialogs::modal(u, ID_REPORT_DIALOG, |d, a| {
            match a {
                Action::Init => {
                    d.msg(724, BM_SETCHECK, 1);
                    dialogs::enable(d, 722, !self.author.name.is_empty());
                    for (_, text) in &items {
                        unsafe {
                            SendDlgItemMessageW(
                                d.0,
                                729,
                                LB_ADDSTRING,
                                0,
                                wide(&text.replace(['\r', '\n'], " ")).as_ptr() as isize,
                            );
                        }
                    }
                    d.set(730, "已选 0 项");
                }
                Action::Command(722, _) => d.set(723, &self.author.name),
                Action::Command(729, LBN_SELCHANGE) => {
                    d.set(730, &format!("已选 {} 项", d.msg(729, LB_GETSELCOUNT, 0)))
                }
                Action::Command(IDOK, _) => {
                    let selected = items
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| d.msg(729, LB_GETSEL, *i) > 0)
                        .map(|(_, v)| v.0)
                        .collect::<HashSet<_>>();
                    let settings = Options {
                        alias: d.text(721),
                        author: d.text(723),
                        sessions: d.check(724),
                        ai: d.check(725),
                        names: d.check(726),
                        diffs: d.check(727),
                        redactions: d.text(728),
                        selected,
                    };
                    let data = match render(p, s, &settings) {
                        Ok(bytes) => bytes,
                        Err(e) => {
                            d.error(&e);
                            return false;
                        }
                    };
                    let action =
                        unsafe { read(read_document(d.0, data.as_ptr(), data.len(), true, 2, 1)) };
                    if action == "save" {
                        let filename = history::pick(d, 2, "创作过程报告.pdf");
                        if !filename.is_empty() {
                            match save_new(Path::new(&filename), &data) {
                                Ok(()) => return true,
                                Err(e) => d.error(&format!("无法保存，请选择新的文件名。\n{e}")),
                            }
                        }
                    }
                }
                _ => {}
            }
            false
        });
        if done {
            u.set(ID_EXPORT_STATUS, "报告已保存。");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_pdf() {
        let p = Project {
            title: "不要公开这个名称".into(),
            ..Default::default()
        };
        let mut state = State::default();
        state.entries.push(essay_history::Entry {
            kind: "ai.declared".into(),
            id: 1,
            detail: "Private words".into(),
            ..Default::default()
        });
        let mut o = Options::default();
        let text = summary(&p, &state, &o).unwrap();
        assert!(!text.contains(&p.title) && !text.contains("Private words"));
        o.ai = true;
        o.redactions = "PRIVATE".into();
        assert!(summary(&p, &state, &o).unwrap().contains("••• words"));
        let pdf = render(&p, &state, &o).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let path = std::env::temp_dir().join(format!("report-{}.pdf", stamp()));
        save_new(&path, &pdf).unwrap();
        assert!(save_new(&path, b"overwrite").is_err());
        assert_eq!(fs::read(&path).unwrap(), pdf);
        fs::remove_file(&path).unwrap();
    }
}
