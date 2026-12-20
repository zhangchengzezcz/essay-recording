//! Comparison is a presentation of immutable snapshots. Unchanged text occurs
//! once, even for several separate edits in one paragraph. Both desktop apps
//! and the plain-text report use the same paragraph alignment and context.
use serde::{Deserialize, Serialize};
use similar::{DiffTag, TextDiff};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;

const CONTEXT: usize = 12;
const MAX_RUNS: usize = 8_192;
const MAX_BYTES: usize = 120_000;
const MAX_PARAGRAPHS: usize = 3_000;
const MAX_TOKENS: usize = 32_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EditKind {
    Same,
    Add,
    Remove,
    Replace,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub kind: EditKind,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compact: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Change {
    /// One-based source and destination paragraph numbers. A zero marks a
    /// paragraph absent on that side (or the unpaired side of a first draft).
    pub original: usize,
    pub current: usize,
    pub runs: Vec<Run>,
    pub added: usize,
    pub removed: usize,
    pub replacements: usize,
}

impl Change {
    fn push(&mut self, kind: EditKind, text: &str, before: Option<&str>) {
        match kind {
            EditKind::Add => self.added += text.graphemes(true).count(),
            EditKind::Remove => self.removed += text.graphemes(true).count(),
            EditKind::Replace => self.replacements += 1,
            EditKind::Same => {}
        }
        self.runs.push(Run {
            kind,
            text: text.into(),
            before: before.map(str::to_owned),
            compact: None,
        });
    }

    fn compact_context(&mut self) {
        let count = self.runs.len();
        for (i, run) in self.runs.iter_mut().enumerate() {
            if run.kind != EditKind::Same || count == 1 {
                continue;
            }
            let start = if i == 0 { 0 } else { CONTEXT };
            let end = if i + 1 == count { 0 } else { CONTEXT };
            let mut graphemes = run.text.graphemes(true);
            if graphemes.nth(start + end + 3).is_none() {
                continue;
            }
            let front = run.text.graphemes(true).take(start).collect::<String>();
            let back = run.text.graphemes(true).rev().take(end).collect::<Vec<_>>();
            run.compact = Some(format!(
                "{front}…{}",
                back.into_iter().rev().collect::<String>()
            ));
        }
    }

    // A process report is intentionally concise. In particular, don't print
    // the old paragraph in addition to the new one for a single edit.
    fn write_summary(&self, out: &mut String, plain: bool) {
        if !plain {
            if self.original == 0 {
                out.push_str("+ ");
            } else if self.current == 0 {
                out.push_str("- ");
            } else {
                out.push_str(&format!("第 {} 段 · ", self.current));
            }
        }
        for run in &self.runs {
            let s = run.compact.as_deref().unwrap_or(&run.text);
            if plain || self.current == 0 || self.original == 0 || run.kind == EditKind::Same {
                out.push_str(s)
            } else {
                out.push_str(match run.kind {
                    EditKind::Add => "【+",
                    EditKind::Remove => "【−",
                    EditKind::Replace => "【改为 ",
                    EditKind::Same => unreachable!(),
                });
                out.push_str(s);
                out.push('】');
            }
        }
        out.push('\n');
    }
}

// Pair the best matching paragraphs, not merely the ones with the same
// ordinal. An inserted paragraph at the head of a replacement block must
// not cause everything below it to look like a rewrite.
#[derive(Clone, Copy)]
struct Pair(Option<usize>, Option<usize>);

fn signature(line: &str) -> HashSet<(char, char)> {
    let mut grams = HashSet::new();
    let mut prev = '\0';
    for c in line.chars().take(160).chain(line.chars().rev().take(80)) {
        if !c.is_whitespace() {
            grams.insert((prev, c));
            prev = c;
        }
    }
    grams
}
fn aligned(old: &[&str], new: &[&str], deadline: Instant) -> Vec<Pair> {
    let (m, n) = (old.len(), new.len());
    let positional = || {
        (0..m.max(n).min(MAX_PARAGRAPHS + 1))
            .map(|i| Pair((i < m).then_some(i), (i < n).then_some(i)))
            .collect()
    };
    if m == 0
        || n == 0
        || m == 1 && n == 1
        || m.saturating_mul(n) > 4096
        || Instant::now() >= deadline
    {
        return positional();
    }
    let a: Vec<_> = old.iter().map(|s| signature(s)).collect();
    let b: Vec<_> = new.iter().map(|s| signature(s)).collect();
    let mut scores = vec![vec![0usize; n + 1]; m + 1];
    let mut matched = vec![vec![false; n]; m];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            let common = x.intersection(y).count();
            let weight = if old[i] == new[j] {
                200
            } else {
                1 + 160 * common / (x.len() + y.len()).max(1)
            };
            let take = scores[i][j] + weight;
            let skip = scores[i][j + 1].max(scores[i + 1][j]);
            scores[i + 1][j + 1] = take.max(skip);
            matched[i][j] = take >= skip;
        }
    }
    let (mut i, mut j) = (m, n);
    let mut pairs = Vec::new();
    while i + j > 0 {
        if i > 0 && j > 0 && matched[i - 1][j - 1] {
            i -= 1;
            j -= 1;
            pairs.push(Pair(Some(i), Some(j)));
        } else if j == 0 || i > 0 && scores[i - 1][j] > scores[i][j - 1] {
            i -= 1;
            pairs.push(Pair(Some(i), None));
        } else {
            j -= 1;
            pairs.push(Pair(None, Some(j)));
        }
    }
    pairs.reverse();
    pairs
}

