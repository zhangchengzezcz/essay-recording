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
mod export;
type Str = *const c_char;
extern "C" {
    fn monitor(i: i32, name: bool) -> Str;
    fn snap(path: Str, id: Str) -> Str;
    fn telemetry(mode: i32, counts: *mut i64);
    fn foreground() -> Str;
    fn preview(item: isize, file: Str);
    fn video(
        out: Str,
        paths: *const Str,
        titles: *const Str,
        n: i32,
        width: i32,
        seconds: f64,
        marks: bool,
    ) -> Str;
    fn page(
        out: Str,
        png: bool,
        title: Str,
        summary: Str,
        paths: *const Str,
        labels: *const Str,
        n: i32,
        cols: i32,
        rows: i32,
    ) -> bool;
}
fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}
fn path(s: &Path) -> CString {
    cs(&s.to_string_lossy())
}
unsafe fn read(s: Str) -> String {
    if s.is_null() {
        String::new()
    } else {
        CStr::from_ptr(s).to_string_lossy().into_owned()
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn now() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
fn stamp() -> String {
    Local::now().format("%Y%m%d-%H%M%S-%f").to_string()
}
fn root() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("essay recording")
        .join("writing_process")
}
#[derive(Serialize, Deserialize, Clone)]
struct Frame {
    file: String,
    time: String,
    note: String,
    included: bool,
}
#[derive(Serialize, Deserialize, Clone, Default)]
struct Project {
    id: String,
    title: String,
    interval: usize,
    seconds: u64,
    counts: [i64; 4],
    apps: BTreeMap<String, u64>,
    frames: Vec<Frame>,
    deleted: Vec<String>,
}
impl Project {
    fn dir(&self) -> PathBuf {
        root().join(&self.id)
    }
    fn save(&self) -> std::io::Result<()> {
        let d = self.dir();
        fs::create_dir_all(&d)?;
        fs::write(d.join("project.tmp"), serde_json::to_vec_pretty(self)?)?;
        fs::rename(d.join("project.tmp"), d.join("project.json"))
    }
}
const PERIOD: [u64; 4] = [30, 60, 120, 300];
#[derive(Default)]
struct App {
    projects: Vec<Project>,
    selected: usize,
    displays: Vec<String>,
    running: bool,
    paused: bool,
    next: Option<Instant>,
    last: Option<Instant>,
    job: Option<std::thread::JoinHandle<Result<PathBuf, String>>>,
}
thread_local! {static STATE:RefCell<App>=RefCell::new(App::default());}
#[derive(Copy, Clone)]
struct Ui(HWND);
impl Ui {
    fn set(self, id: i32, s: &str) {
        unsafe {
            SetDlgItemTextW(self.0, id, wide(s).as_ptr());
        }
    }
    fn text(self, id: i32) -> String {
        let mut b = [0; 1024];
        unsafe {
            let n = GetDlgItemTextW(self.0, id, b.as_mut_ptr(), 1024);
            String::from_utf16_lossy(&b[..n as usize]).trim().to_owned()
        }
    }
    fn msg(self, id: i32, m: u32, v: usize) -> isize {
        unsafe { SendDlgItemMessageW(self.0, id, m, v, 0) }
    }
    fn add(self, id: i32, s: &str) {
        unsafe {
            SendDlgItemMessageW(
                self.0,
                id,
                if id == 105 || id == 115 {
                    LB_ADDSTRING
                } else {
                    CB_ADDSTRING
                },
                0,
                wide(s).as_ptr() as isize,
            );
        }
    }
    fn index(self, id: i32) -> usize {
        self.msg(id, CB_GETCURSEL, 0).max(0) as usize
    }
    fn frame(self) -> usize {
        self.msg(115, LB_GETCURSEL, 0) as usize
    }
    fn check(self, id: i32) -> bool {
        self.msg(id, BM_GETCHECK, 0) == 1
    }
    fn confirm(self, s: &str) -> bool {
        unsafe {
            MessageBoxW(
                self.0,
                wide(s).as_ptr(),
                wide("essay recording").as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
            ) == IDYES
        }
    }
    fn error(self, s: &str) {
        unsafe {
            MessageBoxW(
                self.0,
                wide(s).as_ptr(),
                wide("essay recording").as_ptr(),
                MB_ICONERROR,
            );
        }
    }
    fn redraw(self) {
        unsafe {
            InvalidateRect(GetDlgItem(self.0, 116), null(), 1);
        }
    }
}
impl App {
    fn init(&mut self, u: Ui) {
        for (id, items, sel) in [
            (107, vec!["30 秒", "1 分钟", "2 分钟", "5 分钟"], 1),
            (123, vec!["1080p", "720p"], 0),
            (124, vec!["0.5 秒/帧", "1 秒/帧", "1.5 秒/帧", "2 秒/帧"], 1),
            (127, vec!["2 × 2", "2 × 3", "3 × 3"], 1),
            (128, vec!["中文", "English"], 0),
        ] {
            for s in items {
                u.add(id, s);
            }
            u.msg(id, CB_SETCURSEL, sel);
        }
        u.msg(125, BM_SETCHECK, 1);
        unsafe {
            for i in 0..32 {
                let id = monitor(i, false);
                if id.is_null() {
                    break;
                }
                self.displays.push(read(id));
                u.add(106, &format!("{} · {}", i + 1, read(monitor(i, true))));
            }
        }
        u.msg(106, CB_SETCURSEL, 0);
        if let Ok(entries) = fs::read_dir(root()) {
            for e in entries.flatten() {
                let Ok(data) = fs::read(e.path().join("project.json")) else {
                    continue;
                };
                if let Ok(p) = serde_json::from_slice::<Project>(&data) {
                    if p.dir() == e.path()
                        && p.interval < 4
                        && p.frames
                            .iter()
                            .all(|f| Path::new(&f.file).file_name() == Some(f.file.as_ref()))
                    {
                        self.projects.push(p)
                    }
                }
            }
        }
        self.projects.sort_by(|a, b| b.id.cmp(&a.id));
        self.list(u);
    }
    fn list(&self, u: Ui) {
        u.msg(105, LB_RESETCONTENT, 0);
        for p in &self.projects {
            u.add(105, &p.title);
        }
        u.msg(105, LB_SETCURSEL, self.selected);
        self.load(u);
    }
    fn load(&self, u: Ui) {
        if let Some(p) = self.projects.get(self.selected) {
            u.set(101, &p.title);
            u.msg(107, CB_SETCURSEL, p.interval);
        } else {
            u.set(101, "");
        }
        self.frames(u, 0);
    }
    fn frames(&self, u: Ui, i: usize) {
        u.msg(115, LB_RESETCONTENT, 0);
        if let Some(p) = self.projects.get(self.selected) {
            for (j, f) in p.frames.iter().enumerate() {
                u.add(
                    115,
                    &format!(
                        "{}  {:03}   {}",
                        if f.included { "✓" } else { "–" },
                        j + 1,
                        f.time.split_whitespace().last().unwrap_or("")
                    ),
                );
            }
            u.msg(115, LB_SETCURSEL, i.min(p.frames.len().saturating_sub(1)));
        }
        self.note(u);
        self.status(u);
    }
    fn note(&self, u: Ui) {
        u.set(
            120,
            self.projects
                .get(self.selected)
                .and_then(|p| p.frames.get(u.frame()))
                .map_or("", |f| &f.note),
        );
        u.redraw();
    }
    fn status(&self, u: Ui) {
        let Some(p) = self.projects.get(self.selected) else {
            u.set(114, "请先输入名称并新建项目");
            u.set(122, "");
            return;
        };
        let state = if self.paused {
            "已暂停".into()
        } else if self.running {
            format!(
                "录制中 · {} 秒后截屏",
                self.next
                    .unwrap()
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    + 1
            )
        } else {
            "已停止".into()
        };
        u.set(
            114,
            &format!(
                "{}   {:02}:{:02}:{:02}",
                state,
                p.seconds / 3600,
                p.seconds / 60 % 60,
                p.seconds % 60
            ),
        );
        u.set(
            122,
            &format!(
                "已选 {} / {} 帧     键盘 {} 次     点击 {} 次     滚动 {} 次     鼠标移动 {} px",
                p.frames.iter().filter(|f| f.included).count(),
                p.frames.len(),
                p.counts[0],
                p.counts[1],
                p.counts[2],
                p.counts[3]
            ),
        );
    }
    fn save(&self, u: Ui) {
        if let Some(p) = self.projects.get(self.selected) {
            if let Err(e) = p.save() {
                u.set(131, &format!("保存失败 {e}"));
            }
        }
    }
    fn capture(&mut self, u: Ui) {
        let Some(id) = self.displays.get(u.index(106)) else {
            u.error("未找到显示器");
            return;
        };
        let p = &mut self.projects[self.selected];
        let file = format!("{}.jpg", stamp());
        let err = unsafe { snap(path(&p.dir().join(&file)).as_ptr(), cs(id).as_ptr()) };
        self.next = Some(Instant::now() + Duration::from_secs(PERIOD[p.interval]));
        if !err.is_null() {
            u.set(131, &unsafe { read(err) });
            return;
        }
        p.frames.push(Frame {
            file,
            time: now(),
            included: true,
            note: String::new(),
        });
        let i = p.frames.len() - 1;
        self.save(u);
        self.frames(u, i);
    }
    fn poll(&mut self, u: Ui, stop: bool) {
        let p = &mut self.projects[self.selected];
        let mut counts = [0; 4];
        unsafe { telemetry(if stop { 2 } else { 0 }, counts.as_mut_ptr()) };
        for (a, b) in p.counts.iter_mut().zip(counts) {
            *a += b
        }
        let last = self.last.as_mut().unwrap();
        let delta = last.elapsed().as_secs();
        *last += Duration::from_secs(delta);
        p.seconds += delta;
        if u.check(108) && delta > 0 {
            let name = unsafe { read(foreground()) };
            if !name.is_empty() {
                *p.apps.entry(name).or_default() += delta;
            }
        }
        if stop || p.seconds % 10 == 0 && delta > 0 {
            self.save(u);
        }
    }
    fn stop(&mut self, u: Ui) {
        if self.running && !self.paused {
            self.poll(u, true);
        }
        self.running = false;
        self.paused = false;
        u.set(111, "暂停");
        self.status(u);
    }
    fn tick(&mut self, u: Ui) {
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            match self.job.take().unwrap().join() {
                Ok(Ok(p)) => {
                    u.set(131, "导出完成");
                    let _ = std::process::Command::new("explorer.exe").arg(p).spawn();
                }
                Ok(Err(e)) => u.error(&e),
                Err(_) => u.error("导出失败"),
            }
        }
        if self.running && !self.paused {
            self.poll(u, false);
            if Instant::now() >= self.next.unwrap() {
                self.capture(u);
            }
            self.status(u);
        }
    }
    fn command(&mut self, u: Ui, id: i32, code: u32) {
        if (id == 105 || id == 115 || id == 107) && code != 1 {
            return;
        }
        if self.running && matches!(id, 102 | 104 | 105) {
            u.msg(105, LB_SETCURSEL, self.selected);
            u.set(131, "请先结束录制再切换项目。");
            return;
        }
        if self.job.is_some() && matches!(id, 104 | 119 | 126 | 129 | 130) {
            u.set(131, "正在导出，请稍候。");
            return;
        }
        if id == 102 {
            let title = u.text(101);
            if title.is_empty() {
                u.error("请先填写项目名称。");
                return;
            }
            let p = Project {
                id: stamp(),
                title,
                interval: u.index(107),
                ..Default::default()
            };
            if let Err(e) = p.save() {
                u.error(&e.to_string());
                return;
            }
            self.projects.insert(0, p);
            self.selected = 0;
            self.list(u);
            return;
        }
        if self.projects.is_empty() {
            return;
        }
        let f = u.frame();
        let p = &mut self.projects[self.selected];
        match id {
            103 => {
                let title = u.text(101);
                if title.is_empty() {
                    return;
                }
                p.title = title;
                self.save(u);
                self.list(u);
            }
            104 => {
                if u.confirm("永久删除当前写作项目及其截图和导出文件？") {
                    if let Err(e) = fs::remove_dir_all(p.dir()) {
                        u.error(&e.to_string());
                        return;
                    }
                    self.projects.remove(self.selected);
                    self.selected = 0;
                    self.list(u);
                }
            }
            105 => {
                let i = u.msg(105, LB_GETCURSEL, 0) as usize;
                if i < self.projects.len() {
                    self.selected = i;
                    self.load(u);
                }
            }
            107 => {
                p.interval = u.index(107);
                self.next = Some(Instant::now() + Duration::from_secs(PERIOD[p.interval]));
                self.save(u);
            }
            109 => {
                let _ = std::process::Command::new("explorer.exe")
                    .arg(p.dir())
                    .spawn();
            }
            110 | 111 if (id == 110 && !self.running) || (id == 111 && self.paused) => {
                if self.displays.is_empty() {
                    u.error("未找到显示器");
                    return;
                }
                self.running = true;
                self.paused = false;
                self.last = Some(Instant::now());
                unsafe { telemetry(1, null_mut()) };
                u.set(111, "暂停");
                if id == 110 {
                    self.capture(u)
                } else {
                    self.next = Some(Instant::now() + Duration::from_secs(PERIOD[p.interval]));
                    self.status(u);
                }
            }
            111 if self.running => {
                self.poll(u, true);
                self.paused = true;
                u.set(111, "继续");
                self.status(u);
            }
            112 => self.stop(u),
            113 => self.capture(u),
            115 => self.note(u),
            117 | 118 | 119 | 121 if f < p.frames.len() => {
                match id {
                    117 => p.frames[f].included = !p.frames[f].included,
                    118 => p.frames.iter_mut().for_each(|x| x.included = true),
                    119 => {
                        if !u.confirm("永久删除这张截图？") {
                            return;
                        }
                        if let Err(e) = fs::remove_file(p.dir().join(&p.frames[f].file)) {
                            u.error(&e.to_string());
                            return;
                        }
                        p.deleted.push(p.frames.remove(f).time);
                    }
                    _ => p.frames[f].note = u.text(120),
                }
                self.save(u);
                self.frames(u, f);
            }
            126 | 129 | 130 => {
                if !p.frames.iter().any(|x| x.included) {
                    u.error("请先选择截图。");
                    return;
                }
                let project = p.clone();
                let options = (
                    u.index(123),
                    u.index(124),
                    u.check(125),
                    u.index(127),
                    u.index(128) == 0,
                );
                u.set(131, "正在导出…");
                self.job = Some(std::thread::spawn(move || {
                    export::run(project, id, options)
                }));
            }
            _ => {}
        }
    }
}
unsafe extern "system" fn dialog(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let u = Ui(h);
    STATE.with(|state| {
        let Ok(mut a) = state.try_borrow_mut() else {
            return 0;
        };
        match m {
            WM_INITDIALOG => {
                a.init(u);
                SetTimer(h, 1, 500, None);
                let icon = LoadIconW(GetModuleHandleW(null()), 1 as _);
                SendMessageW(h, WM_SETICON, 1, icon as isize);
            }
            WM_DRAWITEM if w == 116 => {
                let file = a.projects.get(a.selected).and_then(|p| {
                    p.frames
                        .get(u.frame())
                        .map(|f| path(&p.dir().join(&f.file)))
                });
                preview(l, file.as_ref().map_or(null(), |f| f.as_ptr()));
            }
            WM_TIMER => a.tick(u),
            WM_COMMAND if (w & 65535) == 2 => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            WM_COMMAND => a.command(u, (w & 65535) as i32, (w >> 16) as u32),
            WM_CLOSE => {
                if a.job.is_some() {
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
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let res = DialogBoxParamW(
            GetModuleHandleW(null()),
            100 as _,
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
mod tests {
    use super::*;
    #[test]
    fn dialog_project_flow() {
        unsafe {
            CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
            let h = CreateDialogParamW(
                GetModuleHandleW(null()),
                100 as _,
                null_mut(),
                Some(dialog),
                0,
            );
            assert!(!h.is_null());
            let u = Ui(h);
            assert_eq!(
                u.index(107),
                STATE.with(|a| a.borrow().projects.first().map_or(1, |p| p.interval))
            );
            let title = format!("Test {}", stamp());
            u.set(101, &title);
            SendMessageW(h, WM_COMMAND, 102, 0);
            let dir = STATE.with(|a| {
                let a = a.borrow();
                assert_eq!(a.projects[0].title, title);
                a.projects[0].dir()
            });
            u.set(101, "论文测试");
            SendMessageW(h, WM_COMMAND, 103, 0);
            let saved: Project =
                serde_json::from_slice(&fs::read(dir.join("project.json")).unwrap()).unwrap();
            assert_eq!(saved.title, "论文测试");
            DestroyWindow(h);
            CoUninitialize();
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
