//! Teacher reports use a single, deterministic disclosure plan on both platforms.
//! Rows refer to stable local IDs. Labels never carry excluded names or content.
use crate::{
    ai::{self, Activity},
    coverage,
    report::{self, Document, Selection},
    research, schema, Entry, Source,
};
use anyhow::{ensure, Context, Result};
use chrono::DateTime;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Audit {
    // (timestamp, allow-listed event kind, scope flags or foreground name)
    pub signals: Vec<(String, String, String)>,
    // (stable occurrence ID, captured timestamp, digest)
    pub withheld: Vec<(String, String, String)>,
    pub reasons: BTreeMap<String, String>,
    pub apps: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Omission {
    pub key: String,
    pub zh: String,
    pub en: String,
}
impl Omission {
    pub fn label(&self, en: bool) -> &str {
        if en {
            &self.en
        } else {
            &self.zh
        }
    }
}
fn stamp(raw: &str) -> Result<String> {
    Ok(DateTime::parse_from_rfc3339(raw)?
        .format("%Y-%m-%d %H:%M:%S %:z")
        .to_string())
}
fn range<'a>(times: impl Iterator<Item = &'a str>) -> Result<String> {
    let mut times = times
        .map(DateTime::parse_from_rfc3339)
        .collect::<Result<Vec<_>, _>>()?;
    times.sort_unstable();
    let Some(start) = times.first() else {
        return Ok(String::new());
    };
    let end = times.last().unwrap();
    let fmt = "%Y-%m-%d %H:%M:%S %:z";
    Ok(if start == end {
        start.format(fmt).to_string()
    } else {
        format!("{} – {}", start.format(fmt), end.format(fmt))
    })
}
fn protected(a: &Activity, hash: &str) -> bool {
    a.legacy_pictures
        || (!a.protected.is_empty()
            && (hash.len() != 64 || a.protected.contains(&hash.to_ascii_lowercase())))
}
fn comparable(versions: &[&Entry]) -> bool {
    let mut seen = HashSet::new();
    versions
        .iter()
        .any(|v| !v.resource.is_empty() && !seen.insert(&v.resource))
}
pub fn omissions(
    o: &Selection,
    entries: &[Entry],
    activity: &Activity,
    sources: &[Source],
    prepared: &[i64],
) -> Result<Vec<Omission>> {
    let audit = o.audit.as_ref().context("请重新打开分享范围")?;
    ensure!(
        o.retained == Some(o.frames.len() + audit.withheld.len())
            && o.frames.len() == o.frame_hashes.len(),
        "保留的画面数量已变化，请重新预览"
    );
    ensure!(
        o.originals.is_empty() && o.frame_hashes.iter().all(|h| !protected(activity, h)),
        "请仅分享已遮挡的副本"
    );
    let mut rows = vec![];
    let mut add = |key: String, zh: &str, en: &str, detail: String| {
        let text = |s: &str| format!("{s}  {detail}").trim_end().to_owned();
        rows.push(Omission {
            key,
            zh: text(zh),
            en: text(en),
        });
    };
    for (id, time, hash) in &audit.withheld {
        if !protected(activity, hash) {
            add(
                format!("frame:{id}"),
                "录制截图",
                "Screenshot",
                stamp(time)?,
            );
        }
    }
    let versions: Vec<_> = entries.iter().filter(|e| ai::is_version(e)).collect();
    let chosen: HashSet<_> = o.versions.iter().copied().collect();
    let selected: Vec<_> = versions
        .iter()
        .copied()
        .filter(|v| chosen.contains(&v.id))
        .collect();
    let by_id: HashMap<_, _> = entries.iter().map(|e| (e.id, e)).collect();
    for v in &versions {
        if !chosen.contains(&v.id) {
            add(
                format!("version:{}", v.id),
                "文档版本",
                "Document version",
                format!("#{}  {}", v.id, stamp(&v.time)?),
            );
        }
    }
    if !selected.is_empty() && !o.names {
        add(
            "names".into(),
            "文件名",
            "File names",
            range(selected.iter().map(|v| v.time.as_str()))?,
        );
    }
    if comparable(&selected) && !o.diffs {
        add(
            "diffs".into(),
            "文档正文改动",
            "Document text changes",
            range(selected.iter().map(|v| v.time.as_str()))?,
        );
    }
    let listed: HashSet<_> = o.sources.iter().copied().collect();
    for s in sources {
        if !listed.contains(&s.id) {
            let when = by_id
                .get(&s.id)
                .map(|e| stamp(&e.time))
                .transpose()?
                .unwrap_or_default();
            add(
                format!("source:{}", s.id),
                "参考资料",
                "Reference",
                format!("#{}  {when}", s.id),
            );
        }
    }
    let has_signal = |kind: &str| audit.signals.iter().any(|(_, k, _)| k == kind);
    if !o.sessions
        && (has_signal("session.started")
            || has_signal("session.ended")
            || has_signal("session.resumed"))
    {
        add(
            "sessions".into(),
            "会话明细",
            "Session details",
            range(
                audit
                    .signals
                    .iter()
                    .filter(|(_, k, _)| k.starts_with("session."))
                    .map(|(t, _, _)| t.as_str()),
            )?,
        );
    }
    if !audit.apps && has_signal("activity.app") {
        add(
            "apps".into(),
            "前台应用切换",
            "Foreground app switches",
            range(
                audit
                    .signals
                    .iter()
                    .filter(|(_, k, _)| k == "activity.app")
                    .map(|(t, _, _)| t.as_str()),
            )?,
        );
    }
    if !o.redactions.trim().is_empty() {
        add(
            format!("text:{}", crate::sha256(o.redactions.as_bytes())),
            "文字遮挡",
            "Text redaction",
            String::new(),
        );
    }
    let notes: HashMap<_, _> = o
        .notes
        .iter()
        .filter(|x| x.selected())
        .map(|n| (n.id, n))
        .collect();
    let mut required: HashSet<_> = prepared.iter().copied().collect();
    required.extend(notes.keys().copied());
    for n in &activity.notes {
        if !activity.eligible(n) || !required.contains(&n.id) {
            continue;
        }
        let s = &n.statement;
        let detail = format!("#{}  {}", n.id, stamp(&n.time)?);
        let Some(c) = notes.get(&n.id) else {
            add(
                format!("note:{}", n.id),
                "学生声明及其附件",
                "Student statement and attachments",
                detail,
            );
            continue;
        };
        for (key, zh, en, missing) in [
            (
                "text",
                "学生声明",
                "Student statement",
                !c.text
                    && (!s.purpose.is_empty()
                        || !s.markdown.trim().is_empty()
                        || matches!(s.status.as_str(), "used" | "browsed" | "none")),
            ),
            (
                "excerpt",
                "作品节选",
                "Work excerpt",
                !c.excerpt && !s.excerpt.is_empty(),
            ),
            (
                "work",
                "关联版本",
                "Linked version",
                !c.version && chosen.contains(&s.version),
            ),
            (
                "source",
                "关联资料",
                "Linked reference",
                !c.source && listed.contains(&s.source),
            ),
        ] {
            if missing {
                add(format!("note:{}:{key}", n.id), zh, en, detail.clone());
            }
        }
        for (i, id) in n.images.iter().enumerate() {
            if !c.images.contains(id) {
                add(
                    format!("image:{}:{id}", n.id),
                    "对话截图",
                    "Chat screenshot",
                    format!("{detail}  ({})", i + 1),
                );
            }
        }
    }
    let shown: HashSet<_> = o.appendix.iter().copied().collect();
    ensure!(
        shown.len() == o.appendix.len()
            && shown.iter().all(|&(id, note)| {
                activity
                    .visit(id)
                    .is_some_and(|v| v.status != "mistake" && v.note == note)
            }),
        "时段或确认状态已变化，请重新核对附录"
    );
    for v in &activity.visits {
        if v.status != "mistake" && !shown.contains(&(v.id, v.note)) {
            add(
                format!("visit:{}", v.id),
                "工具前台时段",
                "Foreground tool interval",
                format!(
                    "{} – {}",
                    stamp(&v.observation.started)?,
                    stamp(&v.observation.ended)?
                ),
            );
        }
    }
    let mut ids = HashSet::new();
    ensure!(
        rows.iter().all(|row| ids.insert(&row.key)),
        "重复的省略项，请重新预览"
    );
    Ok(rows)
}

