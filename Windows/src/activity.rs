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
    pub excluded: BTreeSet<String>,
}
impl Consent {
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
    pub feedback: Feedback,
    pub page: usize,
    pub expanded: BTreeSet<String>,
    pub focus: i64,
    tracker: Option<Tracker>,
    last: Option<Instant>,
    process: Option<(u32, String, String, String)>,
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
fn process_name(pid: u32, apps: bool) -> (String, String, String) {
    let mut path = vec![0u16; 32768];
    let mut n = path.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return (String::new(), String::new(), String::new());
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut n);
        CloseHandle(process);
        if ok == 0 || n == 0 || n as usize >= path.len() {
            return (String::new(), String::new(), String::new());
        }
    }
    let full = String::from_utf16_lossy(&path[..n as usize]);
    let name = file_title(&full).to_owned();
    let product = if apps && catalog::windows(&name, "").is_some() {
        product_name(&path)
    } else {
        String::new()
    };
    (name, product, full)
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
    fn sample(
        &mut self,
        excluded: &str,
        targets: Option<&privacy::Targets>,
    ) -> (Sample, &'static str) {
        let mut pid = 0;
        let window = unsafe { GetForegroundWindow() };
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
        }
        if pid == 0 || window.is_null() || targets.is_some_and(|area| !area.contains(window, pid)) {
            self.process = None;
            return (
                Sample {
                    blocked: true,
                    ..Default::default()
                },
                if pid == 0 {
                    "activity.unavailable"
                } else {
                    "activity.excluded"
                },
            );
        }
        if self.process.as_ref().is_none_or(|s| s.0 != pid) {
            let (name, product, full) = if pid == 0 {
                Default::default()
            } else {
                process_name(pid, true)
            };
            self.process = Some((pid, name, product, full));
        }
        let (_, executable, product, full_path) = self.process.as_ref().unwrap();
        let (sig_valid, signer) = if catalog::windows(executable, product).is_some() {
            crate::signature::check(full_path)
        } else {
            (false, String::new())
        };
        let issue = if executable.is_empty() {
            "activity.unavailable"
        } else if (privacy::protected(executable)
            && !matches!(
                executable.to_ascii_lowercase().as_str(),
                "chrome.exe" | "msedge.exe" | "firefox.exe"
            ))
            || executable.eq_ignore_ascii_case(excluded)
            || catalog::windows(executable, product)
                .is_some_and(|name| self.consent.excluded.contains(name))
        {
            "activity.excluded"
        } else {
            ""
        };
        (
            Sample {
                apps: true,
                web: true,
                executable: executable.clone(),
                product: product.clone(),
                team: signer,
                sig_valid,
                blocked: !issue.is_empty(),
                idle: idle_ms(),
                excluded: self.consent.excluded.iter().cloned().collect(),
                ..Default::default()
            },
            issue,
        )
    }
}
impl App {
    pub fn update_ai_consent(&mut self, value: Consent) -> Result<(), String> {
        let project = self
            .project()
            .ok_or(crate::lang::t("请先选择项目。", "Select a project."))?;
        let saved = value.save(project);
        // A failed preference write must not leave revoked access active.
        if let Err(e) = saved {
            self.finish_ai();
            self.pause(crate::lang::t(
                "排除设置保存失败，记录已暂停。",
                "Could not save exclusions. Recording paused.",
            ));
            return Err(translated_format!(
                "无法保存授权，已停止本次识别。{e}",
                "Could not save permissions. Detection stopped. {e}"
            ));
        }
        self.ai.consent = value;
        self.ai.process = None;
        self.ai.last = None;
        self.ai.failed = false;
        if self.running && !self.paused {
            self.event("scope.changed", &self.scope_flags());
        }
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
    pub fn sample_ai(&mut self) {
        if self.paused || !self.running || self.ai.failed || self.session.is_none() {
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
        let (current, issue) = self.ai.sample(&self.privacy.exclude, Some(&self.targets));
        if issue != self.foreground_issue {
            self.foreground_issue = issue;
            self.event(
                if issue.is_empty() {
                    "activity.resumed"
                } else {
                    issue
                },
                "",
            );
        }
        let name = if issue.is_empty()
            && !privacy::protected(&current.executable)
            && current.idle < essay_history::tracking::IDLE
        {
            current
                .executable
                .trim_end_matches(".exe")
                .chars()
                .take(128)
                .collect::<String>()
        } else {
            String::new()
        };
        if name != self.front_app {
            self.front_app = name.clone();
            if !name.is_empty() {
                self.event("activity.app", &name);
            }
        }
        if self.ai.tracker.is_none() {
            let (Some(p), Some(session)) = (self.project(), &self.session) else {
                return;
            };
            self.ai.tracker = Some(Tracker::new(p.dir(), session.clone()));
        }
        let reply = self.ai.tracker.as_mut().unwrap().update(current);
        self.refresh_workspace |= reply.changed;
        if !reply.error.is_empty() {
            self.ai.failed = true;
            self.event("ai.failed", "");
            self.finish_ai();
            self.pause(crate::lang::t("工具记录中断", "Tool detection interrupted"));
            self.fail(reply.error);
        } else {
            self.redraw |= self.ai.feedback.tool != reply.tool
                || self.ai.feedback.web != reply.web
                || self.ai.feedback.issue != reply.issue
                || self.ai.feedback.elapsed / 1000 != reply.elapsed / 1000;
            self.ai.feedback = reply;
        }
    }
    pub fn resume_ai(&mut self) {
        self.ai.failed = false;
        self.sample_ai();
    }
}
