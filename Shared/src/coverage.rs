//! A deleted capture and a screenshot omitted from a report are different.
//! Compare original capture instants, never the later deletion action. Past
//! captures have second resolution, so mark ambiguous boundaries separately.
use crate::{
    ai::Activity,
    report::{Document, Selection},
};
use anyhow::{ensure, Result};
use chrono::DateTime;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

#[derive(Debug, Default, Clone)]
pub struct Coverage {
    pub count: usize,
    pub overlap: usize,
    pub uncertain: usize,
    pub first: String,
    pub last: String,
    pub tools: BTreeMap<String, usize>,
}

pub fn analyze(raw: &[String], activity: &Activity) -> Result<Coverage> {
    let mut result = Coverage {
        count: raw.len(),
        ..Default::default()
    };
    if raw.is_empty() {
        return Ok(result);
    }
    let time = |s: &str| DateTime::parse_from_rfc3339(s).map(|d| d.timestamp_millis());
    let mut intervals = activity
        .visits
        .iter()
        .filter(|v| v.status != "mistake")
        .map(|v| {
            let o = &v.observation;
            Ok((time(&o.started)?, time(&o.ended)?, o.tool.as_str()))
        })
        .collect::<Result<Vec<_>>>()?;
    intervals.sort_by_key(|r| r.0);
    let mut times = raw
        .iter()
        .map(|s| Ok((time(s)?, s)))
        .collect::<Result<Vec<_>>>()?;
    times.sort_by_key(|r| r.0);
    let stamp = |s: &str| {
        DateTime::parse_from_rfc3339(s).map(|d| d.format("%Y-%m-%d %H:%M:%S %:z").to_string())
    };
    result.first = stamp(times[0].1)?;
    result.last = stamp(times[times.len() - 1].1)?;
    let mut cursor = 0;
    for (at, raw) in times {
        let end = at + if raw.contains('.') { 1 } else { 1000 };
        while cursor < intervals.len() && intervals[cursor].1 <= at {
            cursor += 1;
        }
        let mut candidates = intervals[cursor..]
            .iter()
            .take_while(|i| i.0 < end)
            .filter(|i| i.1 > at);
        if let Some((left, right, tool)) = candidates.next() {
            if candidates.next().is_none() && *left <= at && *right >= end {
                *result.tools.entry(tool.to_string()).or_default() += 1;
                result.overlap += 1;
            } else {
                result.uncertain += 1;
            }
        }
    }
    Ok(result)
}

pub(crate) fn add(
    out: &mut Document,
    selection: &Selection,
    activity: &Activity,
    en: bool,
) -> Result<()> {
    let included = selection.frames.len();
    let retained = selection.retained.unwrap_or(included);
    ensure!(retained >= included, "保留的画面数量已变化，请重新预览");
    let omitted = retained - included;
    let mut coverage = analyze(&selection.deleted, activity)?;
    // The overlap count remains auditable. Never identify a tool through a
    // deleted frame when any of its foreground intervals was withheld.
    if selection.audit.is_some() {
        let shared: std::collections::HashSet<_> = selection.appendix.iter().copied().collect();
        for v in &activity.visits {
            if !shared.contains(&(v.id, v.note)) {
                coverage.tools.remove(&v.observation.tool);
            }
        }
    }
    let deleted = coverage.count;
    if retained + deleted == 0 {
        return Ok(());
    }
    out.line(
        "meta",
        if en {
            format!("Screenshots    Included {included}    Omitted {omitted}    Deleted {deleted}")
        } else {
            format!("录制截图    已附 {included} 张    未附 {omitted} 张    已删除 {deleted} 张")
        },
    );
    if deleted == 0 {
        return Ok(());
    }
    let first = coverage.first;
    let last = coverage.last;
    let range = if first == last {
        first
    } else {
        format!("{first} – {last}")
    };
    out.line(
        "meta",
        if en {
            format!("Original capture time of deleted images · {range}")
        } else {
            format!("已删除画面的原截图时间范围 · {range}")
        },
    );
    let n = coverage.overlap;
    let ambiguous = coverage.uncertain;
    if n > 0 {
        let tools = coverage
            .tools
            .into_iter()
            .map(|(name, n)| format!("{name} × {n}"))
            .collect::<Vec<_>>()
            .join("   ·   ");
        out.line("highlight", if en {
            format!("Time overlap · {n} of {deleted} deleted screenshots fell within recorded AI tool foreground intervals.  {tools}")
        } else {
            format!("时间重合 · 已删除的 {deleted} 张中，{n} 张的原截图时间落在 AI 工具前台时段内。  {tools}")
        });
    } else if !activity.visits.iter().any(|v| v.status != "mistake") {
        out.line(
            "meta",
            if en {
                "No eligible foreground intervals were available for comparison."
            } else {
                "没有可用于比对的前台时段。"
            },
        );
    } else if ambiguous == 0 {
        out.line(
            "meta",
            if en {
                "No overlap in the available foreground intervals."
            } else {
                "与现有前台记录未发现时间重合。"
            },
        );
    }
    if ambiguous > 0 {
        out.line("meta",if en {format!("{ambiguous} capture times are too imprecise or ambiguous to count as overlaps.")}
            else{format!("另有 {ambiguous} 张位于计时边界或时段不唯一，没有计入重合。")});
    }
    if n + ambiguous > 0 {
        out.line("meta",if en {"Timing alone cannot establish what was on screen, whether AI was used or why an image was deleted."}
            else{"时间关系不能说明被删画面的内容、是否使用了 AI 或删除原因。"});
    }
    Ok(())
}