pub(crate) fn review(db: &Connection, o: &Selection) -> Result<Vec<Omission>> {
    let entries = schema::list(db, "")?;
    omissions(
        o,
        &entries,
        &Activity::project(&entries)?,
        &research::sources(db)?,
        &ai::prepared(db)?,
    )
}

pub fn valid_reason(s: &str) -> bool {
    let s = s.trim();
    s.chars().count() <= 500
        && s.chars().any(char::is_alphanumeric)
        && !s.chars().any(|c| c.is_control() && !c.is_whitespace())
}
fn checked_reason<'a>(audit: &'a Audit, row: &Omission) -> Result<&'a str> {
    let reason = audit
        .reasons
        .get(&row.key)
        .map(|s| s.trim())
        .unwrap_or_default();
    ensure!(
        valid_reason(reason),
        "请逐项填写省略理由，每项最多 500 个字符"
    );
    Ok(reason)
}

/// Report observed facts independently of the text or images chosen for sharing.
/// Never include raw error details, private paths, URLs or omitted tool names.
pub(crate) fn describe(
    out: &mut Document,
    o: &Selection,
    entries: &[Entry],
    activity: &Activity,
    sources: &[Source],
    prepared: &[i64],
) -> Result<()> {
    let Some(audit) = &o.audit else { return Ok(()) };
    let en = out.english;
    let tr = |zh: &'static str, english: &'static str| if en { english } else { zh };
    let rows = omissions(o, entries, activity, sources, prepared)?;
    let shared: HashSet<_> = o.appendix.iter().copied().collect();
    let hidden_tools = activity
        .visits
        .iter()
        .filter(|v| !shared.contains(&(v.id, v.note)))
        .map(|v| v.observation.tool.to_lowercase())
        .collect::<HashSet<_>>();
    let mut events = Vec::new();
    let mut scopes = Vec::new();
    let mut sessions = 0;
    let mut switches = 0;
    let mut gaps = 0;
    let mut excluded = 0;
    for (time, kind, detail) in &audit.signals {
        let Some(label) = coverage::label(kind, en) else {
            continue;
        };
        let time = DateTime::parse_from_rfc3339(time)?;
        if kind == "session.started" {
            sessions += 1;
        }
        if kind == "scope.changed" {
            let scope = coverage::scope(detail, en);
            if !scope.is_empty() && !scopes.contains(&scope) {
                scopes.push(scope.clone());
            }
            events.push((time, format!("{label}    {scope}"), false));
            continue;
        }
        if kind == "activity.app" {
            switches += 1;
            if !audit.apps {
                continue;
            }
            let safe = detail.trim();
            if !safe.is_empty()
                && !hidden_tools
                    .iter()
                    .any(|name| safe.to_lowercase().contains(name))
                && safe.chars().count() <= 128
                && !safe.contains(['/', '\\', '@', ':'])
                && !safe.chars().any(char::is_control)
            {
                events.push((time, format!("{label}    {safe}"), false));
            } else {
                events.push((time, label.to_owned(), false));
            }
            continue;
        }
        let gap = coverage::is_gap(kind);
        if gap {
            gaps += 1;
        }
        if matches!(
            kind.as_str(),
            "activity.excluded" | "capture.excluded" | "ai.excluded"
        ) {
            excluded += 1;
        }
        if !gap
            && !matches!(
                kind.as_str(),
                "ai.resumed" | "ai.gapEnded" | "ai.returned" | "coverage.resumed"
                    | "activity.returned" | "activity.resumed" | "ai.pending" | "ai.pendingEnded"
            )
            && (o.sessions || !kind.starts_with("session."))
        {
            events.push((time, label.to_string(), false));
        }
    }
    for e in entries {
        if let Some(label) = coverage::label(&e.kind, en) {
            let parsed_time = DateTime::parse_from_rfc3339(&e.time)?;
            let gap = coverage::is_gap(&e.kind);
            if gap {
                gaps += 1;
            }
            if e.kind == "ai.excluded" {
                excluded += 1;
            }
            if !gap
                && !matches!(
                    e.kind.as_str(),
                    "ai.resumed" | "ai.gapEnded" | "ai.returned" | "coverage.resumed"
                        | "activity.returned" | "activity.resumed" | "ai.pending" | "ai.pendingEnded"
                )
            {
                events.push((parsed_time, label.to_string(), false));
            }
        }
    }
    out.line("heading", tr("记录范围与缺口", "Coverage and gaps"));
    if scopes.is_empty() {
        out.line(
            "meta",
            if sessions == 0 {
                tr(
                    "未记录会话范围，文件版本可单独对账。",
                    "No session scope recorded. File versions can be reconciled independently.",
                )
            } else {
                tr(
                    "旧会话未保存采集范围，无法核实覆盖情况。",
                    "Legacy sessions have no recorded scope. Coverage is unknown.",
                )
            },
        );
    } else {
        for scope in scopes {
            out.line("body", scope);
        }
    }
    out.line("meta",if en { format!("Sessions {sessions}    App switches {switches}    Gap notices {gaps}    Scope exclusions {excluded}") }
        else {format!("录制会话 {sessions} 次    应用切换 {switches} 次    缺口提示 {gaps} 条    范围排除 {excluded} 条")});
    if !audit
        .signals
        .iter()
        .any(|(_, kind, flags)| kind == "scope.changed" && flags.split(',').any(|f| f == "web"))
        && !activity
            .visits
            .iter()
            .any(|v| v.observation.source == "web")
    {
        out.line(
            "meta",
            tr(
                "前台网站覆盖未记录。",
                "Foreground website coverage was not recorded.",
            ),
        );
    }
    if activity.visits.is_empty() {
        out.line(
            "meta",
            tr(
                "没有可核对的 AI 工具时段。",
                "No recorded AI tool intervals to review.",
            ),
        );
    }
    if o.retained == Some(0) && o.deleted.is_empty() {
        out.line(
            "meta",
            tr("没有留存的录制截图。", "No recording screenshots retained."),
        );
    }
    out.line("meta",tr("仅覆盖采样时可见的授权范围。网站识别依赖扩展和逐站授权。未记录、缺口或前台停留都不能判定是否使用了 AI。",
        "Only sampled, authorized foreground activity is covered. Website detection requires an extension and site grants. Missing evidence, gaps and foreground time do not establish whether AI was used."));
    let timings = coverage::timing_summary(
        audit
            .signals
            .iter()
            .map(|(t, k, _)| (t.as_str(), k.as_str()))
            .chain(entries.iter().map(|e| (e.time.as_str(), e.kind.as_str()))),
    );
    out.line("body", timings.overview(en));
    out.line("meta", tr("运行时长是已观察到的会话状态，不等同于全程连续截图或网页覆盖。各类缺口可能重叠，不应相加。竖线标记表示未知时长或单次提示。", "Active time measures observed session state, not continuous screenshots or website coverage. Gap categories may overlap and must not be added. Thin markers show unknown durations or one-time notices."));
    if let Some(spec) = timings.timeline_spec(en) {
        out.timeline(
            tr("录制时间轴（精确区间见下方明细）", "Recording timeline (exact intervals below)").to_owned(),
            spec,
        );
    }
    for (start, end) in &timings.active {
        let duration = coverage::readable_duration((*end - *start).num_seconds(), en);
        out.line(
            "meta",
            format!(
                "{}  {} – {}  {}",
                tr("已知运行区间", "Observed active interval"),
                start.format("%Y-%m-%d %H:%M:%S %:z"),
                end.format("%Y-%m-%d %H:%M:%S %:z"),
                duration
            ),
        );
    }
    // Every system gap comes from the canonical pairing model. Selection never
    // filters this list; only user-written explanations are added beside it.
    if !timings.items.is_empty() {
        out.line("label", tr("覆盖异常与缺口明细", "Coverage exceptions and gaps"));
    }
    for item in &timings.items {
        let start_text = item.start.format("%Y-%m-%d %H:%M:%S %:z");
        let when = if let Some(end) = item.end {
            let fmt = if item.start.date_naive() == end.date_naive()
                && item.start.offset() == end.offset()
            {
                "%H:%M:%S"
            } else {
                "%Y-%m-%d %H:%M:%S %:z"
            };
            format!(
                "{start_text} – {}  ({})",
                end.format(fmt),
                coverage::readable_duration((end - item.start).num_seconds(), en)
            )
        } else if item.point {
            format!("{start_text}  {}", tr("（单次提示 · 时长未知）", "(one-time notice · duration unknown)"))
        } else {
            format!("{start_text}  {}", tr("（时长未知）", "(duration unknown)"))
        };
        let mut name = coverage::label(&item.kind, en)
            .unwrap_or(if en { "Coverage exception" } else { "覆盖异常" })
            .to_owned();
        if coverage::cause_undetermined(&item.kind) {
            name.push_str(tr("  ·  原因未确定", "  ·  cause undetermined"));
        }
        out.line(if item.kind == "ai.pending" { "meta" } else { "gap" }, format!("{when}    {name}"));
        let reason_key = format!("gap:{}", item.key);
        if let Some(reason) = audit
            .reasons
            .get(&reason_key)
            .map(|s| s.trim())
            .filter(|s| valid_reason(s))
        {
            out.line("body", format!("{}    {reason}", tr("补充理由", "Supplied reason")));
        } else if coverage::needs_gap_reason(&item.kind) {
            out.line("missing", tr("未说明理由", "Reason not provided"));
        }
    }
    events.sort_by_key(|(t, _, _)| *t);
    for (time, label, _) in events {
        out.line(
            "meta",
            format!("{}    {label}", time.format("%Y-%m-%d %H:%M:%S %:z")),
        );
    }
    out.line("heading", tr("分享范围", "Disclosure"));
    let (v, r, f, n) = (
        o.versions.len(),
        o.sources.len(),
        o.frames.len(),
        o.notes.iter().filter(|c| c.selected()).count(),
    );
    out.line(
        "body",
        if en {
            format!(
                "Document versions {v}    References {r}    Screenshots {f}    Student notes {n}"
            )
        } else {
            format!("文档版本 {v} 个    参考资料 {r} 项    录制截图 {f} 张    学生声明 {n} 条")
        },
    );
    let protected = audit
        .withheld
        .iter()
        .filter(|(_, _, h)| protected(activity, h))
        .collect::<Vec<_>>();
    if !protected.is_empty() {
        let n = protected.len();
        let span = range(protected.iter().map(|(_, t, _)| t.as_str()))?;
        out.line("meta",if en {format!("Privacy protection    {n} original or duplicate screenshots withheld    {span}")}
            else {format!("隐私保护    自动隐藏聊天原图、重复副本或来源不明的截图 {n} 张    {span}")});
    }
    let corrected = activity
        .visits
        .iter()
        .filter(|v| v.status == "mistake")
        .collect::<Vec<_>>();
    if !corrected.is_empty() {
        let n = corrected.len();
        let span = range(
            corrected
                .iter()
                .flat_map(|v| [v.observation.started.as_str(), v.observation.ended.as_str()]),
        )?;
        out.line(
            "meta",
            if en {
                format!("Marked as incorrect by the student    {n} excluded intervals    {span}")
            } else {
                format!("学生标记为识别有误    排除 {n} 个时段    {span}")
            },
        );
    }
    out.line("meta",tr("仅列出可分享的证据，私人草稿和未授权内容不在范围内。附图按编号列在文末。","Only shareable evidence is included. Private drafts and unauthorized data are outside scope. Figures are indexed at the end."));
    if rows.is_empty() {
        out.line(
            "body",
            tr(
                "用户未省略可分享的证据。",
                "No shareable evidence omitted by the student.",
            ),
        );
    } else {
        out.line(
            "label",
            tr("用户省略的内容与理由", "Student omissions and reasons"),
        );
        for row in &rows {
            let reason = checked_reason(audit, row)?;
            out.line("body", format!("{}    {}", row.label(en), reason));
        }
    }
    Ok(())
}