fn common_edges<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str, &'a str, &'a str) {
    let front = a
        .graphemes(true)
        .zip(b.graphemes(true))
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len())
        .sum::<usize>();
    let back = a[front..]
        .graphemes(true)
        .rev()
        .zip(b[front..].graphemes(true).rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len())
        .sum::<usize>();
    (
        &a[..front],
        &a[front..a.len() - back],
        &b[front..b.len() - back],
        &b[b.len() - back..],
    )
}

fn keep_edge(s: &str, tail: bool, truncated: &mut bool) -> String {
    if s.len() <= MAX_BYTES / 4 {
        return s.to_owned();
    }
    *truncated = true;
    let mut result = if tail {
        let end = s.graphemes(true).rev().take(CONTEXT).collect::<Vec<_>>();
        format!("…{}", end.into_iter().rev().collect::<String>())
    } else {
        format!("{}…", s.graphemes(true).take(CONTEXT).collect::<String>())
    };
    if result.len() > MAX_BYTES / 4 {
        result = "…".into();
    }
    result
}

// Match an intact body with edits on both ends even when a very long
// paragraph exceeds the fine diff budget. Never split a grapheme cluster.
fn wrapped<'a>(outer: &'a str, inner: &str) -> Option<(&'a str, &'a str)> {
    if outer.len() <= inner.len() || inner.len() < 4 {
        return None;
    }
    let (head, tail) = outer.split_once(inner)?;
    let mut boundaries = outer.grapheme_indices(true).map(|(at, _)| at);
    if !boundaries.any(|at| at == head.len())
        || !(tail.is_empty() || boundaries.any(|at| at == outer.len() - tail.len()))
    {
        return None;
    }
    Some((head, tail))
}

fn segment(change: &mut Change, a: &str, b: &str, deadline: Instant, truncated: &mut bool) {
    let (front, removed, added, back) = common_edges(a, b);
    if !front.is_empty() {
        change.push(EditKind::Same, &keep_edge(front, true, truncated), None);
    }
    if removed.is_empty() {
        if !added.is_empty() {
            change.push(EditKind::Add, added, None);
        }
    } else if added.is_empty() {
        change.push(EditKind::Remove, removed, None);
    } else if let Some((head, tail)) = wrapped(added, removed) {
        change.push(EditKind::Add, head, None);
        change.push(EditKind::Same, removed, None);
        change.push(EditKind::Add, tail, None);
    } else if let Some((head, tail)) = wrapped(removed, added) {
        change.push(EditKind::Remove, head, None);
        change.push(EditKind::Same, added, None);
        change.push(EditKind::Remove, tail, None);
    } else {
        let old: Vec<_> = removed.graphemes(true).take(MAX_TOKENS + 1).collect();
        let new: Vec<_> = added.graphemes(true).take(MAX_TOKENS + 1).collect();
        if old.len() + new.len() > MAX_TOKENS || Instant::now() >= deadline {
            *truncated = true;
            change.push(EditKind::Replace, added, Some(removed));
        } else {
            let diff = TextDiff::configure()
                .deadline(deadline)
                .diff_slices(&old, &new);
            for op in diff.ops() {
                let before = &old[op.old_range()];
                let after = &new[op.new_range()];
                match op.tag() {
                    DiffTag::Equal => change.push(EditKind::Same, &after.concat(), None),
                    DiffTag::Insert => change.push(EditKind::Add, &after.concat(), None),
                    DiffTag::Delete => change.push(EditKind::Remove, &before.concat(), None),
                    DiffTag::Replace => {
                        change.push(EditKind::Replace, &after.concat(), Some(&before.concat()))
                    }
                }
                if change.runs.len() >= MAX_RUNS {
                    *truncated = true;
                    break;
                }
            }
        }
    }
    if !back.is_empty() {
        change.push(EditKind::Same, &keep_edge(back, false, truncated), None);
    }
    change.compact_context();
}

