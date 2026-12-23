use super::*;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Key {
    Frame(usize),
    Removed(usize),
    Event(usize),
    Entry(i64),
}
pub struct Row {
    pub key: Key,
    pub time: String,
    pub millis: i64,
    pub title: String,
    pub detail: String,
    pub session: String,
    pub kind: String,
    pub resource: String,
    pub grouped: Vec<i64>,
}
#[derive(Default)]
pub struct Timeline {
    pub filter: usize,
    pub session: String,
    pub index: bool,
    pub expanded: Option<Key>,
    pub limit: usize,
    pub rows: Vec<Row>,
    pub focus: Option<Key>,
}
impl Timeline {
    pub fn rebuild(&mut self, p: &Project, state: &essay_history::State, query: &str) {
        let query = query.to_lowercase();
        let mut rows = vec![];
        let mut add =
            |key: Key, time: &str, kind: &str, detail: String, session: &str, resource: &str| {
                if !self.session.is_empty() && !session.eq_ignore_ascii_case(&self.session) {
                    return;
                }
                let visible = match self.filter {
                    1 => kind.starts_with("file.") || kind.starts_with("version."),
                    2 => kind.starts_with("capture."),
                    3 => kind.starts_with("reference."),
                    4 => kind.starts_with("ai."),
                    5 => kind.starts_with("coverage.") || essay_history::coverage::is_gap(kind),
                    6 => kind.starts_with("session."),
                    _ => self.index || kind != "file.modified",
                };
                if !visible {
                    return;
                }
                let title = match kind {
                    "capture.saved" => crate::lang::t("已保存截图", "Screenshot"),
                    "capture.unselected" => crate::lang::t("截图 · 已排除", "Excluded screenshot"),
                    "capture.removed" => crate::lang::t(
                        "已删除截图 · 原截图时间",
                        "Deleted screenshot · original capture time",
                    ),
                    _ => history::label(kind),
                };
                let clock = display_time(time);
                if !query.is_empty()
                    && !format!("{title} {detail} {clock}")
                        .to_lowercase()
                        .contains(&query)
                {
                    return;
                }
                let millis = chrono::DateTime::parse_from_rfc3339(time)
                    .map(|t| t.timestamp_millis())
                    .or_else(|_| {
                        chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%d %H:%M:%S")
                            .map(|t| t.and_utc().timestamp_millis())
                    })
                    .unwrap_or(0);
                rows.push(Row {
                    key,
                    time: clock,
                    millis,
                    title: title.into(),
                    detail,
                    session: session.into(),
                    kind: kind.into(),
                    resource: resource.into(),
                    grouped: vec![],
                });
            };
        for (i, f) in p.frames.iter().enumerate().rev() {
            add(
                Key::Frame(i),
                &f.time,
                if f.included {
                    "capture.saved"
                } else {
                    "capture.unselected"
                },
                f.note.clone(),
                f.session.as_deref().unwrap_or(""),
                "",
            )
        }
        for (i, time) in p.deleted.iter().enumerate() {
            add(
                Key::Removed(i),
                time,
                "capture.removed",
                String::new(),
                "",
                "",
            )
        }
        for (i, e) in p.events.iter().enumerate().rev() {
            add(
                Key::Event(i),
                &e.time,
                &e.kind,
                if e.kind == "scope.changed" {
                    essay_history::coverage::scope(&e.detail, crate::lang::english())
                } else {
                    e.detail.clone()
                },
                e.session.as_deref().unwrap_or(""),
                "",
            )
        }
        for e in &state.entries {
            if e.kind == "ai.image" {
                continue;
            }
            let detail = if e.kind == "ai.visit" {
                state
                    .activity
                    .visit(e.id)
                    .map(|v| {
                        format!(
                            "{} · {} · {}",
                            v.observation.tool,
                            crate::lang::interval(v),
                            crate::lang::status(&v.status)
                        )
                    })
                    .unwrap_or_default()
            } else if e.kind == "ai.note" {
                state
                    .activity
                    .note(e.id)
                    .map(|n| {
                        [
                            n.statement.tool.as_str(),
                            crate::lang::status(&n.statement.status),
                            n.statement.purpose.as_str(),
                            n.statement.markdown.as_str(),
                        ]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ")
                    })
                    .unwrap_or_default()
            } else if library::is_version(e) {
                [file_title(&e.name), &e.detail]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ")
            } else {
                [e.name.clone(), library::detail(e)]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            add(
                Key::Entry(e.id),
                &e.time,
                &e.kind,
                detail,
                &e.session,
                &e.resource,
            )
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row.millis));
        let eligible = state
            .entries
            .iter()
            .filter(|e| match e.kind.as_str() {
                "file.added" => e.hash.is_empty(),
                "version.saved" => e.parent.is_empty(),
                _ => false,
            })
            .map(|e| Key::Entry(e.id))
            .collect();
        self.rows = coalesce(rows, query.is_empty(), &eligible);
        self.limit = self.limit.max(250);
    }
}
// A resource can produce both an index event and its first saved snapshot.
// Match within a session only. Collapsing is for presentation, never persistence.
fn coalesce(mut rows: Vec<Row>, group: bool, eligible: &HashSet<Key>) -> Vec<Row> {
    let mut consumed = HashSet::new();
    let mut added: HashMap<(String, String), usize> = HashMap::new();
    for i in (0..rows.len()).rev() {
        let row = &rows[i];
        if !eligible.contains(&row.key) {
            continue;
        }
        let id = (row.resource.clone(), row.session.clone());
        if row.kind == "file.added" {
            added.insert(id, i);
        } else if row.kind == "version.saved" && !row.resource.is_empty() {
            if let Some(idx) = added.remove(&id) {
                if row.millis - rows[idx].millis <= 3000
                    && row.time.get(..10) == rows[idx].time.get(..10)
                {
                    consumed.insert(idx);
                    let Key::Entry(key) = rows[idx].key else {
                        continue;
                    };
                    rows[i].title = crate::lang::t("新增并保存", "Added & saved").into();
                    rows[i].grouped.push(key);
                }
            }
        }
    }
    if group {
        let mut batches: HashMap<String, usize> = HashMap::new();
        let mut members = HashMap::<usize, Vec<usize>>::new();
        for (i, row) in rows.iter().enumerate() {
            if consumed.contains(&i) || row.kind != "file.added" {
                continue;
            }
            let first = batches.entry(row.session.clone()).or_insert(i);
            if rows[*first].millis - row.millis > 2000
                || rows[*first].time.get(..10) != row.time.get(..10)
            {
                *first = i
            }
            members.entry(*first).or_default().push(i);
        }
        for (first, indices) in members.into_iter().filter(|(_, v)| v.len() >= 3) {
            let detail = indices
                .iter()
                .take(3)
                .map(|i| file_title(&rows[*i].detail))
                .collect::<Vec<_>>()
                .join("、");
            rows[first].title =
                translated_format!("新增 {} 个文件", "Added {} files", indices.len());
            rows[first].detail = detail
                + if indices.len() > 3 {
                    crate::lang::t(" 等", " and others")
                } else {
                    ""
                };
            rows[first].grouped = indices
                .iter()
                .filter_map(|i| match rows[*i].key {
                    Key::Entry(id) => Some(id),
                    _ => None,
                })
                .collect();
            consumed.extend(indices.into_iter().skip(1));
        }
    }
    rows.into_iter()
        .enumerate()
        .filter_map(|(i, r)| (!consumed.contains(&i)).then_some(r))
        .collect()
}
impl App {
    pub fn timeline_rows(&mut self) {
        if self.page == Page::Timeline {
            let query = self.field(Field::Find).to_owned();
            if let Some(p) = self.projects.get(self.selected) {
                self.timeline.rebuild(p, &self.history.state, &query)
            }
        }
    }
    pub fn expand_row(&mut self, key: Key) {
        if let Key::Frame(i) = key {
            self.open_panel(Panel::Frame(i));
            return;
        }
        self.timeline.expanded = (self.timeline.expanded != Some(key)).then_some(key);
        if let Some(Key::Entry(id)) = self.timeline.expanded {
            if self.history.entry(id).is_some_and(library::is_version) {
                self.request_diff(id, -1);
            }
        }
        self.changed()
    }
    pub fn jump(&mut self, id: i64) {
        self.navigate(Page::Timeline);
        self.timeline.index = true;
        self.set(Field::Find, "");
        self.timeline.filter = if self
            .history
            .entry(id)
            .is_some_and(|e| e.kind.starts_with("ai."))
        {
            4
        } else {
            0
        };
        self.timeline.session.clear();
        self.timeline.expanded = None;
        self.timeline_rows();
        if let Some((index, row)) = self
            .timeline
            .rows
            .iter()
            .enumerate()
            .find(|(_, r)| r.key == Key::Entry(id) || r.grouped.contains(&id))
        {
            let key = row.key;
            self.timeline.limit = self.timeline.limit.max(index + 1);
            self.expand_row(key);
            self.timeline.focus = Some(key);
        }
    }
}
