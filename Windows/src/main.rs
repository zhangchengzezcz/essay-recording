#![windows_subsystem = "windows"]
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{c_char, CStr, CString},
    fs,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::InvalidateRect,
    System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::WindowsAndMessaging::*,
};
mod appearance;
mod controls;
mod dialogs;
mod export;
mod control_ids {
    include!(concat!(env!("OUT_DIR"), "/control_ids.rs"));
}
use control_ids::*;
mod history;
mod library;
mod native;
mod navigation;
mod privacy;
mod project;
mod recording;
mod report;
mod surface;
mod theme;
mod workspace;
use controls::Ui;
use native::*;
use project::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
const CAPTURE_INTERVALS_SECONDS: [u64; 4] = [30, 60, 120, 300];
#[derive(Default)]
struct App {
    projects: Vec<Project>,
    author: appearance::Author,
    privacy: privacy::Privacy,
    capture_worker: recording::Worker,
    files_only: bool,
    selected: usize,
    archived: bool,
    sidebar: Vec<usize>,
    hub_cache: BTreeMap<String, navigation::HubSummary>,
    view: i32,
    history: history::History,
    rows: Vec<navigation::Target>,
    session: Option<String>,
    displays: Vec<String>,
    running: bool,
    track_input: bool,
    paused: bool,
    next: Option<Instant>,
    last: Option<Instant>,
    job: Option<std::thread::JoinHandle<Result<PathBuf, String>>>,
}
thread_local! {static INTERRUPTED:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
thread_local! {static STATE:RefCell<App>=RefCell::new(App::default());}
unsafe extern "system" fn dialog(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let u = Ui(h);
    let paint = theme::essay_dialog_theme(h, m, w, l);
    if paint != 0 {
        return paint;
    }
    STATE.with(|state| {
        let Ok(mut a) = state.try_borrow_mut() else {
            // Lock notifications can arrive while a nested file or report dialog owns the UI.
            if m == WM_DISPLAYCHANGE
                || (m == WM_WTSSESSION_CHANGE && matches!(w, 1 | 2 | 3 | 4 | 7))
                || (m == WM_POWERBROADCAST && w == 4)
            {
                INTERRUPTED.with(|interrupted| interrupted.set(true));
            }
            return 0;
        };
        if INTERRUPTED.with(|i| i.replace(false)) {
            a.cancel_capture();
            a.pause(u, "系统或显示器状态变化，请重新选择目标。");
            a.refresh_displays(u);
        }
        match m {
            WM_INITDIALOG => {
                remember_layout(h);
                appearance::initialize(h);
                surface::prepare(h);
                a.author = appearance::Author::load();
                a.init(u);
                #[cfg(not(test))]
                if a.author.seen != appearance::VERSION {
                    PostMessageW(h, WM_APP + 1, 0, 0);
                }
                WTSRegisterSessionNotification(h, 0);
                attach_record_icon(GetDlgItem(h, ID_START_RECORDING));
                SetTimer(h, 1, 500, None);
                let icon = LoadIconW(GetModuleHandleW(null()), 1 as _);
                SendMessageW(h, WM_SETICON, 1, icon as isize);
            }
            m if m == WM_APP + 1 => appearance::edit(u, &mut a.author, true),
            WM_DRAWITEM
                if appearance::TABS.contains(&(w as i32))
                    || matches!(w as i32, ID_HUB | ID_ARCHIVES) =>
            {
                let active = match w as i32 {
                    ID_HUB => a.view == ID_HUB && !a.archived,
                    ID_ARCHIVES => a.view == ID_HUB && a.archived,
                    id => a.view == id,
                };
                appearance::sidebar_item(l, active);
            }
            WM_DRAWITEM if w == ID_PROFILE as usize => appearance::draw_author(l, &a.author, false),
            WM_DPICHANGED => {
                // Let the system resize the dialog and fonts, then anchor its children at the new DPI.
                PostMessageW(h, WM_APP + 2, 0, 0);
                return 0;
            }
            m if m == WM_APP + 2 => {
                appearance::refresh_fonts(h);
                resize_layout(h);
                surface::prepare(h);
            }
            WM_SIZE => resize_layout(h),
            WM_GETMINMAXINFO => constrain_layout(l),
            WM_DRAWITEM if w == ID_FRAME_LIST as usize => {
                let index = frame_index(l) as usize;
                let file = a.projects.get(a.selected).and_then(|p| {
                    p.frames
                        .get(index)
                        .map(|f| path(&p.dir().join(f.image_name())))
                });
                draw_thumbnail(l, file.as_ref().map_or(null(), |f| f.as_ptr()));
            }
            WM_DRAWITEM if w == ID_FRAME_PREVIEW as usize => {
                let file = a.projects.get(a.selected).and_then(|p| {
                    p.frames
                        .get(u.frame())
                        .map(|f| path(&p.dir().join(f.image_name())))
                });
                preview(l, file.as_ref().map_or(null(), |f| f.as_ptr()));
            }
            WM_DRAWITEM
                if matches!(
                    w as i32,
                    ID_PROJECT_LIST | ID_ACTIVITY | ID_LIBRARY | ID_OVERVIEW
                ) =>
            {
                surface::list_row(l)
            }
            WM_DRAWITEM => {
                surface::button(l, false);
            }
            WM_DISPLAYCHANGE => {
                a.cancel_capture();
                a.pause(u, "显示器配置已更改，请重新选择");
                a.refresh_displays(u);
            }
            WM_WTSSESSION_CHANGE if matches!(w, 1 | 2 | 3 | 4 | 7) => {
                a.cancel_capture();
                a.pause(u, "屏幕锁定或会话切换");
            }
            WM_POWERBROADCAST if w == 4 => {
                a.cancel_capture();
                a.pause(u, "系统休眠");
            }
            WM_TIMER => a.tick(u),
            WM_COMMAND if (w & 65535) == 2 => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            WM_COMMAND => a.command(u, (w & 65535) as i32, (w >> 16) as u32),
            WM_DESTROY => {
                appearance::release(h);
                WTSUnRegisterSessionNotification(h);
                release_record_icon(GetDlgItem(h, ID_START_RECORDING));
            }
            WM_CLOSE => {
                if a.job.is_some() || a.history.job.is_some() {
                    u.error("请等待导出完成。");
                    return 1;
                }
                a.stop(u);
                KillTimer(h, 1);
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    })
}
fn main() {
    unsafe {
        let mutex = CreateMutexW(null(), 0, wide("Local\\EssayRecording.Main").as_ptr());
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(null(), wide("essay recording").as_ptr());
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
            return;
        }
        initialize_text_controls();
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let res = DialogBoxParamW(
            GetModuleHandleW(null()),
            ID_MAIN_DIALOG as _,
            null_mut(),
            Some(dialog),
            0,
        );
        if res == -1 {
            Ui(null_mut()).error(&std::io::Error::last_os_error().to_string());
        }
        CoUninitialize();
    }
}

#[cfg(test)]
#[path = "tests/dialog.rs"]
mod tests;

#[link(name = "Wtsapi32")]
extern "system" {
    fn WTSRegisterSessionNotification(h: HWND, flags: u32) -> i32;
    fn WTSUnRegisterSessionNotification(h: HWND) -> i32;
}

unsafe fn initialize_text_controls() {
    use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    LoadLibraryExW(
        wide("Msftedit.dll").as_ptr(),
        null_mut(),
        LOAD_LIBRARY_SEARCH_SYSTEM32,
    );
}