// Shared by the Mac and Windows timelines, the live status, and both PDFs.
// Event details are local. Only the finite scope vocabulary crosses the
// reporting boundary, plus explicitly selected application display names.
pub fn label(kind: &str, english: bool) -> Option<&'static str> {
    let words = match kind {
        "session.started" => ("开始记录", "Recording started"),
        "session.ended" => ("停止记录", "Recording ended"),
        "session.resumed" => ("继续记录", "Recording resumed"),
        "session.paused" => ("暂停记录", "Recording paused"),
        "session.interrupted" => (
            "发现记录意外中断，实际结束时间未知",
            "Interruption discovered · actual end unknown",
        ),
        "coverage.gap" => ("文件检查中断", "File monitoring gap"),
        "coverage.resumed" => ("文件检查恢复", "File monitoring resumed"),
        "scope.changed" => ("记录范围", "Recording scope"),
        "activity.app" => ("切换前台应用", "Foreground app changed"),
        "activity.unavailable" => ("无法确认前台范围", "Foreground scope unavailable"),
        "activity.excluded" => ("前台不在授权范围内", "Foreground outside allowed scope"),
        "activity.resumed" => ("前台记录恢复", "Foreground coverage resumed"),
        "activity.idle" => ("设备空闲，暂停活动统计", "Idle · activity tracking paused"),
        "activity.returned" => ("结束空闲", "Idle period ended"),
        "activity.delayed" => (
            "活动采样中断，未推算时长",
            "Activity samples missing · duration unknown",
        ),
        "ai.gap" => (
            "前台网页未授权或扩展失联",
            "Website permission or connection unavailable",
        ),
        "ai.permission" => (
            "网站权限不足，当前已知站点未覆盖",
            "Website permission missing · active site unobserved",
        ),
        "ai.unverified" => ("标签页来源未核验", "Active tab source unverified"),
        "ai.unavailable" => ("未能确认前台网页来源", "Website source unavailable"),
        "ai.resumed" => ("网站识别恢复", "Website monitoring resumed"),
        "ai.gapEnded" => (
            "离开未能覆盖的网页时段",
            "Unobserved website interval ended",
        ),
        "ai.excluded" => ("工具已按隐私设置排除", "Tool excluded by privacy settings"),
        "ai.returned" => ("工具排除时段结束", "Tool exclusion ended"),
        "ai.failed" => ("工具记录中断", "Tool observation interrupted"),
        "capture.permission" => (
            "无录屏权限，未采集",
            "Screen permission unavailable · no capture",
        ),
        "capture.failed" => ("截图失败，未保存", "Screenshot unavailable"),
        "capture.dropped" => ("错过计划截图", "Scheduled screenshot missed"),
        "capture.excluded" => ("隐私设置已排除画面", "Screenshot excluded for privacy"),
        "capture.skipped" => ("智能截图跳过相似画面", "Similar screenshot skipped"),
        "capture.protected" => (
            "浏览器或敏感窗口已遮挡或跳过",
            "Browser or sensitive window masked or skipped",
        ),
        "capture.locked" => (
            "锁屏或休眠，记录已暂停",
            "Locked or asleep · recording paused",
        ),
        "capture.hidden" => (
            "录制窗口已隐藏，记录已暂停",
            "Recorder hidden · recording paused",
        ),
        "capture.unavailable" => ("选定目标不可用", "Selected capture target unavailable"),
        _ => return None,
    };
    Some(if english { words.1 } else { words.0 })
}

