//! Observations and student statements are separate, immutable facts. The
//! activity list and reports always project the same ordered event stream.
use crate::{
    catalog,
    evidence::{self, Picture},
    schema, Entry,
};
use anyhow::{ensure, Context, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub tool: String,
    pub source: String,
    pub started: String,
    pub ended: String,
    pub ms: u64,
    pub rule: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionVisit {
    pub session: String,
    pub observation: Observation,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Visit {
    pub id: i64,
    pub session: String,
    pub observation: Observation,
    pub status: String,
    pub purpose: String,
    pub note: i64,
    #[serde(default)]
    pub explained: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Statement {
    pub visit: i64,
    pub tool: String,
    pub status: String,
    pub purpose: String,
    pub markdown: String,
    pub version: i64,
    pub source: i64,
    pub excerpt: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Draft {
    pub prior: i64,
    pub statement: Statement,
    pub pictures: Vec<Picture>,
    pub include: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachmentList {
    statement: Statement,
    images: Vec<i64>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub time: String,
    pub prior: i64,
    pub revision: usize,
    pub current: bool,
    pub statement: Statement,
    pub images: Vec<i64>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Total {
    pub tool: String,
    pub ms: u64,
    pub desktop: u64,
    pub web: u64,
    pub count: usize,
}

/// A report row identifies either one exact revision or a visit with no
/// statement yet. An observed interval is never itself a student declaration.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ReviewRow {
    pub id: i64,
    pub visit: i64,
    pub note: i64,
    pub tool: String,
    pub current: bool,
    pub total_ms: u64,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Activity {
    #[serde(default)]
    pub review: Vec<ReviewRow>,
    pub visits: Vec<Visit>,
    pub notes: Vec<Note>,
    pub totals: Vec<Total>,
    /// Derived from all historical attachments, even if a note is not shared.
    #[serde(default)]
    pub protected: BTreeSet<String>,
    #[serde(default)]
    pub legacy_pictures: bool,
}
pub fn label(status: &str) -> &'static str {
    match status {
        "used" => "使用了 AI",
        "browsed" => "只是浏览",
        "mistake" => "识别有误",
        "none" => "学生声明未使用 AI",
        "manual" => "手动说明",
        _ => "未确认",
    }
}
impl Observation {
    fn validate(&self) -> Result<()> {
        let start = chrono::DateTime::parse_from_rfc3339(&self.started)?;
        let end = chrono::DateTime::parse_from_rfc3339(&self.ended)?;
        ensure!(
            matches!(self.source.as_str(), "desktop" | "web")
                && !self.tool.is_empty()
                && self.tool.len() <= 128
                && !self.tool.contains(char::is_control)
                && !self.rule.is_empty()
                && self.rule.len() <= 64
                && (1..=604800000).contains(&self.ms)
                && ((end - start).num_milliseconds() - self.ms as i64).abs() <= 2000,
            "前台时段无效"
        );
        Ok(())
    }
}

impl Statement {
    pub fn markdown_document(&self) -> String {
        let mut result = String::new();
        if !self.tool.trim().is_empty() {
            result.push_str(&format!("# {}\n\n", self.tool.trim()));
        }
        if self.status != "manual" {
            result.push_str(label(&self.status));
            result.push_str("\n\n");
        }
        if !self.purpose.is_empty() {
            result.push_str(&format!("用途 · {}\n\n", self.purpose));
        }
        result.push_str(&self.markdown);
        if !self.excerpt.is_empty() {
            result.push_str("\n\n## 作品节选\n\n");
            result.push_str(&self.excerpt);
        }
        result
    }
    fn validate(&self, pictures: usize) -> Result<()> {
        ensure!(
            matches!(
                self.status.as_str(),
                "pending" | "used" | "browsed" | "mistake" | "manual" | "none"
            ),
            "请选择说明状态"
        );
        ensure!(
            self.tool.len() <= 160
                && self.purpose.len() <= 150
                && !self.tool.contains(char::is_control)
                && !self.purpose.contains(char::is_control)
                && self.markdown.len() <= 100_000
                && self.excerpt.len() <= 40_000
                && !self.excerpt.contains('\0')
                && !self.markdown.contains('\0'),
            "说明过长或含有无效字符"
        );
        ensure!(
            self.visit >= 0 && self.source >= 0 && self.version >= 0 && pictures <= 20,
            "无效资料引用"
        );
        ensure!(
            self.visit != 0 || !matches!(self.status.as_str(), "pending" | "mistake" | "browsed"),
            "请关联实际记录的时段"
        );
        ensure!(
            self.visit == 0 || !matches!(self.status.as_str(), "manual" | "none"),
            "该声明不能用来覆盖前台记录"
        );
        ensure!(
            self.status != "none"
                || (pictures == 0 && self.tool.is_empty() && self.purpose.is_empty()),
            "未使用 AI 声明不应附带工具或聊天截图"
        );
        ensure!(
            pictures > 0
                || !self.markdown.trim().is_empty()
                || self.visit > 0
                || self.status == "none",
            "请写下说明或添加聊天截图"
        );
        Ok(())
    }
}

pub(crate) fn record(db: &Connection, input: SessionVisit) -> Result<()> {
    let SessionVisit {
        session,
        observation: v,
    } = input;
    v.validate()?;
    ensure!(
        !session.is_empty()
            && session.len() <= 80
            && session
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-'),
        "无效的记录会话"
    );
    ensure!(
        catalog::known(&v.tool, &v.source) && v.rule == catalog::CATALOG.revision,
        "工具身份或规则已变更"
    );
    schema::append(
        db,
        Entry {
            kind: "ai.visit".into(),
            name: v.tool.clone(),
            session,
            resource: schema::uid(db)?,
            detail: serde_json::to_string(&v)?,
            ..Default::default()
        },
    )?;
    Ok(())
}

pub(crate) fn save(db: &Connection, draft: Draft) -> Result<i64> {
    let Draft {
        prior,
        mut statement,
        pictures,
        include,
    } = draft;
    statement.tool = statement.tool.trim().to_string();
    statement.purpose = statement.purpose.trim().to_string();
    let mut session = String::new();
    if statement.visit > 0 {
        let parent = schema::entry(db, statement.visit)?;
        ensure!(parent.kind == "ai.visit", "该时段已不可用");
        statement.tool = parent.name;
        session = parent.session;
    }
    statement.validate(pictures.len())?;
    ensure!(prior >= 0, "无效的修订来源");
    let resource = if prior > 0 {
        let old = schema::entry(db, prior)?;
        ensure!(
            matches!(old.kind.as_str(), "ai.note" | "ai.declared"),
            "找不到要修订的说明"
        );
        let earlier = if old.kind == "ai.note" {
            serde_json::from_str::<AttachmentList>(&old.detail)?
                .statement
                .visit
        } else {
            0
        };
        ensure!(earlier == statement.visit, "修订不能移动到另一次活动");
        if old.resource.is_empty() {
            format!("ai:{}", old.id)
        } else {
            old.resource
        }
    } else {
        schema::uid(db)?
    };
    if statement.version > 0 {
        let e = schema::entry(db, statement.version)?;
        ensure!(is_version(&e), "文件版本不可用，请重新选择");
    }
    if statement.source > 0 {
        let e = schema::entry(db, statement.source)?;
        ensure!(is_source(&e), "资料不可用，请重新选择");
    }
    let images = evidence::store(db, pictures)?;
    let name = statement.tool.clone();
    let detail = serde_json::to_string(&AttachmentList { statement, images })?;
    ensure!(detail.len() <= 512000, "说明过长，无法归档");
    let id = schema::append(
        db,
        Entry {
            kind: "ai.note".into(),
            name,
            resource,
            session,
            detail,
            related: prior,
            ..Default::default()
        },
    )?;
    if include {
        select_note(db, id, prior, true)?;
    }
    Ok(id)
}

pub(crate) fn prepared(db: &Connection) -> Result<Vec<i64>> {
    let data = schema::get(db, "teacher.notes")?;
    Ok(if data.is_empty() {
        vec![]
    } else {
        serde_json::from_str(&data)?
    })
}
pub(crate) fn select_note(db: &Connection, id: i64, prior: i64, include: bool) -> Result<()> {
    let mut list = prepared(db)?;
    list.retain(|n| *n != id && *n != prior);
    if include {
        let a = Activity::project(&schema::list(db, "")?)?;
        let n = a
            .note(id)
            .filter(|n| a.eligible(n))
            .context("此记录不适合加入报告")?;
        ensure!(
            n.statement.status != "pending"
                || !n.statement.markdown.trim().is_empty()
                || !n.images.is_empty()
                || !n.statement.purpose.is_empty(),
            "请先添加说明或截图"
        );
        list.push(id);
    }
    schema::set(db, "teacher.notes", &serde_json::to_string(&list)?)
}

pub fn is_version(e: &Entry) -> bool {
    !e.hash.is_empty() && matches!(e.kind.as_str(), "file.added" | "version.saved")
}
pub fn is_source(e: &Entry) -> bool {
    matches!(e.kind.as_str(), "reference.added" | "reference.link")
}
pub fn number_versions(entries: &mut [Entry]) {
    let mut counts = HashMap::new();
    for event in entries.iter_mut().rev() {
        if event.kind == "version.expired" || is_version(event) {
            let number = counts.entry(event.resource.as_str()).or_insert(0usize);
            *number += 1;
            event.ordinal = Some(*number);
        }
    }
}

impl Activity {
    /// Entries are newest first, including legacy declarations and all forks.
    pub fn project(entries: &[Entry]) -> Result<Self> {
        let mut a = Self::default();
        let mut visits = HashMap::<i64, usize>::new();
        let mut notes = HashMap::<i64, usize>::new();
        let mut versions = HashSet::new();
        let mut sources = HashSet::new();
        let mut images = HashSet::new();
        for e in entries.iter().rev() {
            if is_version(e) {
                versions.insert(e.id);
            }
            if is_source(e) || e.kind == "reference.removed" {
                sources.insert(e.id);
            }
            match e.kind.as_str() {
                "ai.visit" => {
                    let v: Observation = serde_json::from_str(&e.detail)?;
                    v.validate()?;
                    ensure!(
                        e.name == v.tool && !e.session.is_empty(),
                        "AI 活动来源不完整"
                    );
                    visits.insert(e.id, a.visits.len());
                    a.visits.push(Visit {
                        id: e.id,
                        session: e.session.clone(),
                        observation: v,
                        status: "pending".into(),
                        ..Default::default()
                    });
                }
                "ai.image" => {
                    ensure!(!e.hash.is_empty(), "说明截图缺失");
                    if let Some(origin) = e.detail.strip_prefix("capture:") {
                        ensure!(
                            origin.len() == 64 && origin.bytes().all(|b| b.is_ascii_hexdigit()),
                            "无法确认这张录制截图的来源，请重新选择"
                        );
                        a.protected.insert(origin.to_ascii_lowercase());
                    } else if e.detail.is_empty() {
                        a.legacy_pictures = true;
                    }
                    images.insert(e.id);
                }
                "ai.note" | "ai.declared" => {
                    let data: AttachmentList = if e.kind == "ai.declared" {
                        AttachmentList {
                            statement: Statement {
                                markdown: e.detail.clone(),
                                status: "manual".into(),
                                ..Default::default()
                            },
                            images: vec![],
                        }
                    } else {
                        let data: AttachmentList = serde_json::from_str(&e.detail)?;
                        data.statement.validate(data.images.len())?;
                        ensure!(
                            data.images.iter().all(|i| images.contains(i))
                                && data.images.iter().collect::<HashSet<_>>().len()
                                    == data.images.len(),
                            "部分聊天截图缺失或重复"
                        );
                        ensure!(
                            data.statement.version == 0
                                || versions.contains(&data.statement.version),
                            "说明关联的版本缺失"
                        );
                        ensure!(
                            data.statement.source == 0 || sources.contains(&data.statement.source),
                            "说明关联的资料缺失"
                        );
                        data
                    };
                    let s = data.statement;
                    let mut revision = 1;
                    if e.related > 0 {
                        let old =
                            &mut a.notes[*notes.get(&e.related).context("说明修订来源缺失")?];
                        ensure!(old.statement.visit == s.visit, "说明关联的时段发生变化");
                        old.current = false;
                        revision = old.revision + 1;
                    }
                    if s.visit > 0 {
                        let visit =
                            &mut a.visits[*visits.get(&s.visit).context("说明关联的时段缺失")?];
                        ensure!(s.tool == visit.observation.tool, "该说明的工具与记录不一致");
                        visit.status = s.status.clone();
                        visit.note = e.id;
                        visit.purpose = s.purpose.clone();
                        visit.explained = crate::disclosure::explanation(&s);
                    }
                    notes.insert(e.id, a.notes.len());
                    a.notes.push(Note {
                        id: e.id,
                        time: e.time.clone(),
                        prior: e.related,
                        revision,
                        current: true,
                        statement: s,
                        images: data.images,
                    });
                }
                _ => {}
            }
        }
        let mut totals = HashMap::<String, Total>::new();
        for v in a.visits.iter().filter(|v| v.status != "mistake") {
            let o = &v.observation;
            let t = totals.entry(o.tool.clone()).or_insert_with(|| Total {
                tool: o.tool.clone(),
                ..Default::default()
            });
            t.ms += o.ms;
            t.count += 1;
            if o.source == "web" {
                t.web += o.ms;
            } else {
                t.desktop += o.ms;
            }
        }
        a.totals = totals.into_values().collect();
        a.totals
            .sort_by(|a, b| b.ms.cmp(&a.ms).then_with(|| a.tool.cmp(&b.tool)));
        a.visits.reverse();
        a.notes.reverse();
        a.review = a.review_rows();
        Ok(a)
    }
    fn review_rows(&self) -> Vec<ReviewRow> {
        let mut by_visit: HashMap<i64, Vec<&Note>> = HashMap::new();
        for n in &self.notes {
            if n.statement.status != "mistake" {
                by_visit.entry(n.statement.visit).or_default().push(n);
            }
        }
        let mut by_tool: HashMap<&str, Vec<&Visit>> = HashMap::new();
        for v in self.visits.iter().filter(|v| v.status != "mistake") {
            by_tool.entry(&v.observation.tool).or_default().push(v);
        }
        let mut rows = Vec::new();
        for group in &self.totals {
            for visit in by_tool.remove(group.tool.as_str()).unwrap_or_default() {
                if let Some(revisions) = by_visit.remove(&visit.id) {
                    for n in revisions {
                        rows.push(ReviewRow {
                            id: n.id,
                            note: n.id,
                            visit: visit.id,
                            current: n.current,
                            tool: group.tool.clone(),
                            total_ms: group.ms,
                        });
                    }
                } else {
                    rows.push(ReviewRow {
                        id: visit.id,
                        visit: visit.id,
                        current: true,
                        tool: group.tool.clone(),
                        total_ms: group.ms,
                        ..Default::default()
                    });
                }
            }
        }
        for n in by_visit.remove(&0).unwrap_or_default() {
            rows.push(ReviewRow {
                id: n.id,
                note: n.id,
                current: n.current,
                tool: n.statement.tool.clone(),
                ..Default::default()
            });
        }
        rows
    }

    pub fn eligible(&self, n: &Note) -> bool {
        n.statement.status != "mistake"
            && (n.statement.visit == 0
                || self
                    .visits
                    .iter()
                    .any(|v| v.id == n.statement.visit && v.status != "mistake"))
    }
    pub fn note(&self, id: i64) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }
    pub fn visit(&self, id: i64) -> Option<&Visit> {
        self.visits.iter().find(|v| v.id == id)
    }
}
