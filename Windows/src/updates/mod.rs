//! One in-process update job at a time. WinHTTP and package verification run
//! off the UI thread. Only an explicit click can start the installer.
mod manifest;
mod network;
#[cfg(test)]
mod tests;
use crate::*;
use manifest::Manifest;
use std::{
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Show,
    ToggleChecks,
    ToggleDownloads,
    Download,
    Later,
    Hide,
    Cancel,
    Install,
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Current,
    Available,
    Downloading,
    Ready,
    Failed,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Preferences {
    pub automatic: bool,
    pub downloads: bool,
    pub last: i64,
    snoozed: String,
    until: i64,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            automatic: true,
            downloads: false,
            last: 0,
            snoozed: String::new(),
            until: 0,
        }
    }
}

fn directory() -> PathBuf {
    root().with_file_name("Updates")
}

impl Preferences {
    fn load() -> Self {
        fs::read(directory().join("preferences.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }
    fn save(&self) -> Result<(), String> {
        let persist = || -> std::io::Result<()> {
            let dir = directory();
            fs::create_dir_all(&dir)?;
            let tmp = dir.join(format!("settings-{}.tmp", std::process::id()));
            fs::write(&tmp, serde_json::to_vec(self)?)?;
            fs::rename(tmp, dir.join("preferences.json"))
        };
        persist().map_err(|_| {
            crate::lang::t(
                "无法保存更新设置，请检查可用空间和目录权限。",
                "Could not save update settings. Check storage and permissions.",
            )
            .into()
        })
    }
}

#[derive(Default)]
struct Schedule {
    last: Option<Instant>,
    failures: u32,
    connectivity: Option<(Instant, bool)>,
}
impl Schedule {
    fn due(&self, now: Instant, foreground: bool, restored: bool) -> bool {
        let interval = if restored || (foreground && self.failures == 0) {
            60
        } else {
            300 << self.failures.min(4)
        };
        self.last
            .is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_secs(interval))
    }
    fn restored(&mut self, now: Instant) -> bool {
        if self
            .connectivity
            .is_some_and(|(at, _)| now.saturating_duration_since(at) < Duration::from_secs(15))
        {
            return false;
        }
        let before = self.connectivity;
        let online = network::online().unwrap_or(true);
        self.connectivity = Some((now, online));
        online && before.is_some_and(|(_, state)| !state)
    }
}

enum ResultItem {
    Feed(Manifest),
    Installer(PathBuf),
}
struct Job {
    cancel: Arc<AtomicBool>,
    received: Arc<AtomicUsize>,
    work: JoinHandle<Result<ResultItem, String>>,
}

#[derive(Default)]
pub struct Manager {
    pub preferences: Preferences,
    pub phase: Phase,
    pub progress: usize,
    pub issue: String,
    pub banner: bool,
    manifest: Option<Manifest>,
    schedule: Schedule,
    job: Option<Job>,
    file: Option<PathBuf>,
    manual: bool,
    notify: bool,
}

fn save_download(folder: &Path, info: &Manifest, bytes: &[u8]) -> Result<PathBuf, String> {
    info.validate(bytes)?;
    let save = || -> std::io::Result<PathBuf> {
        fs::create_dir_all(folder)?;
        let scratch = folder.join(format!("download-{}-{}.tmp", std::process::id(), stamp()));
        let output = folder.join(info.filename());
        let mut handle = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&scratch)?;
        let result = (|| {
            handle.write_all(bytes)?;
            handle.sync_all()?;
            drop(handle);
            fs::rename(&scratch, &output)
        })();
        if result.is_err() {
            let _ = fs::remove_file(scratch);
        }
        result.map(|_| output)
    };
    save().map_err(|_| {
        crate::lang::t(
            "无法保存安装包，请检查可用空间。",
            "Could not save installer. Check available space.",
        )
        .into()
    })
}

// Hold a read-only file handle that denies replacement through verification
// and CreateProcess. Re-check the persisted bytes even after a valid download.
fn verified_file(file: &Path, info: &Manifest) -> Result<fs::File, String> {
    let missing = crate::lang::t(
        "安装包已移动或无法读取，请重新下载。",
        "Installer moved or unreadable. Download it again.",
    );
    let handle = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(file)
        .map_err(|_| missing)?;
    let mut bytes = Vec::with_capacity(info.size);
    (&handle)
        .take(info.size as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| missing)?;
    info.validate(&bytes)?;
    Ok(handle)
}

impl Manager {
    pub fn load() -> Self {
        let prefs = Preferences::load();
        // Only remove our own completed, obsolete installer names.
        if let Ok(items) = fs::read_dir(directory()) {
            for entry in items.flatten() {
                let name = entry.file_name();
                let Some(v) = name
                    .to_str()
                    .and_then(|n| n.strip_prefix("essay-recording-"))
                    .and_then(|n| n.strip_suffix("-Windows-x64-Setup.exe"))
                else {
                    continue;
                };
                if manifest::obsolete(v) && entry.file_type().is_ok_and(|t| t.is_file()) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        Self {
            preferences: prefs,
            ..Self::default()
        }
    }
    pub fn active(&self) -> bool {
        matches!(
            self.phase,
            Phase::Available | Phase::Downloading | Phase::Ready
        )
    }
    pub fn title(&self) -> String {
        let version = self
            .manifest
            .as_ref()
            .map(|f| f.version.as_str())
            .unwrap_or("");
        match self.phase {
            Phase::Idle => crate::lang::t("软件更新", "Software Update").into(),
            Phase::Checking => crate::lang::t("正在检查更新…", "Checking for updates…").into(),
            Phase::Current => crate::lang::t("已是最新版本", "You’re up to date").into(),
            Phase::Available => {
                translated_format!("发现新版本 {version}", "Version {version} available")
            }
            Phase::Downloading => translated_format!(
                "正在下载版本 {version} · {}%",
                "Downloading {version} · {}%",
                self.progress
            ),
            Phase::Ready => translated_format!("版本 {version} 已就绪", "Version {version} ready"),
            Phase::Failed => crate::lang::t("更新失败", "Unable to update").into(),
        }
    }
    pub fn notes(&self) -> &str {
        self.manifest
            .as_ref()
            .map(|info| info.notes.as_str())
            .unwrap_or("")
    }
    fn spawn(
        &mut self,
        phase: Phase,
        work: impl FnOnce(&AtomicBool, &AtomicUsize) -> Result<ResultItem, String> + Send + 'static,
    ) {
        let cancel = Arc::new(AtomicBool::new(false));
        let received = Arc::new(AtomicUsize::new(0));
        let (stop, progress) = (cancel.clone(), received.clone());
        self.phase = phase;
        self.progress = 0;
        self.issue.clear();
        self.job = Some(Job {
            cancel,
            received,
            work: std::thread::spawn(move || work(&stop, &progress)),
        });
    }
    fn check(&mut self, manual: bool) {
        self.manual = manual;
        if self.job.is_some() || self.active() {
            return;
        }
        self.schedule.last = Some(Instant::now());
        self.manifest = None;
        self.spawn(Phase::Checking, |stop, progress| {
            let data = network::get(manifest::FEED, manifest::MAX_FEED, stop, progress)?;
            Manifest::read(&data).map(ResultItem::Feed)
        });
    }
    fn download(&mut self) {
        if self.phase != Phase::Available {
            return;
        }
        let Some(info) = self.manifest.clone() else {
            return;
        };
        let folder = directory();
        self.spawn(Phase::Downloading, move |stop, progress| {
            let path = folder.join(info.filename());
            if path.is_file() && verified_file(&path, &info).is_ok() {
                return Ok(ResultItem::Installer(path));
            }
            let bytes = network::get(&info.path(), info.size, stop, progress)?;
            if stop.load(Ordering::Relaxed) {
                return Err(crate::lang::t("下载已取消", "Download canceled").into());
            }
            save_download(&folder, &info, &bytes).map(ResultItem::Installer)
        });
    }
    fn received(&mut self, data: ResultItem, current: &str) -> Result<(), String> {
        self.schedule.failures = 0;
        match data {
            ResultItem::Feed(info) => {
                self.preferences.last = Local::now().timestamp();
                let _ = self.preferences.save();
                if !info.newer(current)? {
                    self.phase = Phase::Current;
                    return Ok(());
                }
                if !self.manual
                    && (!self.preferences.automatic
                        || (self.preferences.snoozed == info.version
                            && self.preferences.until > self.preferences.last))
                {
                    self.phase = Phase::Idle;
                    return Ok(());
                }
                self.phase = Phase::Available;
                self.manifest = Some(info);
                self.notify = true;
                if self.preferences.automatic && self.preferences.downloads {
                    self.download();
                }
            }
            ResultItem::Installer(file) => {
                self.file = Some(file);
                self.phase = Phase::Ready;
                self.notify = true;
            }
        }
        Ok(())
    }
    fn poll(&mut self, foreground: bool, wake: bool) -> bool {
        if let Some(job) = &self.job {
            if !job.work.is_finished() {
                if let Some(info) = &self.manifest {
                    let percent = job.received.load(Ordering::Relaxed) * 100 / info.size;
                    if self.progress != percent {
                        self.progress = percent;
                        return true;
                    }
                }
                return false;
            }
            let job = self.job.take().unwrap();
            let show_error = self.manual || self.phase == Phase::Downloading;
            let result = job
                .work
                .join()
                .unwrap_or_else(|_| {
                    Err(crate::lang::t("更新任务已中断。", "Update interrupted.").into())
                })
                .and_then(|r| self.received(r, appearance::VERSION));
            if let Err(reason) = result {
                self.schedule.failures = (self.schedule.failures + 1).min(4);
                self.phase = Phase::Failed;
                self.issue = reason;
                self.notify = show_error;
            }
            return true;
        }
        if self.preferences.automatic && !self.active() {
            let now = Instant::now();
            let restored = wake || self.schedule.restored(now);
            if self.schedule.due(now, foreground, restored) {
                self.check(false);
                return true;
            }
        }
        false
    }
    fn defer(&mut self, tomorrow: bool) -> Result<(), String> {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        self.phase = Phase::Idle;
        self.notify = false;
        self.banner = false;
        if let Some(path) = self.file.take() {
            let _ = fs::remove_file(path);
        }
        if let Some(info) = self.manifest.take().filter(|_| tomorrow) {
            self.preferences.snoozed = info.version;
            self.preferences.until = Local::now().timestamp() + 86400;
            self.preferences.save()?;
        }
        Ok(())
    }
    fn install(&self) -> Result<(), String> {
        let (Some(info), Some(path)) = (&self.manifest, &self.file) else {
            return Err(crate::lang::t("请重新检查更新。", "Check for updates again.").into());
        };
        if self.phase != Phase::Ready
            || !info.newer(appearance::VERSION)?
            || *path != directory().join(info.filename())
        {
            return Err(crate::lang::t("安装包版本不匹配。", "Installer version mismatch.").into());
        }
        let _verified = verified_file(path, info)?;
        std::process::Command::new(path)
            .current_dir(directory())
            .spawn()
            .map_err(|_| {
                crate::lang::t(
                    "未能启动安装程序。请重试或从 GitHub 下载。",
                    "Could not start setup. Try again or download from GitHub.",
                )
            })?;
        Ok(())
    }
}

impl App {
    fn show_update(&mut self) {
        self.updates.banner = false;
        self.updates.notify = false;
        if self.panel() != Some(Panel::Update) {
            self.focus = None;
            // Do not reset the editor or report scroll offsets.
            self.panels.push(Panel::Update);
        }
        self.changed();
    }

    pub fn poll_updates(&mut self, hwnd: HWND, foreground: bool, wake: bool, interacting: bool) {
        if !self.gate.ready() {
            return;
        }
        if self.updates.poll(foreground, wake) {
            self.changed();
        }
        if self.updates.notify {
            self.updates.notify = false;
            self.updates.banner = true;
            if unsafe { GetForegroundWindow() } != hwnd {
                unsafe {
                    FlashWindowEx(&FLASHWINFO {
                        cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                        hwnd,
                        dwFlags: FLASHW_TRAY,
                        uCount: 3,
                        dwTimeout: 0,
                    });
                }
            }
            self.changed();
        }
        if self.updates.banner
            && self.error.is_empty()
            && !interacting
            && (self.panel() == Some(Panel::Update)
                || (self.panel().is_none() && !self.busy() && self.focus.is_none()))
        {
            self.show_update();
        }
    }

    pub fn can_install_update(&self) -> bool {
        !self.locked()
            && !self.paused
            && self.panels.iter().all(|p| match p {
                Panel::Update => true,
                Panel::Profile => {
                    self.field(Field::Author) == self.author.name
                        && !self.form.new_photo
                        && self.form.author.symbol == self.author.symbol
                        && self.form.author.has_picture == self.author.has_picture
                }
                _ => false,
            })
    }

    pub fn update_command(&mut self, hwnd: HWND, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::Show => {
                self.updates.check(true);
                self.show_update();
            }
            Command::ToggleChecks | Command::ToggleDownloads => {
                let mut prefs = self.updates.preferences.clone();
                if cmd == Command::ToggleChecks {
                    prefs.automatic = !prefs.automatic;
                } else if prefs.automatic {
                    prefs.downloads = !prefs.downloads;
                }
                prefs.save()?;
                self.updates.preferences = prefs;
                if !self.updates.preferences.automatic {
                    if !self.updates.manual && self.updates.phase != Phase::Ready {
                        self.updates.defer(false)?;
                    }
                } else if cmd == Command::ToggleChecks {
                    self.updates.check(false);
                } else if self.updates.preferences.downloads {
                    if self.updates.phase == Phase::Available {
                        self.updates.download();
                        self.show_update();
                    }
                } else if self.updates.phase == Phase::Downloading && !self.updates.manual {
                    self.updates.defer(false)?;
                }
            }
            Command::Download => {
                self.updates.manual = true;
                self.updates.download();
            }
            Command::Hide => {
                if self.panel() == Some(Panel::Update) {
                    self.close_panel();
                }
            }
            Command::Later | Command::Cancel => {
                self.updates.defer(true)?;
                if self.panel() == Some(Panel::Update) {
                    self.close_panel();
                }
            }
            Command::Install => {
                if !self.can_install_update() {
                    return Err(crate::lang::t(
                        "请先结束记录，等待保存或导出完成，并关闭编辑窗口。",
                        "Stop recording, finish saving or exporting and close any editors.",
                    )
                    .into());
                }
                if let Err(error) = self.updates.install() {
                    self.updates.phase = Phase::Failed;
                    self.updates.issue = error;
                } else {
                    unsafe {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                }
            }
        }
        Ok(())
    }
}