pub fn is_gap(kind: &str) -> bool {
    matches!(
        kind,
        "session.paused"
            | "session.interrupted"
            | "coverage.gap"
            | "ai.gap"
            | "ai.permission"
            | "ai.unverified"
            | "ai.failed"
            | "ai.unavailable"
            | "ai.excluded"
            | "activity.unavailable"
            | "activity.excluded"
            | "activity.idle"
            | "activity.delayed"
            | "capture.permission"
            | "capture.failed"
            | "capture.dropped"
            | "capture.excluded"
            | "capture.protected"
            | "capture.locked"
            | "capture.hidden"
            | "capture.unavailable"
    )
}

pub fn scope(value: &str, english: bool) -> String {
    value
        .split(',')
        .take(12)
        .filter_map(|key| {
            let words = match key {
                "display" => ("所选屏幕", "Selected display"),
                "all" => ("所有已选屏幕", "Selected displays"),
                "window" => ("指定窗口", "Selected window"),
                "files" => ("仅文件，不截图", "Files only · no screenshots"),
                "filesAI" => ("文件和工具活动，不截图", "Files and tools · no screenshots"),
                "apps" => ("前台应用切换", "Foreground switches"),
                "ai" => ("桌面工具", "Desktop tools"),
                "web" => ("已授权网站", "Permitted websites"),
                "masked" => ("已遮挡区域", "Area masked"),
                "filtered" => ("已排除应用或工具", "App or tool exclusions"),
                "smart" => ("跳过相似画面", "Skip similar frames"),
                _ => return None,
            };
            Some(if english { words.1 } else { words.0 })
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// # Safety
/// Pass NUL-terminated UTF-8. The caller releases the optional result using essay_history_free.
#[no_mangle]
pub unsafe extern "C" fn essay_event_label(
    kind: *const std::ffi::c_char,
    flags: *const std::ffi::c_char,
    english: bool,
) -> *mut std::ffi::c_char {
    let k = std::ffi::CStr::from_ptr(kind).to_str().unwrap_or("");
    let value = if k == "scope.flags" {
        scope(
            std::ffi::CStr::from_ptr(flags).to_str().unwrap_or(""),
            english,
        )
    } else if let Some(s) = label(k, english) {
        s.to_owned()
    } else {
        return std::ptr::null_mut();
    };
    std::ffi::CString::new(value).unwrap().into_raw()
}

/// # Safety
/// Supply a live UTF-8 NUL-terminated event kind.
#[no_mangle]
pub unsafe extern "C" fn essay_event_gap(kind: *const std::ffi::c_char) -> bool {
    is_gap(std::ffi::CStr::from_ptr(kind).to_str().unwrap_or(""))
}

type Stamp = DateTime<chrono::FixedOffset>;

#[derive(Debug, Clone)]
pub struct GapItem {
    pub key: String,
    pub start: Stamp,
    pub end: Option<Stamp>,
    pub kind: String,
    pub lane: &'static str,
    pub point: bool,
}

/// Timings derived only from observed transitions; no duration is assigned to
/// a point notification, an abandoned session, or a gap with no recovery.
#[derive(Debug, Default)]
pub struct TimingSummary {
    pub active: Vec<(Stamp, Stamp)>,
    pub gaps: Vec<(Stamp, Stamp, String)>,
    pub unknown_gap_notices: usize,
    pub unknown_active_intervals: usize,
    pub items: Vec<GapItem>,
}

fn gap_group(kind: &str) -> Option<&'static str> {
    match kind {
        "session.paused" | "session.resumed" => Some("pause"),
        "ai.gap" | "ai.permission" | "ai.unverified" | "ai.gapEnded" | "ai.resumed" => Some("web"),
        "ai.excluded" | "ai.returned" => Some("tool"),
        "coverage.gap" | "coverage.resumed" => Some("files"),
        "activity.idle" | "activity.returned" => Some("idle"),
        "activity.unavailable" | "activity.excluded" | "activity.resumed" => Some("app"),
        "ai.pending" | "ai.pendingEnded" => Some("pending"),
        _ => None,
    }
}

fn lane_for(kind: &str) -> &'static str {
    match kind {
        "session.paused" => "session",
        "ai.gap" | "ai.permission" | "ai.unverified" => "web",
        "coverage.gap" => "files",
        _ if kind.starts_with("capture.") => "capture",
        _ => "other",
    }
}

pub fn cause_undetermined(kind: &str) -> bool {
    matches!(kind, "ai.gap" | "ai.unverified" | "ai.unavailable")
}

pub fn needs_gap_reason(kind: &str) -> bool {
    matches!(
        kind,
        "session.paused" | "activity.excluded" | "capture.excluded" | "ai.excluded"
    ) || cause_undetermined(kind)
}

pub fn timing_summary<'a>(events: impl IntoIterator<Item = (&'a str, &'a str)>) -> TimingSummary {
    struct Open {
        group: &'static str,
        start: Stamp,
        kind: String,
    }
    let mut result = TimingSummary::default();
    let mut seen = HashSet::new();
    let mut edges: Vec<_> = events
        .into_iter()
        .filter_map(|(time, kind)| {
            let at = DateTime::parse_from_rfc3339(time).ok()?;
            seen.insert((at, kind.to_owned()))
                .then(|| (at, kind.to_owned()))
        })
        .collect();
    edges.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut active: Option<Stamp> = None;
    let mut open: Vec<Open> = Vec::new();
    let mut used_keys = HashSet::new();

    fn push_item(
        result: &mut TimingSummary,
        used: &mut HashSet<String>,
        start: Stamp,
        end: Option<Stamp>,
        kind: String,
        point: bool,
    ) {
        let base = format!("{}@{}", kind, start.to_rfc3339());
        let mut key = base.clone();
        let mut suffix = 2;
        while !used.insert(key.clone()) {
            key = format!("{base}#{suffix}");
            suffix += 1;
        }
        if let Some(end) = end {
            result.gaps.push((start, end, kind.clone()));
        }
        let lane = lane_for(&kind);
        result.items.push(GapItem {
            key,
            start,
            end,
            kind,
            lane,
            point,
        });
    }

    fn close_group(
        result: &mut TimingSummary,
        open: &mut Vec<Open>,
        used: &mut HashSet<String>,
        group: &str,
        at: Stamp,
        known_end: bool,
    ) {
        let mut remaining = Vec::new();
        for item in open.drain(..) {
            if item.group == group {
                if known_end && at >= item.start {
                    push_item(result, used, item.start, Some(at), item.kind, false);
                } else {
                    push_item(result, used, item.start, None, item.kind, false);
                }
            } else {
                remaining.push(item);
            }
        }
        *open = remaining;
    }

    for (at, kind) in edges {
        match kind.as_str() {
            "session.started" | "session.interrupted" | "session.ended" => {
                if let Some(start) = active.take() {
                    if kind == "session.ended" && at >= start {
                        result.active.push((start, at));
                    } else {
                        result.unknown_active_intervals += 1;
                    }
                }
                close_group(&mut result, &mut open, &mut used_keys, "pause", at, false);
                let mut keep = Vec::new();
                for item in open.drain(..) {
                    if item.group == "files" {
                        keep.push(item);
                    } else {
                        push_item(&mut result, &mut used_keys, item.start, None, item.kind, false);
                    }
                }
                open = keep;
                if kind == "session.started" {
                    active = Some(at);
                }
                continue;
            }
            "session.paused" => {
                if let Some(start) = active.take() {
                    if at >= start {
                        result.active.push((start, at));
                    } else {
                        result.unknown_active_intervals += 1;
                    }
                }
                open.push(Open { group: "pause", start: at, kind });
                continue;
            }
            "session.resumed" => {
                close_group(&mut result, &mut open, &mut used_keys, "pause", at, true);
                if active.replace(at).is_some() {
                    result.unknown_active_intervals += 1;
                }
                continue;
            }
            _ => {}
        }
        if let Some(group) = gap_group(&kind) {
            if is_gap(&kind) || kind == "ai.pending" {
                open.push(Open { group, start: at, kind });
            } else {
                close_group(&mut result, &mut open, &mut used_keys, group, at, true);
            }
        } else if is_gap(&kind) {
            push_item(&mut result, &mut used_keys, at, None, kind, true);
        }
    }
    for item in open.drain(..) {
        push_item(&mut result, &mut used_keys, item.start, None, item.kind, false);
    }
    result.unknown_gap_notices = result.items.iter().filter(|i| i.end.is_none()).count();
    result.unknown_active_intervals += usize::from(active.is_some());
    result.gaps.sort_by_key(|row| row.0);
    result.items.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.kind.cmp(&b.kind)));
    result
}

