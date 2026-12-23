//! A deleted capture and a screenshot omitted from a report are different.
//! Compare original capture instants, never the later deletion action. Past
//! captures have second resolution, so mark ambiguous boundaries separately.
use crate::{
    ai::Activity,
    report::{Document, Selection},
};
use anyhow::{ensure, Result};
use chrono::DateTime;
use std::collections::BTreeMap;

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

/// Timings derived only from observed transitions; no duration is assigned to
/// a point notification, an abandoned session, or a gap with no recovery.
#[derive(Debug, Default)]
pub struct TimingSummary {
    pub active: Vec<(DateTime<chrono::FixedOffset>, DateTime<chrono::FixedOffset>)>,
    pub gaps: Vec<(
        DateTime<chrono::FixedOffset>,
        DateTime<chrono::FixedOffset>,
        String,
    )>,
    pub unknown_gap_notices: usize,
    pub unknown_active_intervals: usize,
}

pub fn timing_summary<'a>(events: impl IntoIterator<Item = (&'a str, &'a str)>) -> TimingSummary {
    let mut result = TimingSummary::default();
    let mut edges = events
        .into_iter()
        .filter_map(|(time, kind)| DateTime::parse_from_rfc3339(time).ok().map(|at| (at, kind)))
        .collect::<Vec<_>>();
    edges.sort_by_key(|(at, _)| *at);
    let mut active = None;
    let mut open = BTreeMap::<&str, (DateTime<chrono::FixedOffset>, &str)>::new();
    for (at, kind) in edges {
        match kind {
            "session.started" | "session.interrupted" | "session.ended" => {
                if let Some(start) = active.take() {
                    if kind == "session.ended" && at >= start {
                        result.active.push((start, at));
                    } else {
                        result.unknown_active_intervals += 1;
                    }
                }
                result.unknown_gap_notices += open.keys().filter(|&&k| k != "files").count();
                open.retain(|k, _| *k == "files");
                if kind == "session.started" {
                    active = Some(at);
                }
            }
            "session.paused" => {
                if let Some(start) = active.take() {
                    if at >= start {
                        result.active.push((start, at));
                    }
                }
            }
            "session.resumed" => {
                if active.replace(at).is_some() {
                    result.unknown_active_intervals += 1;
                }
            }
            _ => {}
        }
        let group = match kind {
            "session.paused" | "session.resumed" => "pause",
            "ai.gap" | "ai.gapEnded" | "ai.resumed" => "web",
            "ai.excluded" | "ai.returned" => "tool",
            "coverage.gap" | "coverage.resumed" => "files",
            "activity.idle" | "activity.returned" => "idle",
            "activity.unavailable" | "activity.excluded" | "activity.resumed" => "app",
            _ => {
                if is_gap(kind) {
                    result.unknown_gap_notices += 1;
                }
                continue;
            }
        };
        if is_gap(kind) {
            if open.insert(group, (at, kind)).is_some() {
                result.unknown_gap_notices += 1;
            }
        } else if let Some((start, reason)) = open.remove(group) {
            if at >= start {
                result.gaps.push((start, at, reason.to_owned()));
            } else {
                result.unknown_gap_notices += 1;
            }
        }
    }
    result.unknown_gap_notices += open.len();
    result.unknown_active_intervals += usize::from(active.is_some());
    result.gaps.sort_by_key(|row| row.0);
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
            .filter(|(_, _, k)| k == "ai.gap")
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
        assert_eq!(timing.unknown_gap_notices, 3);
        assert_eq!(timing.gaps.len(), 2);
        assert!(timing
            .overview(true)
            .contains("Observed active session time 0h 07m 00s"));
        assert!(timing
            .overview(true)
            .contains("Known website gaps 0h 02m 00s"));
        assert!(timing.overview(false).contains("已知暂停 0小时 02分 00秒"));
    }
}
