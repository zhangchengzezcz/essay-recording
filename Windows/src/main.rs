#![windows_subsystem = "windows"]
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::{c_char, CStr, CString},
    fs,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW},
    UI::WindowsAndMessaging::*,
};
// Keep format literals visible to rustc so captures and types are checked in both languages.
macro_rules! translated_format {
    ($zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if crate::lang::english(){format!($en $(,$arg)*)}else{format!($zh $(,$arg)*)}
    };
}
mod actions;
mod activity;
mod activity_editor;
mod appearance;
mod browser_gate;
mod chat_picture;
mod consent;
mod export;
mod forms;
mod history;
mod lang;
mod library;
mod native;
mod navigation;
mod privacy;
mod project;
mod reader;
mod recording;
mod report;
mod report_pdf;
mod shell;
mod signature;
mod timeline;
mod tray;
mod ui;
mod updates;
mod window;
use actions::*;
use native::*;
use navigation::{display_time, file_size, file_title};
use project::*;
use ui::{Field, Zone};

const CAPTURE_INTERVALS_SECONDS: [u64; 4] = [30, 60, 120, 300];
const ID_EXPORT_VIDEO: i32 = 1;
const ID_EXPORT_PDF: i32 = 2;
const ID_EXPORT_PNG: i32 = 3;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[derive(Default)]
struct App {
    gate: consent::Gate,
    browser_gate_test_enforce: bool,
    projects: Vec<Project>,
    selected: usize,
    page: Page,
    author: appearance::Author,
    updates: updates::Manager,
    hub: HashMap<String, navigation::Summary>,
    history: history::History,
    background: Option<essay_history::monitor::Background>,
    background_at: Option<Instant>,
    refresh_workspace: bool,
    recheck_workspaces: bool,
    timeline: timeline::Timeline,
    library: library::Browser,
    positions: HashMap<Page, navigation::PagePosition>,
    capture_worker: recording::Worker,
    targets: privacy::Targets,
    privacy: privacy::Privacy,
    session: Option<String>,
    running: bool,
    paused: bool,
    capture_issue: &'static str,
    foreground_issue: &'static str,
    front_app: String,
    confirmed_scope: String,
    last: Option<Instant>,
    next: Option<Instant>,
    filter: usize,
    editor: activity_editor::Editor,
    ai: activity::Observer,
    export: Option<JoinHandle<Result<PathBuf, String>>>,
    thumbnails: report::Thumbnails,
    report_job: Option<JoinHandle<Result<report::Pair, String>>>,
    report_preview: report::Pair,
    report_language: usize,
    reader: reader::Reader,
    form: Form,
    panels: Vec<Panel>,
    fields: HashMap<Field, String>,
    focus: Option<Field>,
    scroll: HashMap<Zone, f32>,
    notice: String,
    error: String,
    redraw: bool,
    reset_images: bool,
}
impl App {
    fn project(&self) -> Option<&Project> {
        self.projects.get(self.selected)
    }
    fn panel(&self) -> Option<Panel> {
        self.panels.last().copied()
    }
    fn field(&self, id: Field) -> &str {
        self.fields.get(&id).map(String::as_str).unwrap_or("")
    }
    fn set(&mut self, id: Field, value: impl Into<String>) {
        self.fields.insert(id, value.into());
    }
    fn busy(&self) -> bool {
        self.gate.backup.is_some()
            || self.history.busy()
            || self.editor.working()
            || self.export.is_some()
            || self.report_job.is_some()
    }
    fn locked(&self) -> bool {
        self.running || self.busy() || self.capture_worker.pending()
    }
    fn changed(&mut self) {
        self.redraw = true;
    }
    fn message(&mut self, text: impl Into<String>) {
        self.notice = text.into();
        self.changed()
    }
    fn fail(&mut self, text: impl Into<String>) {
        self.error = text.into();
        self.changed()
    }
    fn offset(&self, area: Zone) -> f32 {
        self.scroll.get(&area).copied().unwrap_or(0.)
    }
    fn scroll_to(&mut self, area: Zone, top: f32) {
        self.scroll.insert(area, top.max(0.));
        self.changed()
    }
}
fn main() {
    if let Err(e) = window::run() {
        unsafe {
            MessageBoxW(
                null_mut(),
                wide(&e).as_ptr(),
                wide("essay recording").as_ptr(),
                MB_ICONERROR,
            );
        }
    }
}
#[cfg(test)]
#[path = "tests/workflow.rs"]
mod tests;