pub fn readable_duration(seconds: i64, en: bool) -> String {
    let seconds = seconds.max(0);
    if en {
        format!(
            "{}h {:02}m {:02}s",
            seconds / 3600,
            seconds % 3600 / 60,
            seconds % 60
        )
    } else {
        format!(
            "{}小时 {:02}分 {:02}秒",
            seconds / 3600,
            seconds % 3600 / 60,
            seconds % 60
        )
    }
}

impl TimingSummary {
    pub fn overview(&self, en: bool) -> String {
        let active = self
            .active
            .iter()
            .map(|(a, b)| (*b - *a).num_seconds())
            .sum();
        let paused = self
            .gaps
            .iter()
            .filter(|(_, _, k)| k == "session.paused")
            .map(|(a, b, _)| (*b - *a).num_seconds())
            .sum();
        let web = self
            .gaps
            .iter()
            .filter(|(_, _, k)| lane_for(k) == "web")
            .map(|(a, b, _)| (*b - *a).num_seconds())
            .sum();
        let (a, p, w) = (
            readable_duration(active, en),
            readable_duration(paused, en),
            readable_duration(web, en),
        );
        if en {
            format!("Observed active session time {a} · Known pause {p} · Known website gaps {w} · {} duration-unknown gap notices · {} unfinished active intervals",self.unknown_gap_notices,self.unknown_active_intervals)
        } else {
            format!("已知录制运行 {a} · 已知暂停 {p} · 已知网页缺口 {w} · {} 条缺口时长未知 · {} 段运行时长未知",self.unknown_gap_notices,self.unknown_active_intervals)
        }
    }

