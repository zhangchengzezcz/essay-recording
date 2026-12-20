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
    let coverage = analyze(&selection.deleted, activity)?;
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
