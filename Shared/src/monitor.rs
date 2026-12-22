//! One background worker per application. Workspace checks do not start a
//! recording session, request screen access, or inspect foreground apps.
use crate::{schema, storage, tracking, watch::Monitor, workspace, Policy};
use anyhow::Result;
use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    ffi::{c_char, CStr, CString},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Project {
    pub dir: PathBuf,
    pub session: String,
    // Changes when the active workspace binding or background preference changes.
    pub refresh: String,
}

#[derive(Debug, Serialize)]
pub struct Notice {
    pub dir: PathBuf,
    pub warning: String,
    pub changed: bool,
}
#[derive(Default)]
struct ProjectWatch {
    root: String,
    monitor: Option<Monitor>,
    last: Option<Instant>,
    previous: Option<Project>,
    more: bool,
    discovered: bool,
    warning: String,
    failed: bool,
    needs_content_pass: bool,
}
impl ProjectWatch {
    fn poll(&mut self, project: &Project, wake: bool) -> Result<Option<Notice>> {
        if !project.dir.join("history.sqlite").is_file() {
            return Ok(None);
        }
        let start = self.previous.is_none();
        let updated = self.previous.as_ref() != Some(project);
        let fallback = self.last.is_none_or(|t| {
            t.elapsed() >= Duration::from_secs(if self.monitor.is_none() { 8 } else { 60 })
        });
        let due = self.monitor.as_mut().is_some_and(Monitor::due);
        let signaled = due && self.monitor.as_ref().is_some_and(|m| m.notified);
        // A notification may refer to an item from an earlier batch. Finish
        // this pass first, then recheck once without starving the tail.
        self.needs_content_pass |= signaled;
        let signaled = !self.more && std::mem::take(&mut self.needs_content_pass);
        let opened = updated
            && !project.refresh.is_empty()
            && self
                .previous
                .as_ref()
                .is_none_or(|p| p.refresh != project.refresh);
        let mut force = start || wake || self.failed || opened || (updated && self.root.is_empty());
        if !updated && !wake && !fallback && !due && !self.more && !signaled {
            return Ok(None);
        }
        self.previous = Some(project.clone());
        self.last = Some(Instant::now());
        let mut db = schema::setup(&project.dir)?;
        let root = schema::get(&db, "root")?;
        let enabled = Policy::load(&db)?.automatic || !project.session.is_empty();
        let active = if enabled { root.clone() } else { String::new() };
        if self.root != active {
            force = true;
            self.root = active;
            self.monitor = None;
        }
        if !self.root.is_empty()
            && self.monitor.is_none()
            && workspace::guard_root(&db, Path::new(&self.root)).is_ok()
        {
            self.monitor = Monitor::start(Path::new(&self.root)).ok();
        }
        if !start && !self.failed && self.root.is_empty() {
            self.more = false;
            return Ok(None);
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let head = schema::get(&tx, "head")?;
        if start || self.failed {
            // Verify the existing chain and every referenced object before a
            // catch-up write. Corrupt projects are left untouched.
            storage::verify(&tx)?;
            if project.session.is_empty() {
                tracking::recover(&tx)?;
            }
        }
        let mut message = String::new();
        self.discovered = force || self.discovered && self.more;
        if !self.root.is_empty() {
            let discovery = if !project.session.is_empty() {
                ""
            } else if self.discovered {
                workspace::REOPENED
            } else {
                workspace::BACKGROUND
            };
            schema::set(&tx, "active", &project.session)?;
            let recovering = !schema::get(&tx, "gap")?.is_empty() && !self.more;
            // Writers can preserve both byte count and mtime. A real watcher
            // event warrants a content pass, a quiet timer only a metadata pass.
            message = workspace::reconcile(
                &tx,
                Path::new(&root),
                force || recovering || signaled,
                discovery,
            )?;
            if workspace::guard_root(&tx, Path::new(&root)).is_err() {
                self.monitor = None;
            }
            schema::set(&tx, "active", "")?;
        }
        let changed = head != schema::get(&tx, "head")?;
        self.more =
            !self.root.is_empty() && schema::get(&tx, "pending")?.parse::<usize>().unwrap_or(0) > 0;
        tx.commit()?;
        self.failed = false;
        let announce = changed || self.warning != message;
        self.warning = message.clone();
        Ok(announce.then(|| Notice {
            dir: project.dir.clone(),
            changed,
            warning: message,
        }))
    }
}

enum Command {
    Refresh(Vec<Project>, bool),
    Stop,
}
pub struct Background {
    tx: Sender<Command>,
    rx: Receiver<Notice>,
    worker: Option<JoinHandle<()>>,
    previous: Vec<Project>,
}
impl Default for Background {
    fn default() -> Self {
        let (tx, commands) = mpsc::channel();
        let (notices, rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut watchers = HashMap::<PathBuf, ProjectWatch>::new();
            let mut projects = Vec::<Project>::new();
            loop {
                let mut wake = false;
                match commands.recv_timeout(Duration::from_millis(600)) {
                    Ok(Command::Refresh(list, force)) => {
                        watchers.retain(|dir, _| list.iter().any(|p| p.dir == *dir));
                        projects = list;
                        wake = force;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
                for p in &projects {
                    let w = watchers.entry(p.dir.clone()).or_default();
                    let notice = match w.poll(p, wake) {
                        Ok(None) => continue,
                        Ok(Some(update)) => update,
                        Err(e) => {
                            w.more = false;
                            w.failed = true;
                            let warning = format!("自动校验未完成，历史保持不变。{e}");
                            if w.warning == warning {
                                continue;
                            }
                            w.warning = warning.clone();
                            Notice {
                                dir: p.dir.clone(),
                                changed: false,
                                warning,
                            }
                        }
                    };
                    if notices.send(notice).is_err() {
                        return;
                    }
                }
            }
        });
        Self {
            tx,
            rx,
            worker: Some(worker),
            previous: vec![],
        }
    }
}
impl Background {
    pub fn poll(&mut self, projects: Vec<Project>, wake: bool) -> Vec<Notice> {
        if wake || projects != self.previous {
            self.previous = projects.clone();
            let _ = self.tx.send(Command::Refresh(projects, wake));
        }
        self.rx.try_iter().collect()
    }
}
impl Drop for Background {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        if let Some(job) = self.worker.take() {
            let _ = job.join();
        }
    }
}
#[no_mangle]
pub extern "C" fn essay_workspaces_start() -> *mut Background {
    Box::into_raw(Box::default())
}
/// # Safety
/// Handle must be valid and exclusively borrowed. Pass a JSON array of projects.
#[no_mangle]
pub unsafe extern "C" fn essay_workspaces_poll(
    handle: *mut Background,
    input: *const c_char,
    wake: bool,
) -> *mut c_char {
    let Ok(projects) = serde_json::from_slice(CStr::from_ptr(input).to_bytes()) else {
        return std::ptr::null_mut();
    };
    let feedback = (*handle).poll(projects, wake);
    CString::new(serde_json::to_string(&feedback).unwrap())
        .unwrap()
        .into_raw()
}
/// # Safety
/// Consume a monitor returned by essay_workspaces_start exactly once.
#[no_mangle]
pub unsafe extern "C" fn essay_workspaces_stop(handle: *mut Background) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}