    pub fn timeline_spec(&self, en: bool) -> Option<crate::report::TimelineSpec> {
        use crate::report::{TimelineBar, TimelineLane, TimelineSpec};
        // Axis bounds come only from recorded coverage intervals, never from
        // export-time wall clock or later non-coverage entries (e.g. notes added
        // days after recording), which would compress real intervals to slivers.
        let starts = self
            .active
            .iter()
            .map(|(a, _)| a.timestamp_millis())
            .chain(self.items.iter().map(|i| i.start.timestamp_millis()));
        let ends = self
            .active
            .iter()
            .map(|(_, b)| b.timestamp_millis())
            .chain(self.items.iter().map(|i| i.end.unwrap_or(i.start).timestamp_millis()));
        let start_ms = starts.min()?;
        let end_ms = ends.max().unwrap_or(start_ms);
        if end_ms <= start_ms {
            return None;
        }
        let tr = |zh: &str, en_s: &str| if en { en_s.to_owned() } else { zh.to_owned() };
        let bar = |s: Stamp, e: Option<Stamp>, tone: &str| TimelineBar {
            start_ms: s.timestamp_millis(),
            end_ms: e.unwrap_or(s).timestamp_millis(),
            tone: tone.to_owned(),
        };
        let mut lanes = Vec::new();
        let mut session_bars: Vec<_> = self.active.iter().map(|(a, b)| bar(*a, Some(*b), "active")).collect();
        session_bars.extend(self.items.iter().filter(|i| i.lane == "session").map(|i| bar(i.start, i.end, "pause")));
        if !session_bars.is_empty() {
            lanes.push(TimelineLane { label: tr("录制会话", "Session"), bars: session_bars });
        }
        for (lane_id, label) in [
            ("web", tr("网页覆盖", "Web coverage")),
            ("capture", tr("屏幕截图", "Screen capture")),
            ("files", tr("文件检查", "File checks")),
        ] {
            let bars: Vec<_> = self
                .items
                .iter()
                .filter(|i| i.lane == lane_id)
                .map(|i| bar(i.start, i.end, lane_id))
                .collect();
            if !bars.is_empty() {
                lanes.push(TimelineLane { label, bars });
            }
        }
        let other: Vec<_> = self
            .items
            .iter()
            .filter(|i| i.lane == "other")
            .map(|i| bar(i.start, i.end, "other"))
            .collect();
        if !other.is_empty() {
            lanes.push(TimelineLane { label: tr("排除与活动状态", "Exclusions & activity"), bars: other });
        }
        (!lanes.is_empty()).then_some(TimelineSpec { start_ms, end_ms, lanes })
    }
}

