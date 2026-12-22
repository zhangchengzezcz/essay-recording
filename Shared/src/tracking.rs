//! Foreground accounting. The OS adapters provide identities only. Wall time
//! labels a visit; monotonic samples determine duration and bound data gaps.
use crate::{
    ai::{self, Observation, SessionVisit},
    browser::{self, Link},
    catalog::{self, CATALOG},
    schema, Entry,
};
use anyhow::Result;
use chrono::{DateTime, FixedOffset, Local, SecondsFormat};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{c_char, CStr, CString},
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver, Sender},
    thread::{self, JoinHandle},
    time::Instant,
};

pub const IDLE: u64 = 300_000;
const SAMPLE_LIMIT: u64 = 3500;
const CHECKPOINT: u64 = 15_000;
const KEY: &str = "activity.checkpoint";

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sample {
    pub apps: bool,
    pub web: bool,
    pub blocked: bool,
    pub idle: u64,
    pub bundle: String,
    pub executable: String,
    pub team: String,
    pub product: String,
    pub excluded: Vec<String>,
}
impl Sample {
    fn browser(&self) -> &str {
        if !self.web || self.blocked || self.idle >= IDLE {
            return "";
        }
        match self.bundle.to_ascii_lowercase().as_str() {
            "com.google.chrome" => "chrome",
            "com.microsoft.edgemac" => "edge",
            "org.mozilla.firefox" => "firefox",
            "com.apple.safari" => "safari",
            "" => match self.executable.to_ascii_lowercase().as_str() {
                "chrome.exe" => "chrome",
                "msedge.exe" => "edge",
                "firefox.exe" => "firefox",
                _ => "",
            },
            _ => "",
        }
    }
    fn desktop(&self) -> Option<&'static str> {
        if !self.apps || self.blocked || self.idle >= IDLE {
            return None;
        }
        if self.bundle.is_empty() {
            catalog::windows(&self.executable, &self.product)
        } else {
            catalog::mac(&self.bundle, &self.executable, &self.team)
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Identity {
    name: String,
    source: &'static str,
    epoch: u64,
}
struct OpenVisit {
    identity: Identity,
    wall: DateTime<FixedOffset>,
    start: u64,
    trusted: u64,
    checkpoint: u64,
}
impl OpenVisit {
    fn to(&self, t: u64) -> Option<Observation> {
        let ms = t.checked_sub(self.start).filter(|n| *n > 0)?;
        let fmt = |d: DateTime<FixedOffset>| d.to_rfc3339_opts(SecondsFormat::Millis, false);
        Some(Observation {
            tool: self.identity.name.clone(),
            source: self.identity.source.into(),
            started: fmt(self.wall),
            ended: fmt(self.wall + chrono::Duration::milliseconds(ms as i64)),
            ms,
            rule: CATALOG.revision.clone(),
        })
    }
}

#[derive(Debug)]
enum Update {
    Closed(Observation),
    Pending(Observation),
    Coverage(&'static str),
    Recover,
}
#[derive(Default)]
struct Clock {
    active: Option<OpenVisit>,
    last: Option<u64>,
}
impl Clock {
    fn advance(
        &mut self,
        now: u64,
        wall: DateTime<FixedOffset>,
        target: Option<Identity>,
        trusted: u64,
        idle: u64,
    ) -> Option<Update> {
        let gap = self
            .last
            .is_some_and(|prev| now < prev || now - prev > SAMPLE_LIMIT);
        self.last = Some(now);
        let mut result = None;
        let mut start = now;
        if let Some(mut v) = self.active.take() {
            let switched = target.as_ref() != Some(&v.identity);
            let zoned = wall.offset() != v.wall.offset();
            let elapsed = now.saturating_sub(v.start);
            let jumped = ((wall - v.wall).num_milliseconds() - elapsed as i64).abs() > 2500;
            if gap || switched || zoned || jumped || elapsed > 86_400_000 {
                let mut end = if gap || jumped || v.identity.source == "web" {
                    v.trusted
                } else {
                    now
                };
                if idle >= IDLE {
                    end = end.min(now.saturating_sub(idle - IDLE));
                }
                result = v.to(end).map(Update::Closed);
            } else {
                v.trusted = v.trusted.max(trusted.min(now));
                if v.trusted.saturating_sub(v.checkpoint) >= CHECKPOINT {
                    v.checkpoint = v.trusted;
                    result = v.to(v.trusted).map(Update::Pending);
                }
                self.active = Some(v);
                return result;
            }
        }
        if let Some(identity) = target {
            if identity.source == "web" {
                start = trusted.min(now);
            }
            let wall = wall - chrono::Duration::milliseconds(now.saturating_sub(start) as i64);
            self.active = Some(OpenVisit {
                identity,
                wall,
                start,
                trusted: start,
                checkpoint: start,
            });
        }
        result
    }
}

fn commit(dir: &Path, session: &str, change: Update) -> Result<bool> {
    let mut db = schema::setup(dir)?;
    if matches!(change, Update::Recover) && schema::get(&db, KEY)?.is_empty() {
        return Ok(false);
    }
    schema::backup_before_activity(&db, dir)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute_batch("PRAGMA user_version=3;")?;
    let mut dirty = true;
    let visit = |observation| SessionVisit {
        session: session.to_owned(),
        observation,
    };
    match change {
        Update::Pending(v) => {
            schema::set(&tx, KEY, &serde_json::to_string(&visit(v))?)?;
            dirty = false;
        }
        Update::Closed(v) => {
            ai::record(&tx, visit(v))?;
            schema::set(&tx, KEY, "")?;
        }
        Update::Coverage(kind) => {
            schema::append(
                &tx,
                Entry {
                    kind: kind.into(),
                    session: session.into(),
                    ..Default::default()
                },
            )?;
        }
        Update::Recover => {
            dirty = recover(&tx)?;
        }
    }
    tx.commit()?;
    Ok(dirty)
}

pub(crate) fn recover(db: &rusqlite::Connection) -> Result<bool> {
    let saved = schema::get(db, KEY)?;
    if saved.is_empty() {
        return Ok(false);
    }
    let last: SessionVisit = serde_json::from_str(&saved)?;
    ai::record(db, last)?;
    schema::set(db, KEY, "")?;
    Ok(true)
}

#[derive(Default, Serialize)]
pub struct Feedback {
    pub gap: bool,
    pub issue: String,
    pub changed: bool,
    pub error: String,
    pub tool: String,
    pub web: String,
    pub elapsed: u64,
}
pub struct Tracker {
    clock: Clock,
    link: Link,
    born: Instant,
    missing: Option<u64>,
    gap: bool,
    idle: bool,
    excluded: bool,
    tx: Option<Sender<Update>>,
    rx: Receiver<Result<bool, String>>,
    worker: Option<JoinHandle<()>>,
}
impl Tracker {
    pub fn new(dir: PathBuf, session: String) -> Self {
        let (tx, input) = channel();
        let (result, rx) = channel();
        let worker = thread::spawn(move || {
            for change in input {
                let reply = commit(&dir, &session, change).map_err(|e| e.to_string());
                let failed = reply.is_err();
                if result.send(reply).is_err() || failed {
                    break;
                }
            }
        });
        let _ = tx.send(Update::Recover);
        Self {
            clock: Clock::default(),
            born: Instant::now(),
            link: Link::default(),
            missing: None,
            gap: false,
            idle: false,
            excluded: false,
            tx: Some(tx),
            rx,
            worker: Some(worker),
        }
    }
    fn enqueue(&self, e: Update) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(e);
        }
    }
    fn drain(&self, mut out: Feedback) -> Feedback {
        for reply in self.rx.try_iter() {
            match reply {
                Ok(dirty) => out.changed |= dirty,
                Err(e) => out.error = format!("AI 活动写入失败，请暂停并检查项目空间。{e}"),
            }
        }
        out
    }
    pub fn update(&mut self, s: Sample) -> Feedback {
        let now = self.born.elapsed().as_millis() as u64;
        let at = browser::now();
        let browser = s.browser();
        let mut out = Feedback::default();
        let mut trusted = now;
        let mut target = None;
        let pulse = self.link.update(browser, at).unwrap_or_default();
        let available = pulse
            .as_ref()
            .is_some_and(|p| matches!(p.state.as_str(), "match" | "other"));
        if self
            .clock
            .last
            .is_some_and(|prev| now.saturating_sub(prev) > SAMPLE_LIMIT)
        {
            self.enqueue(Update::Coverage("activity.delayed"));
        }
        let idle = s.idle >= IDLE && (s.apps || s.web);
        if idle != self.idle {
            self.idle = idle;
            if idle || s.apps || s.web {
                self.enqueue(Update::Coverage(if idle {
                    "activity.idle"
                } else {
                    "activity.returned"
                }));
            }
        }
        if !browser.is_empty() {
            if !available {
                let since = self.missing.get_or_insert(now);
                let unavailable = pulse.is_some() || now.saturating_sub(*since) > browser::TTL;
                out.web = if unavailable {
                    "失联或未授权"
                } else {
                    "连接中"
                }
                .into();
                if !self.gap && unavailable {
                    self.gap = true;
                    self.enqueue(Update::Coverage("ai.gap"));
                }
            } else {
                self.missing = None;
                if self.gap {
                    self.gap = false;
                    self.enqueue(Update::Coverage("ai.resumed"));
                }
                out.web = "已连接".into();
            }
            if let Some(p) = pulse.filter(|p| p.state == "match") {
                trusted = now.saturating_sub(at.saturating_sub(p.at));
                target = Some(Identity {
                    name: p.tool,
                    source: "web",
                    epoch: p.epoch,
                });
            }
        } else {
            if self.missing.take().is_some() && !self.gap {
                self.enqueue(Update::Coverage("ai.unavailable"));
            }
            if self.gap {
                self.enqueue(Update::Coverage("ai.gapEnded"));
                self.gap = false;
            }
            if s.web {
                out.web = "等待浏览器".into();
            }
            if let Some(name) = s.desktop() {
                target = Some(Identity {
                    name: name.into(),
                    source: "desktop",
                    epoch: 0,
                });
            }
        }
        let excluded = target
            .as_ref()
            .is_some_and(|id| s.excluded.contains(&id.name));
        if excluded != self.excluded {
            self.excluded = excluded;
            if excluded || s.apps || s.web {
                self.enqueue(Update::Coverage(if excluded {
                    "ai.excluded"
                } else {
                    "ai.returned"
                }));
            }
        }
        if excluded {
            target = None;
        }
        let wall = Local::now().fixed_offset();
        if let Some(event) = self.clock.advance(now, wall, target, trusted, s.idle) {
            self.enqueue(event);
        }
        if let Some(active) = &self.clock.active {
            out.tool = active.identity.name.clone();
            out.elapsed = active.trusted.saturating_sub(active.start);
        }
        out.gap = self.gap || self.excluded || self.idle;
        out.issue = if self.idle {
            "activity.idle"
        } else if self.excluded {
            "ai.excluded"
        } else if self.gap {
            "ai.gap"
        } else {
            ""
        }
        .into();
        self.drain(out)
    }
    pub fn stop(&mut self) -> Feedback {
        let out = self.update(Sample::default());
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        self.drain(out)
    }
}
impl Drop for Tracker {
    fn drop(&mut self) {
        if self.tx.is_some() {
            self.stop();
        }
    }
}

/// # Safety
/// Supply a live UTF-8 project path and session ID. The returned object must
/// be consumed exactly once by essay_activity_stop, from the creating thread.
#[no_mangle]
pub unsafe extern "C" fn essay_activity_start(
    dir: *const c_char,
    session: *const c_char,
) -> *mut Tracker {
    let dir = PathBuf::from(CStr::from_ptr(dir).to_string_lossy().as_ref());
    let session = CStr::from_ptr(session).to_string_lossy().into_owned();
    Box::into_raw(Box::new(Tracker::new(dir, session)))
}
fn reply(value: Feedback) -> *mut c_char {
    CString::new(serde_json::to_string(&value).unwrap())
        .unwrap()
        .into_raw()
}
/// # Safety
/// Supply an exclusively borrowed observer and a NUL-terminated sample.
#[no_mangle]
pub unsafe extern "C" fn essay_activity_tick(
    handle: *mut Tracker,
    sample: *const c_char,
) -> *mut c_char {
    let Ok(s) = serde_json::from_slice(CStr::from_ptr(sample).to_bytes()) else {
        return reply(Feedback {
            error: "无效的识别状态".into(),
            ..Default::default()
        });
    };
    reply((*handle).update(s))
}
/// # Safety
/// Consume a non-null live observer, freeing the reply with essay_history_free.
#[no_mangle]
pub unsafe extern "C" fn essay_activity_stop(handle: *mut Tracker) -> *mut c_char {
    reply(Box::from_raw(handle).stop())
}
#[no_mangle]
pub extern "C" fn essay_activity_tools() -> *mut c_char {
    CString::new(include_str!("../Tools.json"))
        .unwrap()
        .into_raw()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn at(ms: u64) -> DateTime<FixedOffset> {
        chrono::DateTime::from_timestamp_millis(ms as i64)
            .unwrap()
            .fixed_offset()
    }
    fn app(name: &str) -> Option<Identity> {
        Some(Identity {
            name: name.into(),
            source: "desktop",
            epoch: 0,
        })
    }
    fn closed(update: Option<Update>) -> u64 {
        match update {
            Some(Update::Closed(v)) => v.ms,
            _ => panic!("expected a completed visit"),
        }
    }
    #[test]
    fn switching_pause_idle_and_stale_web_are_bounded() {
        let mut c = Clock::default();
        let tick = |c: &mut Clock, now, id| c.advance(now, at(now), id, now, 0);
        tick(&mut c, 0, app("Cursor"));
        assert_eq!(closed(tick(&mut c, 1700, app("Antigravity"))), 1700);
        assert_eq!(closed(tick(&mut c, 2000, None)), 300);
        tick(&mut c, 6000, app("Cursor"));
        tick(&mut c, 7000, app("Cursor"));
        assert_eq!(
            closed(c.advance(8000, at(8000), None, 8000, IDLE + 300)),
            1700
        );
        tick(&mut c, 10_000, app("ChatGPT"));
        tick(&mut c, 11_000, app("ChatGPT"));
        assert_eq!(closed(tick(&mut c, 520_000, app("ChatGPT"))), 1000);
        let web = |epoch| {
            Some(Identity {
                name: "ChatGPT".into(),
                source: "web",
                epoch,
            })
        };
        assert_eq!(closed(tick(&mut c, 521_000, web(1))), 1000);
        tick(&mut c, 522_000, web(1));
        assert_eq!(closed(tick(&mut c, 523_000, web(2))), 1000);
        c.advance(524_000, at(524_000), web(2), 523_750, 0);
        c.advance(525_000, at(525_000), web(2), 523_750, 0);
        assert_eq!(closed(tick(&mut c, 526_000, None)), 750);
    }
    #[test]
    fn idle_excluded_disabled_and_time_zone_changes() {
        let mut sample = Sample {
            executable: "Cursor.exe".into(),
            ..Default::default()
        };
        assert_eq!(sample.desktop(), None);
        sample.apps = true;
        sample.blocked = true;
        assert_eq!(sample.desktop(), None);
        sample.blocked = false;
        sample.idle = IDLE;
        assert_eq!(sample.desktop(), None);
        sample.executable = "chrome.exe".into();
        sample.idle = 0;
        assert_eq!(sample.browser(), "");
        sample.web = true;
        assert_eq!(sample.browser(), "chrome");
        let mut c = Clock::default();
        c.advance(0, at(0), app("Cursor"), 0, 0);
        let east = chrono::FixedOffset::east_opt(28800).unwrap();
        assert_eq!(
            closed(c.advance(500, at(500).with_timezone(&east), app("Cursor"), 500, 0)),
            500
        );
        assert_eq!(
            closed(c.advance(1100, at(1100).with_timezone(&east), None, 1100, 0)),
            600
        );
    }
}