pub(crate) fn compare(
    before: &str,
    after: &str,
    plain: bool,
    redactions: &str,
) -> (String, Vec<Change>) {
    // Ignore the container's line endings and a final paragraph terminator.
    const MAX_LINES: usize = 100_000;
    let old = before.lines().take(MAX_LINES + 1).collect::<Vec<_>>();
    let new = after.lines().take(MAX_LINES + 1).collect::<Vec<_>>();
    if old.len() > MAX_LINES || new.len() > MAX_LINES {
        return ("段落过多，未生成预览。可恢复完整原件。".into(), Vec::new());
    }
    // Check original paragraphs before inserting markup or shortening context.
    // A private string can otherwise straddle an edit or the edge of a snippet.
    let terms = redactions
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let deadline = Instant::now() + Duration::from_millis(500);
    let diff = TextDiff::configure()
        .deadline(deadline)
        .diff_slices(&old, &new);
    let mut changes = Vec::new();
    let mut result = String::new();
    let mut truncated = false;
    let (mut used, mut runs) = (0, 0);
    'groups: for op in diff.ops() {
        if op.tag() == DiffTag::Equal {
            continue;
        }
        let (a, b) = (op.old_range(), op.new_range());
        let pairs = aligned(&old[a.clone()], &new[b.clone()], deadline);
        for Pair(i, j) in pairs {
            let src = i.map(|k| k + a.start);
            let dst = j.map(|k| k + b.start);
            let left = src.map_or("", |k| old[k]);
            let right = dst.map_or("", |k| new[k]);
            if src.is_some() && dst.is_some() && left == right {
                continue;
            }
            let mut row = Change {
                original: src.map_or(0, |k| k + 1),
                current: dst.map_or(0, |k| k + 1),
                ..Default::default()
            };
            match (src, dst) {
                (Some(_), Some(_)) => segment(&mut row, left, right, deadline, &mut truncated),
                (Some(_), None) => row.push(EditKind::Remove, left, None),
                _ => row.push(
                    if plain { EditKind::Same } else { EditKind::Add },
                    right,
                    None,
                ),
            }
            // Cap the serialized preview, not the version on disk. In particular
            // a late insertion in a very long paragraph is still discoverable.
            runs += row.runs.len();
            if runs > MAX_RUNS || changes.len() >= MAX_PARAGRAPHS {
                truncated = true;
                break 'groups;
            }
            for run in &mut row.runs {
                if run
                    .compact
                    .as_ref()
                    .is_some_and(|text| text.len() > MAX_BYTES / 4)
                {
                    run.compact = Some("…".to_owned());
                    truncated = true;
                }
                for text in std::iter::once(&mut run.text).chain(run.before.iter_mut()) {
                    let budget = MAX_BYTES - used;
                    if text.len() > budget {
                        let n = text
                            .grapheme_indices(true)
                            .take_while(|(p, g)| p + g.len() <= budget)
                            .last()
                            .map_or(0, |(p, g)| p + g.len());
                        text.truncate(n);
                        text.push('…');
                        truncated = true;
                    }
                    used = (used + text.len()).min(MAX_BYTES);
                }
            }
            if !terms.is_empty()
                && [left, right].iter().any(|s| {
                    let lower = s.to_lowercase();
                    terms.iter().any(|term| lower.contains(term))
                })
            {
                // Both textual and rich report consumers see the same masked paragraph.
                result.push_str("••• 已隐藏段落\n");
                row = Change::default();
                row.push(EditKind::Same, "••• 已隐藏段落", None);
            } else {
                row.write_summary(&mut result, plain);
            }
            changes.push(row);
            if used >= MAX_BYTES {
                truncated = true;
                break 'groups;
            }
        }
    }
    if truncated {
        result.push_str("… 预览已截断");
    }
    if result.is_empty() {
        result.push_str(if plain {
            "这份文档没有正文。"
        } else {
            "提取到的正文无差异，格式或其他部分可能改变。"
        });
    }
    (result, changes)
}

#[cfg(test)]
mod tests {
    use super::{compare, Change, EditKind::*};