/// # Safety
/// `events` is a live NUL-terminated UTF-8 JSON array of timestamp/kind pairs.
/// The returned UTF-8 string is released with essay_history_free.
#[no_mangle]
pub unsafe extern "C" fn essay_coverage_overview(
    events: *const std::ffi::c_char,
    english: bool,
) -> *mut std::ffi::c_char {
    if events.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(events) = serde_json::from_slice::<Vec<(String, String)>>(
        std::ffi::CStr::from_ptr(events).to_bytes(),
    ) else {
        return std::ptr::null_mut();
    };
    let text =
        timing_summary(events.iter().map(|(t, k)| (t.as_str(), k.as_str()))).overview(english);
    std::ffi::CString::new(text).unwrap().into_raw()
}

#[derive(Debug, Clone, Serialize)]
pub struct GapRow {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub needs_reason: bool,
}

pub fn gap_rows<'a>(events: impl IntoIterator<Item = (&'a str, &'a str)>, en: bool) -> Vec<GapRow> {
    let timings = timing_summary(events);
    timings
        .items
        .iter()
        .map(|item| {
            let mut label = label(&item.kind, en).unwrap_or(if en { "Coverage exception" } else { "覆盖异常" }).to_owned();
            if cause_undetermined(&item.kind) {
                label.push_str(if en { " · cause undetermined" } else { " · 原因未确定" });
            }
            let start = item.start.format("%Y-%m-%d %H:%M:%S %:z");
            let when = if let Some(end) = item.end {
                let fmt = if item.start.date_naive() == end.date_naive()
                    && item.start.offset() == end.offset()
                {
                    "%H:%M:%S"
                } else {
                    "%Y-%m-%d %H:%M:%S %:z"
                };
                format!(
                    "{start} – {}  ({})",
                    end.format(fmt),
                    readable_duration((end - item.start).num_seconds(), en)
                )
            } else if item.point {
                format!("{start}  {}", if en { "(one-time notice · duration unknown)" } else { "（单次提示 · 时长未知）" })
            } else {
                format!("{start}  {}", if en { "(duration unknown)" } else { "（时长未知）" })
            };
            GapRow {
                key: item.key.clone(),
                label,
                detail: when,
                needs_reason: needs_gap_reason(&item.kind),
            }
        })
        .collect()
}

