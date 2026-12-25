//! First-run gate. Do not open project databases, enumerate windows, start
//! watchers or check for updates until all three receipts are current.
use crate::lang::{t, Language};
use crate::*;
use essay_history::agreements as policy;
use std::os::windows::fs::MetadataExt;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Cold,
    Review(usize),
    Restricted,
    Permissions,
    Manage,
    Revoke,
    Ready,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Language(Language),
    Agree(usize),
    Decline,
    Review,
    Enter,
    Quit,
    Backup,
    Manage,
    Return,
    Delete(usize),
    ForgetAuthor,
    Revoke,
    Browser,
    SetupBrowser(crate::browser_gate::BrowserKind),
    SetupAllBrowsers,
    OpenExtensionFolder,
    CloseBrowserSetup,
    Refresh,
    Read(usize),
}

#[derive(Default)]
pub struct Gate {
    pub stage: Stage,
    pub language: Language,
    pub projects: Vec<(String, PathBuf)>,
    pub profile: bool,
    pub status: String,
    pub backup: Option<JoinHandle<bool>>,
    pub reading: Option<usize>,
    pub browser_setup: bool,
    pub browser_msg: String,
}
fn receipts() -> PathBuf {
    root().with_file_name("Agreements")
}
fn declined() -> PathBuf {
    receipts().join("declined")
}
fn profile() -> PathBuf {
    root().with_file_name("Profile").join("profile.json")
}
fn safe(path: &Path, dir: bool) -> bool {
    path.symlink_metadata().is_ok_and(|m| {
        m.file_attributes() & 0x400 == 0 && if dir { m.is_dir() } else { m.is_file() }
    })
}
pub fn docs() -> &'static [policy::Policy; 3] {
    policy::documents(lang::english())
}
pub fn accepted(i: usize) -> Option<String> {
    policy::accepted_at(&receipts(), &docs()[i])
}
fn profile_bytes() -> anyhow::Result<Vec<u8>> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut data = serde_json::Map::new();
    for (key, path) in [
        ("profile.json", profile()),
        ("Portrait.png", appearance::avatar()),
    ] {
        if path.try_exists()? {
            anyhow::ensure!(
                safe(path.parent().unwrap(), true) && safe(&path, false),
                "Invalid profile"
            );
            data.insert(key.into(), STANDARD.encode(fs::read(path)?).into());
        }
    }
    Ok(if data.is_empty() {
        vec![]
    } else {
        serde_json::to_vec(&data)?
    })
}
fn recycle(hwnd: HWND, path: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::*;
    let fail = t(
        "无法移到回收站，请检查访问权限。",
        "Could not move this item to the Recycle Bin. Check access.",
    );
    let mut src = wide(path.to_str().ok_or(fail)?);
    src.push(0);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.hwnd = hwnd;
    op.wFunc = FO_DELETE;
    op.pFrom = src.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_WANTNUKEWARNING) as u16;
    if unsafe { SHFileOperationW(&mut op) } != 0 || op.fAnyOperationsAborted != 0 {
        return Err(fail.into());
    }
    Ok(())
}
fn confirm(hwnd: HWND, label: &str) -> bool {
    unsafe {
        MessageBoxW(
            hwnd,
            wide(label).as_ptr(),
            wide("essay recording").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}
impl Gate {
    pub fn ready(&self) -> bool {
        self.stage == Stage::Ready
    }
    pub fn data(&self) -> bool {
        self.profile || !self.projects.is_empty()
    }
    fn inspect(&mut self) {
        self.projects.clear();
        self.profile = safe(&profile(), false) || safe(&appearance::avatar(), false);
        if !safe(&root(), true) {
            return;
        }
        if let Ok(dir) = fs::read_dir(root()) {
            for entry in dir.flatten() {
                let path = entry.path();
                if !safe(&path, true) || !safe(&path.join("project.json"), false) {
                    continue;
                }
                let name = Project::load(&path)
                    .map(|p| p.title)
                    .unwrap_or_else(|_| entry.file_name().to_string_lossy().into_owned());
                self.projects.push((name, path));
            }
        }
        self.projects.sort();
    }
}

impl App {
    pub fn init(&mut self) {
        if self.gate.stage != Stage::Cold {
            return;
        }
        self.gate.language = Language::load();
        if let Some(index) = policy::missing(&receipts()) {
            self.gate.stage = if declined().is_file() {
                self.gate.inspect();
                Stage::Restricted
            } else {
                Stage::Review(index)
            };
        } else {
            self.enter_workspace()
        }
    }
    fn enter_workspace(&mut self) {
        if self.gate.ready() || policy::missing(&receipts()).is_some() {
            return;
        }
        self.gate.projects.clear();
        self.gate.stage = Stage::Ready;
        self.open_projects();
        self.updates = updates::Manager::load();
    }
    pub fn poll_backup(&mut self) {
        if self.gate.backup.as_ref().is_some_and(|h| h.is_finished()) {
            let ok = self.gate.backup.take().unwrap().join().unwrap_or(false);
            self.gate.status=if ok {t("本机备份已保存。","Local backup saved.")}else{t("备份未完成。请在项目目录外选择新文件名，并检查可用空间。","Backup failed. Choose a new name outside project storage and check available space.")}.into();
            self.changed();
        }
    }
    pub fn agreement(&mut self, hwnd: HWND, cmd: Command) -> Result<(), String> {
        use Command::*;
        use Stage::{Permissions, Ready, Restricted};
        if self.gate.backup.is_some() {
            return Ok(());
        }
        let err = t(
            "无法保存，请检查可用空间和权限。",
            "Could not save. Check storage and permissions.",
        );
        let stage = self.gate.stage;
        self.gate.status.clear();
        self.scroll_to(Zone::Main, 0.);
        match cmd {
            Language(value) => {
                value.save().map_err(|_| err)?;
                self.gate.language = value;
                self.error.clear();
                self.notice.clear();
                if self.gate.ready() {
                    self.timeline_rows();
                }
            }
            Agree(i) if stage == Stage::Review(i) && i < 3 => {
                let doc = &docs()[i];
                policy::accept(&receipts(), doc.id, &doc.revision).map_err(|_| err)?;
                self.gate.stage = if let Some(next) = policy::missing(&receipts()) {
                    Stage::Review(next)
                } else {
                    let _ = fs::remove_file(declined());
                    Permissions
                };
            }
            Decline if matches!(stage, Stage::Review(_)) => {
                self.gate.stage = Restricted;
                self.gate.inspect();
                fs::create_dir_all(receipts())
                    .and_then(|_| fs::write(declined(), b"1"))
                    .map_err(|_| err)?;
            }
            Quit if !self.gate.ready() => {
                if !hwnd.is_null() {
                    unsafe {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                }
            }
            Review if stage == Restricted => {
                self.gate.stage = policy::missing(&receipts())
                    .map(Stage::Review)
                    .unwrap_or(Permissions);
            }
            Enter if stage == Permissions => {
                let blockers = self.browser_gate_blockers();
                if blockers.is_empty() {
                    self.enter_workspace();
                } else {
                    self.gate.status = translated_format!(
                        "为防止漏记浏览器 AI 使用，所有已安装浏览器扩展就绪后才能继续。未就绪：{}。请点「浏览器扩展检测与配置」完成设置后刷新。",
                        "All installed browser extensions must be ready before continuing. Not ready: {}. Use Browser extension setup below, then Refresh.",
                        blockers.join(", ")
                    );
                }
            }
            Manage if stage == Restricted => self.gate.stage = Stage::Manage,
            Revoke if stage == Restricted => self.gate.stage = Stage::Revoke,
            Return if matches!(stage, Stage::Manage | Stage::Revoke) => {
                self.gate.stage = Restricted
            }
            Backup if stage == Restricted && self.gate.data() => {
                let Some(path) = shell::one(hwnd, shell::PickFile::Save("Essay Recording.zip"))?
                else {
                    return Ok(());
                };
                let dir = root();
                let payload = profile_bytes().map_err(|_| err)?;
                self.gate.backup = Some(std::thread::spawn(move || {
                    policy::export_data(&dir, Path::new(&path), &payload).is_ok()
                }));
            }
            Delete(i) if stage == Stage::Manage => {
                let Some((name, path)) = self.gate.projects.get(i) else {
                    return Ok(());
                };
                if !safe(&root(), true)
                    || !safe(path, true)
                    || path.parent() != Some(&root())
                    || !safe(&path.join("project.json"), false)
                {
                    return Err(err.into());
                }
                let managed = path.join("Managed");
                if managed.try_exists().map_err(|_| err)?
                    && (!safe(&managed, true)
                        || fs::read_dir(managed).map_err(|_| err)?.next().is_some())
                {
                    return Err(t(
                        "请先移出托管文档，再删除项目。",
                        "Move managed documents out of this project before deleting it.",
                    )
                    .into());
                }
                if confirm(hwnd,&format!("{}\n\n{name}", t("将此本地项目移到回收站？关联原件会保留。","Move this local project to the Recycle Bin? Linked originals will stay in place."))){
                    recycle(hwnd,path)?;
                    self.gate.inspect();
                }
            }
            ForgetAuthor if stage == Stage::Manage && self.gate.profile => {
                if confirm(
                    hwnd,
                    t(
                        "移除本机署名和头像？",
                        "Remove the local byline and picture?",
                    ),
                ) {
                    for file in [profile(), appearance::avatar()] {
                        if safe(file.parent().unwrap(), true) && safe(&file, false) {
                            recycle(hwnd, &file)?;
                        }
                    }
                    self.gate.inspect();
                }
            }
            Browser if matches!(stage, Stage::Revoke | Permissions | Ready) => {
                self.gate.browser_setup = true;
                self.gate.browser_msg.clear();
            }
            CloseBrowserSetup => {
                self.gate.browser_setup = false;
            }
            SetupBrowser(kind) => {
                self.gate.browser_msg = crate::browser_gate::setup(hwnd, Some(kind))
                    .unwrap_or_else(|e| e);
            }
            SetupAllBrowsers => {
                self.gate.browser_msg = crate::browser_gate::setup(hwnd, None)
                    .unwrap_or_else(|e| e);
            }
            OpenExtensionFolder => {
                crate::browser_gate::open_extension_root()?;
            }
            Refresh => self.changed(),
            Read(i) if stage == Ready && self.panel() == Some(Panel::Profile) => {
                self.gate.reading = (i < 3).then_some(i);
                self.scroll_to(Zone::Modal, 0.);
            }
            _ => {}
        }
        self.changed();
        Ok(())
    }
}