    fn one(old: &str, new: &str) -> Change {
        let (_, mut rows) = compare(old, new, false, "");
        assert_eq!(rows.len(), 1);
        let row = rows.pop().unwrap();
        let previous: String = row
            .runs
            .iter()
            .filter(|r| r.kind != Add)
            .map(|r| r.before.as_deref().unwrap_or(&r.text))
            .collect();
        let current: String = row
            .runs
            .iter()
            .filter(|r| r.kind != Remove)
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(previous, old);
        assert_eq!(current, new);
        row
    }

    #[test]
    fn unchanged_middle_occurs_once() {
        let body = "请输出这段内容的 prompt";
        let row = one(
            body,
            &format!("起初，{body}。我们使用此 prompt 得到一条答复。"),
        );
        assert_eq!((row.original, row.current), (1, 1));
        assert_eq!((row.removed, row.replacements), (0, 0));
        assert_eq!(
            row.runs.iter().map(|r| r.kind).collect::<Vec<_>>(),
            [Add, Same, Add]
        );
        assert_eq!(row.runs[1].text, body);
        let report = compare(body, &format!("起初，{body}。"), false, "").0;
        assert_eq!(
            report,
            "第 1 段 · 【+起初，】请输出这段内容的 prompt【+。】\n"
        );
    }

    #[test]
    fn several_independent_edits_per_paragraph() {
        let row = one(
            "请输出那段内容的 prompt。",
            "请先输出这段内容的完整 prompt。",
        );
        assert_eq!((row.added, row.removed, row.replacements), (3, 0, 1));
        let replacement = row.runs.iter().find(|r| r.kind == Replace).unwrap();
        assert_eq!(replacement.before.as_deref(), Some("那"));
        assert_eq!(replacement.text, "这");
        assert_eq!(
            row.runs
                .iter()
                .filter(|r| r.kind == Add)
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>(),
            ["先", "完整"]
        );
        let row = one("A useful rough draft", "A useful draft");
        assert_eq!((row.added, row.removed, row.replacements), (0, 6, 0));
        assert_eq!(row.runs[1].text, "rough ");
        assert_eq!(one("修改前", "修改后").replacements, 1);
    }

    #[test]
    fn emoji_flags_and_combining_marks_stay_whole() {
        let row = one("草稿。", "草稿👩🏽‍💻🇨🇳e\u{301}。");
        assert_eq!((row.added, row.removed), (3, 0));
        assert_eq!(row.runs[1].text, "👩🏽‍💻🇨🇳e\u{301}");
        let row = one("草稿👨‍👩‍👧。", "草稿👨‍👩‍👦。");
        assert_eq!(row.runs[1].before.as_deref(), Some("👨‍👩‍👧"));
        assert_eq!(row.runs[1].text, "👨‍👩‍👦");
    }

    #[test]
    fn insertions_do_not_displace_nearby_edits() {
        let (_, rows) = compare(
            "首页\n第一段内容\n第二段内容\n结尾\n",
            "首页\n新增段落\n第一段新内容\n第二段新内容\n结尾",
            false,
            "",
        );
        assert_eq!(
            rows.iter()
                .map(|c| (c.original, c.current))
                .collect::<Vec<_>>(),
            [(0, 2), (2, 3), (3, 4)]
        );
        assert_eq!(rows[1].runs[1].text, "新");
        assert_eq!(rows[2].added, 1);
        let (_, rows) = compare("首\n删掉此段\n末", "首\n末", false, "");
        assert_eq!((rows[0].original, rows[0].current), (2, 0));
        assert_eq!(rows[0].removed, 4);
    }

    #[test]
    fn preview_shows_local_context_even_for_late_edits() {
        let body = "中".repeat(9_000);
        let row = one(&body, &format!("始{body}末"));
        assert_eq!(row.runs[1].compact.as_ref().unwrap().chars().count(), 25);
        let long = "甲".repeat(41_000);
        let (summary, rows) = compare(&long, &format!("{long}乙"), false, "");
        assert!(summary.contains("【+乙】") && summary.contains("预览已截断"));
        assert_eq!(rows[0].added, 1);
        let long = "中".repeat(34_000);
        assert_eq!(one(&long, &format!("始{long}末")).added, 2);
    }

    #[test]
    fn plain_text_and_line_endings_are_not_edits() {
        let (text, rows) = compare("", "正文\n\n结尾", true, "");
        assert_eq!(text, "正文\n\n结尾\n");
        assert!(rows
            .iter()
            .all(|row| row.added == 0 && row.runs[0].kind == Same));
        assert!(compare("甲\r\n乙\r\n", "甲\n乙", false, "").1.is_empty());
        assert_eq!(one("", "正文").added, 2);
        assert_eq!(one("正文", "").removed, 2);
    }
}