pub const GAP_REASON_KEY: &str = "coverage.gapReasons";

pub fn load_gap_reasons(dir: &Path) -> Result<BTreeMap<String, String>> {
    let db = crate::schema::setup(dir)?;
    let raw = crate::schema::get(&db, GAP_REASON_KEY)?;
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

pub fn save_gap_reasons(
    dir: &Path,
    updates: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    ensure!(updates.len() <= 500, "Too many gap reason updates");
    let db = crate::schema::setup(dir)?;
    let mut map = load_gap_reasons(dir)?;
    for (key, value) in updates {
        ensure!(key.contains('@') && key.len() <= 300 && !key.chars().any(char::is_control), "Invalid gap key");
        let value = value.trim();
        if value.is_empty() {
            map.remove(key);
        } else {
            ensure!(crate::disclosure::valid_reason(value), "Invalid gap reason");
            map.insert(key.clone(), value.to_owned());
        }
    }
    ensure!(map.len() <= 5000, "Too many saved gap reasons");
    crate::schema::set(&db, GAP_REASON_KEY, &serde_json::to_string(&map)?)?;
    Ok(map)
}

/// # Safety
/// C strings are live NUL-terminated UTF-8. Released via essay_history_free.
#[no_mangle]
pub unsafe extern "C" fn essay_gap_rows(
    events: *const std::ffi::c_char,
    english: bool,
) -> *mut std::ffi::c_char {
    if events.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(events) = serde_json::from_slice::<Vec<(String, String)>>(
        std::ffi::CStr::from_ptr(events).to_bytes(),
    ) else {
        return std::ptr::null_mut();
    };
    let rows = gap_rows(events.iter().map(|(t, k)| (t.as_str(), k.as_str())), english);
    serde_json::to_string(&rows)
        .ok()
        .and_then(|s| std::ffi::CString::new(s).ok())
        .map_or(std::ptr::null_mut(), std::ffi::CString::into_raw)
}

/// # Safety
/// `dir` is a live project directory path. If `updates` is null or empty JSON
/// string is ignored; pass `"{}"` to merge nothing and read all saved reasons.
#[no_mangle]
pub unsafe extern "C" fn essay_gap_reasons(
    dir: *const std::ffi::c_char,
    updates: *const std::ffi::c_char,
) -> *mut std::ffi::c_char {
    if dir.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(dir) = std::ffi::CStr::from_ptr(dir).to_str() else {
        return std::ptr::null_mut();
    };
    let result = if updates.is_null() {
        load_gap_reasons(Path::new(dir))
    } else {
        serde_json::from_slice::<BTreeMap<String, String>>(
            std::ffi::CStr::from_ptr(updates).to_bytes(),
        )
        .map_err(|e| e.into())
        .and_then(|map| save_gap_reasons(Path::new(dir), &map))
    };
    result
        .ok()
        .and_then(|m| serde_json::to_string(&m).ok())
        .and_then(|s| std::ffi::CString::new(s).ok())
        .map_or(std::ptr::null_mut(), std::ffi::CString::into_raw)
}

#[cfg(test)]
mod timing_tests {
    use super::*;
    #[test]
    fn known_intervals_and_unclosed_gaps_are_distinguished() {
        let events = [
            ("2026-12-22T10:00:00+08:00", "session.started"),
            ("2026-12-22T10:01:00+08:00", "ai.gap"),
            ("2026-12-22T10:02:00+08:00", "capture.dropped"),
            ("2026-12-22T10:03:00+08:00", "ai.resumed"),
            ("2026-12-22T10:05:00+08:00", "session.paused"),
            ("2026-12-22T10:07:00+08:00", "session.resumed"),
            ("2026-12-22T10:08:00+08:00", "ai.gap"),
            ("2026-12-22T10:10:00+08:00", "session.interrupted"),
            ("2026-12-22T11:00:00+08:00", "session.started"),
            ("2026-12-22T11:01:00+08:00", "ai.resumed"),
            ("2026-12-22T11:02:00+08:00", "session.ended"),
        ];
        let timing = timing_summary(events);
        assert_eq!(timing.active.len(), 2);
        assert_eq!(timing.unknown_active_intervals, 1);
        assert_eq!(timing.unknown_gap_notices, 2);
        assert_eq!(timing.gaps.len(), 2);
        assert_eq!(timing.items.len(), 4);
        assert_eq!(
            timing.unknown_gap_notices,
            timing.items.iter().filter(|i| i.end.is_none()).count()
        );
        assert!(timing
            .overview(true)
            .contains("Observed active session time 0h 07m 00s"));
        assert!(timing
            .overview(true)
            .contains("Known website gaps 0h 02m 00s"));
        assert!(timing.overview(false).contains("已知暂停 0小时 02分 00秒"));
    }

    #[test]
    fn overlapping_reasons_dedupe_and_unknown_causes_are_explicit() {
        let events = [
            ("2026-12-23T09:00:00Z", "session.started"),
            ("2026-12-23T09:01:00Z", "ai.gap"),
            ("2026-12-23T09:01:00Z", "ai.gap"), // duplicate source delivery
            ("2026-12-23T09:02:00Z", "ai.permission"),
            ("2026-12-23T09:05:00Z", "ai.resumed"),
            ("2026-12-23T09:06:00Z", "session.ended"),
        ];
        let t = timing_summary(events);
        let web_closed: Vec<_> = t
            .items
            .iter()
            .filter(|i| i.lane == "web" && i.end.is_some())
            .collect();
        assert_eq!(web_closed.len(), 2, "both concurrent reasons close at recovery");
        assert_eq!(t.unknown_gap_notices, 0);
        assert_eq!(t.active.len(), 1);
        let rows = gap_rows(events, false);
        assert!(rows.iter().any(|r| r.label.contains("原因未确定") || r.needs_reason));
        // Pause overlaps website gap without being added together into active time.
        let overlap = timing_summary([
            ("2026-12-23T09:00:00Z", "session.started"),
            ("2026-12-23T09:01:00Z", "session.paused"),
            ("2026-12-23T09:02:00Z", "ai.gap"),
            ("2026-12-23T09:05:00Z", "session.resumed"),
            ("2026-12-23T09:07:00Z", "session.ended"),
        ]);
        assert_eq!(overlap.active.iter().map(|(a, b)| (*b - *a).num_seconds()).sum::<i64>(), 180);
        assert_eq!(overlap.items.len(), 2);
        assert_eq!(overlap.items.iter().filter(|i| i.end.is_none()).count(), 1);
        assert_eq!(overlap.unknown_gap_notices, 1);
    }

    #[test]
    fn gap_reason_store_roundtrip_and_key_prefix() {
        let root = std::env::temp_dir().join(format!(
            "gap-reasons-{}-{}",
            std::process::id(),
            crate::browser::now()
        ));
        std::fs::create_dir_all(&root).unwrap();
        assert!(load_gap_reasons(&root).unwrap().is_empty());
        let mut updates = BTreeMap::new();
        updates.insert("ai.gap@2026-12-23T09:00:00+00:00".into(), "校园网临时中断".into());
        let saved = save_gap_reasons(&root, &updates).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(load_gap_reasons(&root).unwrap(), saved);
        updates.insert("ai.gap@2026-12-23T09:00:00+00:00".into(), "   ".into());
        assert!(save_gap_reasons(&root, &updates).unwrap().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn timeline_axis_uses_recorded_bounds_not_export_clock() {
        let t = timing_summary([
            ("2026-12-20T06:00:00Z", "session.started"),
            ("2026-12-20T06:01:00Z", "session.ended"),
        ]);
        let spec = t.timeline_spec(false).unwrap();
        let start = chrono::DateTime::parse_from_rfc3339("2026-12-20T06:00:00Z").unwrap().timestamp_millis();
        let end = chrono::DateTime::parse_from_rfc3339("2026-12-20T06:01:00Z").unwrap().timestamp_millis();
        assert_eq!(spec.start_ms, start);
        assert_eq!(spec.end_ms, end);
        assert_eq!((spec.end_ms - spec.start_ms) / 1000, 60);
    }
}