pub(crate) fn status(out: &mut Document, v: &ai::Visit, activity: &Activity, o: &Selection) {
    let en = out.english;
    // A newer private draft must not replace an older explicitly shared declaration.
    let public = o
        .notes
        .iter()
        .filter(|c| c.text)
        .filter_map(|c| activity.note(c.id))
        .filter(|n| n.statement.visit == v.id)
        .max_by_key(|n| n.id);
    let declared = public.map_or("pending", |n| n.statement.status.as_str());
    let text = match (declared, en) {
        ("used", true) => "Declared AI use",
        ("used", false) => "已声明使用 AI",
        ("browsed", true) => "Declared browsing only",
        ("browsed", false) => "已声明只是浏览",
        (_, true) => "Potentially relevant, not a conclusion",
        (_, false) => "可能相关（不是定论）",
    };
    out.line("label", format!("{}    {text}", v.observation.tool));
    out.line("body", report::interval_for(v, en));
    let reason = public.map_or_else(|| !needs_reason(v), |n| explanation(&n.statement));
    if !reason {
        out.line(
            "missing",
            if en {
                "Reason not provided"
            } else {
                "未说明理由"
            },
        );
    } else if public.is_none() {
        out.line(
            "meta",
            if en {
                "Explanation not shared"
            } else {
                "说明未分享"
            },
        );
    }
}

pub(crate) fn explanation(statement: &ai::Statement) -> bool {
    if !matches!(statement.purpose.trim(), "" | "其他" | "Other") {
        return true;
    }
    report::preview(&statement.markdown).blocks.iter().any(|b| {
        !matches!(b.style.as_str(), "question" | "subheading")
            && b.text.chars().any(char::is_alphanumeric)
    })
}

pub fn needs_reason(v: &ai::Visit) -> bool {
    v.status != "mistake" && !v.explained
}
