//! Device-local opt-in for the active project. Never store the window title,
//! process path, keystrokes or browser URL in the history or the settings.
use super::*;
use essay_history::{
    catalog,
    tracking::{Feedback, Sample, Tracker},
};
use std::collections::BTreeSet;
use windows_sys::Win32::{
    Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
    System::{
        SystemInformation::GetTickCount,
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
};

#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Consent {
    pub apps: bool,
    pub web: bool,
    pub excluded: BTreeSet<String>,
}
impl Consent {
    pub fn enabled(&self) -> bool {
        self.apps || self.web
    }
    fn path(project: &Project) -> PathBuf {
        root().parent().unwrap().join("Activity").join(format!(
            "{}.json",
            essay_history::sha256(project.id.as_bytes())
        ))
    }
    pub fn load(project: &Project) -> Self {
        fs::read(Self::path(project))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    fn save(&self, project: &Project) -> std::io::Result<()> {
        let path = Self::path(project);
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, path)
    }
}
#[derive(Default)]
pub struct Observer {
    pub consent: Consent,
    pub files_and_ai: bool,
    pub feedback: Feedback,
    pub page: usize,
    pub expanded: BTreeSet<String>,
    pub focus: i64,
    tracker: Option<Tracker>,
    last: Option<Instant>,
    process: Option<(u32, String, String)>,
    failed: bool,
}

// Read the executable's own product resource for catalog matches only.
fn product_name(path: &[u16]) -> String {
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if size == 0 || size > 4 * 1024 * 1024 {
            return String::new();
        }
        let mut info = vec![0u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, info.as_mut_ptr().cast()) == 0 {
            return String::new();
        }
        let mut data = null_mut();
        let mut length = 0;
        let translation = wide(r"\VarFileInfo\Translation");
        if VerQueryValueW(
            info.as_ptr().cast(),
            translation.as_ptr(),
            &mut data,
            &mut length,
        ) == 0
            || length < 4
            || data.is_null()
        {
            return String::new();
        }
        let code = std::ptr::read_unaligned(data.cast::<[u16; 2]>());
        let key = wide(&format!(
            r"\StringFileInfo\{:04x}{:04x}\ProductName",
            code[0], code[1]
        ));
        if VerQueryValueW(info.as_ptr().cast(), key.as_ptr(), &mut data, &mut length) == 0
            || data.is_null()
            || !(2..=256).contains(&length)
        {
            return String::new();
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(
            data.cast::<u16>(),
            length as usize - 1,
        ))
        .trim()
        .to_owned()
    }
}
fn process_name(pid: u32, apps: bool) -> (String, String) {
    let mut path = vec![0u16; 32768];
    let mut n = path.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return Default::default();
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut n);
        CloseHandle(process);
        if ok == 0 || n == 0 || n as usize >= path.len() {
            return Default::default();
        }
    }
    let full = String::from_utf16_lossy(&path[..n as usize]);
    let name = file_title(&full).to_owned();
    let product = if apps && catalog::windows(&name, "").is_some() {
        product_name(&path)
    } else {
        String::new()
    };
    (name, product)
}
fn idle_ms() -> u64 {
    let mut input = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut input) == 0 {
            return essay_history::tracking::IDLE;
        }
        GetTickCount().wrapping_sub(input.dwTime) as u64
    }
}
impl Observer {
    fn sample(&mut self, excluded: &str) -> Sample {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        }
        if self.process.as_ref().is_none_or(|s| s.0 != pid) {
            let (name, product) = if pid == 0 {
                Default::default()
            } else {
                process_name(pid, self.consent.apps)
            };
            self.process = Some((pid, name, product));
        }
        let (_, executable, product) = self.process.as_ref().unwrap();
        Sample {
            apps: self.consent.apps,
            web: self.consent.web,
            executable: executable.clone(),
            product: product.clone(),
            blocked: executable.is_empty() || executable.eq_ignore_ascii_case(excluded),
            idle: idle_ms(),
            excluded: self.consent.excluded.iter().cloned().collect(),
            ..Default::default()
        }
    }
}
impl App {
    pub fn update_ai_consent(&mut self, value: Consent) -> Result<(), String> {
        let project = self.project().ok_or("请先选择项目。")?;
        let saved = value.save(project);
        // A failed preference write must not leave revoked access active.
        if let Err(e) = saved {
            self.finish_ai();
            self.ai.consent = Consent::default();
            return Err(format!("无法保存授权，已停止本次识别。{e}"));
        }
        self.ai.consent = value;
        self.ai.process = None;
        self.ai.last = None;
        self.ai.failed = false;
        self.sample_ai();
        Ok(())
    }
    pub fn finish_ai(&mut self) {
        if let Some(mut tracker) = self.ai.tracker.take() {
            let reply = tracker.stop();
            self.refresh_workspace |= reply.changed;
            if !reply.error.is_empty() {
                self.fail(reply.error);
            }
        }
        self.ai.last = None;
        self.ai.feedback = Default::default();
        self.ai.process = None;
    }
    pub fn begin_files_and_ai(&mut self) -> Result<(), String> {
        if !self.ai.consent.enabled() {
            return Err("请先开启桌面应用或网站识别。".into());
        }
        if self.running {
            return Err("请先停止当前记录。".into());
        }
        self.ai.files_and_ai = true;
        if let Err(e) = self.start(true) {
            self.ai.files_and_ai = false;
            return Err(e);
        }
        Ok(())
    }
    pub fn sample_ai(&mut self) {
        if self.paused
            || !self.running
            || self.ai.failed
            || !self.ai.consent.enabled()
            || (self.files_only && !self.ai.files_and_ai)
        {
            if self.ai.tracker.is_some() {
                self.finish_ai();
            }
            return;
        }
        if self
            .ai
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_millis(300))
        {
            return;
        }
        self.ai.last = Some(Instant::now());
        if self.ai.tracker.is_none() {
            let (Some(p), Some(session)) = (self.project(), &self.session) else {
                return;
            };
            self.ai.tracker = Some(Tracker::new(p.dir(), session.clone()));
        }
        let current = self.ai.sample(&self.privacy.exclude);
        let reply = self.ai.tracker.as_mut().unwrap().update(current);
        self.refresh_workspace |= reply.changed;
        if !reply.error.is_empty() {
            self.ai.failed = true;
            self.finish_ai();
            self.fail(reply.error);
        } else {
            self.redraw |= self.ai.feedback.tool != reply.tool
                || self.ai.feedback.web != reply.web
                || self.ai.feedback.elapsed / 1000 != reply.elapsed / 1000;
            self.ai.feedback = reply;
        }
    }
    pub fn resume_ai(&mut self) {
        self.ai.failed = false;
        self.sample_ai();
    }
}
