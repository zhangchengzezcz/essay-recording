//! One allow-list shared by the two PDF writers. Material IDs refer to an
//! exact revision and an ordered selection, never to "whatever is latest".
//! Renderers receive neither raw event JSON nor unselected text.
use crate::{
    ai::{self, Activity, Visit},
    document, objects, research, schema, EditKind, Entry,
};
use anyhow::{ensure, Context, Result};
use chrono::DateTime;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choice {
    pub id: i64,
    pub text: bool,
    pub time: bool,
    pub version: bool,
    pub source: bool,
    pub excerpt: bool,
    pub images: Vec<i64>,
}
impl Choice {
    pub fn selected(&self) -> bool {
        self.text
            || self.time
            || self.version
            || self.source
            || self.excerpt
            || !self.images.is_empty()
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Selection {
    pub audit: Option<crate::disclosure::Audit>,
    pub alias: String,
    pub author: String,
    pub redactions: String,
    pub notes: Vec<Choice>,
    /// (visit ID, status revision ID) pairs. Changing the list or a correction
    /// invalidates the student's approval of the additional disclosures.
    pub appendix: Vec<(i64, i64)>,
    pub versions: Vec<i64>,
    pub sources: Vec<i64>,
    pub names: bool,
    pub diffs: bool,
    pub sessions: bool,
    pub events: Vec<(String, String)>,
    pub frames: Vec<String>,
    /// Digests are matched in the exact frame order sent to both renderers.
    /// Consent is per occurrence, including byte-identical duplicate captures.
    pub frame_hashes: Vec<String>,
    pub originals: Vec<usize>,
    pub retained: Option<usize>,
    pub deleted: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fragment {
    pub kind: EditKind,
    pub text: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineBar {
    pub start_ms: i64,
    pub end_ms: i64,
    pub tone: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineLane {
    pub label: String,
    pub bars: Vec<TimelineBar>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineSpec {
    pub start_ms: i64,
    pub end_ms: i64,
    pub lanes: Vec<TimelineLane>,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Block {
    pub style: String,
    pub text: String,
    pub marks: Vec<Fragment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline: Option<TimelineSpec>,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Picture {
    pub id: i64, // positive = immutable chat attachment, zero = next selected project frame
    pub caption: String,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Document {
    pub english: bool,
    pub blocks: Vec<Block>,
    pub pictures: Vec<Picture>,
}

impl Document {
    pub(crate) fn line(&mut self, style: &str, text: impl Into<String>) {
        let text = text.into();
        if !text.trim().is_empty() {
            self.blocks.push(Block {
                style: style.into(),
                text,
                marks: vec![],
                timeline: None,
            });
        }
    }
    pub(crate) fn timeline(&mut self, caption: String, spec: TimelineSpec) {
        self.blocks.push(Block {
            style: "label".into(),
            text: caption,
            marks: vec![],
            timeline: Some(spec),
        });
    }
    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// Only visible text is admitted. Links, HTML, embedded image alt text and
// code-fence attributes never turn into an annotation, a file or a request.
pub fn preview(source: &str) -> Document {
    let mut doc = Document::default();
    for (style, text) in markdown_parts(source) {
        doc.line(style, text);
    }
    doc
}
pub fn markdown(source: &str) -> String {
    preview(source).text()
}
fn markdown_parts(source: &str) -> Vec<(&'static str, String)> {
    use pulldown_cmark::HeadingLevel;
    let mut parts = Vec::new();
    let mut out = String::new();
    let mut image = 0usize;
    let mut quotes = 0usize;
    let mut lists = Vec::<Option<u64>>::new();
    let mut style = "body";
    let mut flush = |style: &'static str, out: &mut String| {
        let value = if style == "code" {
            out.trim_end_matches('\n')
        } else {
            out.trim()
        };
        if !value.is_empty() && value != "•" {
            parts.push((style, value.to_owned()));
        }
        out.clear();
    };
    for event in Parser::new(source) {
        match event {
            Event::Start(Tag::Image { .. }) => image += 1,
            Event::End(TagEnd::Image) => image = image.saturating_sub(1),
            _ if image > 0 => {}
            Event::Start(Tag::Heading { level, .. }) => {
                flush(style, &mut out);
                style = match level {
                    HeadingLevel::H1 | HeadingLevel::H2 => "question",
                    _ => "subheading",
                };
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush(style, &mut out);
                quotes += 1;
                style = "quote";
            }
            Event::Start(Tag::CodeBlock(_)) => {
                flush(style, &mut out);
                style = "code";
            }
            Event::Start(Tag::List(n)) => {
                flush(style, &mut out);
                lists.push(n);
            }
            Event::Start(Tag::Item) => {
                flush(style, &mut out);
                style = if lists.len() > 1 { "nested" } else { "bullet" };
                if let Some(Some(n)) = lists.last_mut() {
                    out.push_str(&format!("{}. ", *n));
                    *n = n.saturating_add(1);
                } else {
                    out.push_str("• ");
                }
            }
            Event::End(
                end @ (TagEnd::Paragraph
                | TagEnd::Item
                | TagEnd::List(_)
                | TagEnd::Heading(_)
                | TagEnd::CodeBlock
                | TagEnd::BlockQuote(_)),
            ) => {
                flush(style, &mut out);
                match end {
                    TagEnd::BlockQuote(_) => quotes = quotes.saturating_sub(1),
                    TagEnd::List(_) => {
                        lists.pop();
                    }
                    _ => {}
                }
                style = if quotes > 0 {
                    "quote"
                } else if !lists.is_empty() {
                    "nested"
                } else {
                    "body"
                };
            }
            Event::Rule => flush(style, &mut out),
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            Event::Text(s) | Event::Code(s) => out.push_str(&s),
            _ => {}
        }
    }
    flush(style, &mut out);
    parts
}

pub fn redacted(text: &str, terms: &str) -> String {
    let mut output = text.to_owned();
    for term in terms.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = term.to_lowercase();
        let mut next = String::new();
        let mut start = 0;
        let mut bytes = Vec::new();
        let mut lowered = String::new();
        for (i, c) in output.char_indices() {
            for l in c.to_lowercase() {
                bytes.extend(std::iter::repeat_n((i, i + c.len_utf8()), l.len_utf8()));
                lowered.push(l);
            }
        }
        for (at, _) in lowered.match_indices(&pattern) {
            if bytes[at].0 < start {
                continue;
            }
            next.push_str(&output[start..bytes[at].0]);
            next.push_str("•••");
            start = bytes[at + pattern.len() - 1].1;
        }
        next.push_str(&output[start..]);
        output = next;
    }
    output
}

pub fn duration(ms: u64) -> String {
    if ms < 1000 {
        return "不足 1 秒".into();
    }
    let seconds = ms / 1000;
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s} 秒"),
        (0, m, 0) => format!("{m} 分钟"),
        (0, m, s) => format!("{m} 分 {s} 秒"),
        (h, m, s) => format!("{h} 小时 {m} 分 {s} 秒"),
    }
}
fn timestamp(raw: &str) -> Result<String> {
    let dt = DateTime::parse_from_rfc3339(raw)?;
    Ok(dt.format("%Y-%m-%d %H:%M:%S %:z").to_string())
}

pub fn interval(v: &Visit) -> String {
    interval_for(v, false)
}
pub fn interval_for(v: &Visit, en: bool) -> String {
    let o = &v.observation;
    let start = DateTime::parse_from_rfc3339(&o.started);
    let end = DateTime::parse_from_rfc3339(&o.ended);
    let range = match (start, end) {
        (Ok(a), Ok(b)) if a.date_naive() == b.date_naive() && a.offset() == b.offset() => format!(
            "{}–{}",
            a.format("%Y-%m-%d %H:%M:%S"),
            b.format("%H:%M:%S %:z")
        ),
        (Ok(a), Ok(b)) => format!(
            "{} – {}",
            a.format("%Y-%m-%d %H:%M:%S %:z"),
            b.format("%Y-%m-%d %H:%M:%S %:z")
        ),
        _ => String::new(),
    };
    if en {
        let s = o.ms / 1000;
        let elapsed = if s == 0 {
            "<1 sec".to_owned()
        } else {
            format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        };
        return format!(
            "{}    {range}    {elapsed}",
            if o.source == "web" { "Web" } else { "Desktop" }
        );
    }
    format!(
        "{}    {range}    {}",
        if o.source == "web" {
            "网页"
        } else {
            "桌面"
        },
        duration(o.ms)
    )
}
fn version_label(e: &Entry, names: bool, en: bool) -> Result<String> {
    let name = if names {
        format!(
            "{}    ",
            e.name.rsplit(['/', '\\']).next().unwrap_or_default()
        )
    } else {
        String::new()
    };
    let t = DateTime::parse_from_rfc3339(&e.time)?;
    let local = e
        .offset
        .and_then(|minutes| chrono::FixedOffset::east_opt(minutes.checked_mul(60)?))
        .map(|tz| t.with_timezone(&tz))
        .unwrap_or(t);
    if en {
        return Ok(format!(
            "{name}Version {}    {}",
            e.ordinal.context("版本不可用")?,
            local.format("%Y-%m-%d %H:%M:%S %:z")
        ));
    }
    Ok(format!(
        "{name}第 {} 版    {}",
        e.ordinal.context("版本不可用")?,
        local.format("%Y-%m-%d %H:%M:%S %:z")
    ))
}
fn session_label(kind: &str, en: bool) -> Option<&'static str> {
    crate::coverage::label(kind, en)
}

pub fn purpose(raw: &str, en: bool) -> &str {
    if !en {
        return raw;
    }
    match raw {
        "论文写作" => "Essay writing",
        "文档编辑" => "Document editing",
        "表格制作" => "Spreadsheet work",
        "资料检索" => "Research",
        "核实信息" => "Fact-checking",
        "语言润色" => "Language editing",
        "编程" => "Programming",
        "其他" => "Other",
        _ => raw,
    }
}
pub fn description(status: &str, en: bool) -> &'static str {
    if !en {
        return ai::label(status);
    }
    match status {
        "used" => "AI used",
        "browsed" => "Browsing only",
        "mistake" => "Incorrect match",
        "none" => "No AI use declared",
        "manual" => "Student note",
        _ => "Unconfirmed",
    }
}

pub(crate) fn compose(db: &Connection, options: &Selection, en: bool) -> Result<Document> {
    let mut merged_options = options.clone();
    if let Some(audit) = merged_options.audit.as_mut() {
        if let Ok(raw) = schema::get(db, crate::coverage::GAP_REASON_KEY) {
            if let Ok(saved) = serde_json::from_str::<BTreeMap<String, String>>(&raw) {
                for (key, value) in saved {
                    audit
                        .reasons
                        .entry(format!("gap:{key}"))
                        .or_insert(value);
                }
            }
        }
    }
    let options = &merged_options;
    let tr = |zh: &'static str, english: &'static str| if en { english } else { zh };
    let mut entries = schema::list(db, "")?;
    ai::number_versions(&mut entries);
    let activity = Activity::project(&entries)?;
    if !activity.protected.is_empty() {
        let approvals: HashSet<_> = options.originals.iter().copied().collect();
        ensure!(
            options.frames.len() == options.frame_hashes.len()
                && options.frame_hashes.iter().enumerate().all(|(i, hash)| {
                    approvals.contains(&i)
                        || (hash.len() == 64
                            && hash.bytes().all(|b| b.is_ascii_hexdigit())
                            && !activity.protected.contains(&hash.to_ascii_lowercase()))
                }),
            "所选画面中有聊天截图的原图，请重新核对并逐张确认。"
        );
    }
    let selected = options
        .notes
        .iter()
        .filter(|x| x.selected())
        .collect::<Vec<_>>();
    let mut seen = HashSet::new();
    ensure!(selected.iter().all(|c| seen.insert(c.id)), "重复的说明");
    let sources = research::sources(db)?;
    let citation = |id| {
        sources
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.formatted.clone())
            .context("所选资料已不可用，请取消或重新选择")
    };
    let version = |id| {
        entries
            .iter()
            .find(|e| e.id == id && ai::is_version(e))
            .context("所选版本已不可用，请取消或重新选择")
    };
    let mut result = Document {
        english: en,
        ..Default::default()
    };
    let with_ai = !selected.is_empty() || !options.appendix.is_empty();
    let title = if with_ai {
        tr("写作过程与 AI 使用说明", "Writing process and AI use")
    } else {
        tr("写作过程报告", "Writing process report")
    };
    let name = options.alias.trim();
    result.line("title", if name.is_empty() { title } else { name });
    let mut header = Vec::new();
    if !name.is_empty() {
        header.insert(0, title);
    }
    if !options.author.trim().is_empty() {
        header.push(options.author.trim());
    }
    result.line("meta", header.join("     "));
    crate::coverage::add(&mut result, options, &activity, en)?;
    let header_size = result.blocks.len();
    let mut number = 0;
    let mut has_times = false;
    let mut seen_images = 0usize;
    for choice in selected {
        let n = activity
            .note(choice.id)
            .filter(|n| activity.eligible(n))
            .context("所选说明已标为误判或不存在，请重新选择")?;
        let s = &n.statement;
        let visit = activity.visit(s.visit);
        number += 1;
        let hidden_interval = options.audit.is_some()
            && s.visit != 0
            && !options.appendix.iter().any(|(id, _)| *id == s.visit);
        let tool = if s.tool.is_empty() || hidden_interval {
            tr("学生说明", "Student note")
        } else {
            s.tool.as_str()
        };
        let mut heading = format!("{} {number:03}    {tool}", tr("记录", "Entry"));
        if choice.text && !s.purpose.is_empty() {
            heading.push_str(&format!("    {}", purpose(&s.purpose, en)));
        }
        result.line("heading", heading);
        if choice.text {
            let plain = markdown_parts(&s.markdown);
            ensure!(
                !plain.is_empty()
                    || !matches!(s.status.as_str(), "pending" | "manual")
                    || !s.purpose.is_empty(),
                "说明没有可分享的正文，请选截图或填写文字"
            );
            result.line(
                "body",
                match s.status.as_str() {
                    "none" => tr(
                        "学生自述    我在这份作品中未使用 AI。",
                        "Student statement    I did not use AI for this work.",
                    ),
                    "manual" | "pending" => tr("学生自述", "Student statement"),
                    _ => {
                        if s.status == "browsed" {
                            tr("学生自述    只是浏览", "Student statement    Browsing only")
                        } else {
                            tr("学生自述    使用了 AI", "Student statement    AI used")
                        }
                    }
                },
            );
            for (style, text) in plain {
                result.line(style, text);
            }
        }
        if choice.version && (options.audit.is_none() || options.versions.contains(&s.version)) {
            result.line(
                "body",
                format!(
                    "{}    {}",
                    tr("关联作品", "Linked work"),
                    version_label(version(s.version)?, options.names, en)?
                ),
            );
        }
        if choice.excerpt
            && (s.version == 0 || options.audit.is_none() || options.versions.contains(&s.version))
        {
            ensure!(!s.excerpt.trim().is_empty(), "作品节选已不可用");
            result.line("label", tr("学生选录的作品片段", "Selected excerpt"));
            result.line("quote", s.excerpt.trim());
        }
        if choice.source && (options.audit.is_none() || options.sources.contains(&s.source)) {
            result.line(
                "body",
                format!(
                    "{}    {}",
                    tr("关联资料", "Linked source"),
                    citation(s.source)?
                ),
            );
        }
        if choice.time && options.audit.is_none() {
            let v = visit.context("此说明没有设备时段")?;
            result.line(
                "meta",
                format!(
                    "{}    {}",
                    tr("设备记录    前台停留", "Device record    Foreground time"),
                    interval_for(v, en)
                ),
            );
            has_times = true;
        }
        ensure!(
            choice.images.iter().all(|id| n.images.contains(id)),
            "截图与所选修订不符"
        );
        let mut index = 0;
        for id in n.images.iter().filter(|id| choice.images.contains(id)) {
            let e = entries
                .iter()
                .find(|e| e.id == *id && e.kind == "ai.image")
                .context("找不到所选图片")?;
            let bytes = objects::read(db, &e.hash).context("无法校验这张图片，请重新选择")?;
            seen_images = seen_images.saturating_add(bytes.len());
            ensure!(
                seen_images <= 256 * 1024 * 1024,
                "所选聊天截图合计过大，请分开导出"
            );
            index += 1;
            result.pictures.push(Picture {
                id: *id,
                caption: format!(
                    "{} {number:03}    {tool}    {} {index}",
                    tr("记录", "Entry"),
                    tr("聊天截图", "Chat screenshot")
                ),
            });
        }
        ensure!(index == choice.images.len(), "截图重复或不可用");
        if index > 0 {
            result.line(
                "meta",
                if en {
                    format!("Figure {number:03}    Selected chat screenshots    {index}")
                } else {
                    format!("附图 {number:03}    学生选取的聊天截图，共 {index} 张")
                },
            );
        }
    }

    let mut versions = options
        .versions
        .iter()
        .map(|&id| version(id))
        .collect::<Result<Vec<_>>>()?;
    versions.sort_by_key(|e| e.id);
    versions.dedup_by_key(|e| e.id);
    if !versions.is_empty() {
        result.line("heading", tr("作品版本", "Document versions"));
        let mut files = HashMap::new();
        for v in &versions {
            let next = files.len() + 1;
            let file = files.entry(v.resource.as_str()).or_insert(next);
            let prefix = if options.names {
                String::new()
            } else {
                format!("{} {file}    ", tr("作品", "Document"))
            };
            result.line("body", {
                let discovery = if v.detail.contains(crate::workspace::REOPENED) {
                    tr(
                        "    重开后发现，时间为发现时间",
                        "    Discovered on reopen, time of discovery",
                    )
                } else {
                    ""
                };
                format!(
                    "{prefix}{}{discovery}",
                    version_label(v, options.names, en)?
                )
            });
        }
    }
    if options.diffs {
        if options.audit.is_none() {
            ensure!(
                versions.len() == 2
                    && !versions[0].resource.is_empty()
                    && versions[0].resource == versions[1].resource,
                "展示正文改动需明确选择同一文件的两个版本"
            );
        }
        let mut prior = HashMap::new();
        let mut docs = HashMap::new();
        for b in versions.iter().copied() {
            let next = docs.len() + 1;
            let file_number = *docs.entry(&b.resource).or_insert(next);
            if b.resource.is_empty() {
                continue;
            }
            let Some(a) = prior.insert(&b.resource, b) else {
                continue;
            };
            let doc = if options.names {
                b.name
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            } else {
                format!("{} {}", tr("作品", "Document"), file_number)
            };
            result.line(
            "label",
            if en {
                format!(
                    "{doc}    Version {} → {}    Underline marks new wording. Strikethrough marks deletions.",
                    a.ordinal.unwrap(),
                    b.ordinal.unwrap()
                )
            } else {
                format!(
                    "{doc}    第 {} 版 → 第 {} 版   下划线为新增或替换，删除线为删去",
                    a.ordinal.unwrap(),
                    b.ordinal.unwrap()
                )
            },
        );
            let (summary, changes) =
                document::diff(db, &b.name, &a.hash, &b.hash, &options.redactions)?;
            if changes.is_empty() {
                result.line(
                    "body",
                    if summary.contains("SHA-256") {
                        tr(
                            "该格式无法可靠比较正文。",
                            "Text comparison is unavailable for this format.",
                        )
                    } else if en {
                        "No comparable text changes were found."
                    } else {
                        &summary
                    },
                );
            }
            for change in changes {
                let marks: Vec<_> = change
                    .runs
                    .into_iter()
                    .map(|r| Fragment {
                        kind: r.kind,
                        text: if en && r.text == "••• 已隐藏段落" {
                            "••• Redacted paragraph".into()
                        } else {
                            r.compact.unwrap_or(r.text)
                        },
                    })
                    .collect();
                let text = marks.iter().map(|m| m.text.as_str()).collect::<String>();
                result.blocks.push(Block {
                    style: "diff".into(),
                    text,
                    marks,
                    timeline: None,
                });
            }
            if summary.contains("预览已截断") {
                result.line(
                    "meta",
                    tr(
                        "较长的比较仅展示部分改动。",
                        "Only part of this long comparison is shown.",
                    ),
                );
            }
        }
    }
    if !options.sources.is_empty() {
        result.line("heading", tr("参考资料", "References"));
        for (i, &id) in options.sources.iter().enumerate() {
            result.line("body", format!("[{}]   {}", i + 1, citation(id)?));
        }
    }
    for (i, frame) in options.frames.iter().enumerate() {
        let caption = format!(
            "{} {}    {}",
            tr("写作画面", "Writing screenshot"),
            i + 1,
            timestamp(frame)?
        );
        result.pictures.push(Picture { id: 0, caption });
    }
    if !options.frames.is_empty() && options.audit.is_none() {
        result.line(
            "heading",
            if en {
                format!("Writing screenshots    {}", options.frames.len())
            } else {
                format!("附图    写作画面，共 {} 张", options.frames.len())
            },
        );
    }
    if options.sessions && options.audit.is_none() {
        let mut events = options
            .events
            .iter()
            .map(|(time, kind)| (time, kind))
            .chain(
                entries
                    .iter()
                    .filter(|e| {
                        e.kind.starts_with("coverage.")
                            || matches!(e.kind.as_str(), "ai.gap" | "ai.resumed")
                    })
                    .map(|e| (&e.time, &e.kind)),
            )
            .filter_map(|(t, k)| session_label(k, en).map(|label| (t, label)))
            .collect::<Vec<_>>();
        events.sort_by_key(|(t, _)| *t);
        if !events.is_empty() {
            result.line("heading", tr("记录时间与缺口", "Recording times and gaps"));
        }
        for (t, label) in events {
            result.line("bullet", format!("{}   {label}", timestamp(t)?));
        }
    }
    if !options.appendix.is_empty() {
        let visits = activity
            .visits
            .iter()
            .filter(|v| v.status != "mistake")
            .collect::<Vec<_>>();
        let expected = visits.iter().map(|v| (v.id, v.note)).collect::<Vec<_>>();
        let selected: HashSet<_> = options.appendix.iter().copied().collect();
        ensure!(
            (options.audit.is_some()
                && selected.len() == options.appendix.len()
                && expected.iter().filter(|id| selected.contains(id)).count() == selected.len())
                || expected == options.appendix,
            "时段或确认状态已变化，请重新核对附录"
        );
        result.line(
            "heading",
            if selected.len() == expected.len() {
                tr(
                    "设备记录    全部已识别的前台时段",
                    "Device record    All identified foreground intervals",
                )
            } else {
                tr(
                    "设备记录    已分享的前台时段",
                    "Device record    Shared foreground intervals",
                )
            },
        );
        for v in visits.into_iter().rev() {
            if !selected.contains(&(v.id, v.note)) {
                continue;
            }
            if options.audit.is_some() {
                crate::disclosure::status(&mut result, v, &activity, options);
                continue;
            }
            result.line(
                "label",
                format!("{}      {}", v.observation.tool, description(&v.status, en)),
            );
            result.line("body", interval_for(v, en));
        }
        has_times = true;
    }
    let has_signals = options.audit.as_ref().is_some_and(|a| {
        a.signals
            .iter()
            .any(|(_, k, _)| crate::coverage::label(k, en).is_some())
            || entries
                .iter()
                .any(|e| crate::coverage::label(&e.kind, en).is_some())
    });
    ensure!(
        result.blocks.len() > header_size
            || !options.deleted.is_empty()
            || has_signals
            || options.audit.is_some()
                && (options.retained.is_some_and(|n| n > 0)
                    || !activity.visits.is_empty()
                    || entries.iter().any(ai::is_version)
                    || !sources.is_empty()
                    || !ai::prepared(db)?.is_empty()),
        "请至少选一条说明、一张图片、一个版本、资料或会话记录"
    );
    if options.audit.is_some() {
        crate::disclosure::describe(
            &mut result,
            options,
            &entries,
            &activity,
            &sources,
            &ai::prepared(db)?,
        )?;
        if !result.pictures.is_empty() {
            let count = result.pictures.len();
            result.line(
                "heading",
                if en {
                    format!("Figures    {count}")
                } else {
                    format!("证据附图    共 {count} 张")
                },
            );
        }
    } else if has_times {
        result.line("meta",tr("前台停留仅表示工具当时可见，不能据此判断是否发生对话。暂停、未授权与失联时段可能没有记录。","Foreground time cannot establish that a conversation took place. Paused, disconnected or unauthorized intervals may be missing."));
    }
    for block in &mut result.blocks {
        if options.audit.is_some()
            && matches!(
                block.style.as_str(),
                "question" | "subheading" | "bullet" | "nested"
            )
        {
            block.text = block
                .text
                .strip_prefix("• ")
                .unwrap_or(&block.text)
                .to_string();
            if matches!(block.style.as_str(), "bullet" | "nested") {
                block.style = "body".into();
            }
        }
        let safe = redacted(&block.text, &options.redactions);
        if safe != block.text {
            block.marks.clear();
            block.text = safe;
        }
    }
    for p in &mut result.pictures {
        p.caption = redacted(&p.caption, &options.redactions);
    }
    Ok(result)
}
