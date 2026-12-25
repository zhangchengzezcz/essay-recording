//! Per-browser installation, native-helper registration, heartbeat and site
//! permission checks for Windows. Matches the macOS anti-bypass policy: every
//! installed browser must be ready before entering recording or starting it.
use crate::{lang::t, shell, App};
use essay_history::browser;
use std::path::PathBuf;
use std::process::Command;

const HOST_MANIFEST: &str = "com.zhangchengze.essayrecording.activity.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Edge,
    Firefox,
}

impl BrowserKind {
    pub const ALL: [BrowserKind; 3] = [Self::Chrome, Self::Edge, Self::Firefox];

    pub fn id(self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Firefox => "firefox",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Firefox => "Firefox",
        }
    }
    fn rel_exe(self) -> &'static str {
        match self {
            Self::Chrome => r"Google\Chrome\Application\chrome.exe",
            Self::Edge => r"Microsoft\Edge\Application\msedge.exe",
            Self::Firefox => r"Mozilla Firefox\firefox.exe",
        }
    }
    fn extension_url(self) -> &'static str {
        match self {
            Self::Chrome => "chrome://extensions",
            Self::Edge => "edge://extensions",
            Self::Firefox => "about:debugging#/runtime/this-firefox",
        }
    }
    /// Folder under %LOCALAPPDATA%\essay recording\Extension.
    pub fn extension_sub(self) -> &'static str {
        match self {
            Self::Chrome => "chromium",
            Self::Edge => "edge",
            Self::Firefox => "firefox",
        }
    }
}

pub fn browser_exe(kind: BrowserKind) -> Option<PathBuf> {
    let rel = kind.rel_exe();
    let roots = [
        std::env::var_os("ProgramFiles"),
        std::env::var_os("ProgramFiles(x86)"),
        std::env::var_os("LOCALAPPDATA"),
    ];
    for root in roots.into_iter().flatten() {
        let p = PathBuf::from(root).join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn installed(kind: BrowserKind) -> bool {
    browser_exe(kind).is_some()
}

pub fn stable_root() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| browser::folder().and_then(|p| p.parent().map(PathBuf::from)))?;
    Some(base.join("essay recording").join("Extension"))
}

pub fn stable_extension_dir(kind: BrowserKind) -> Option<PathBuf> {
    Some(stable_root()?.join(kind.extension_sub()))
}

fn manifest_registered(kind: BrowserKind) -> bool {
    browser::folder()
        .map(|d| d.join(kind.id()).join(HOST_MANIFEST).is_file())
        .unwrap_or(false)
}

#[derive(Debug, Clone)]
pub struct Item {
    pub kind: BrowserKind,
    pub installed: bool,
    pub registered: bool,
    pub connected: bool,
    pub granted: u32,
    pub total: u32,
}

impl Item {
    pub fn ready(&self) -> bool {
        !self.installed
            || (self.registered && self.connected && self.total > 0 && self.granted >= self.total)
    }

    pub fn status_text(&self) -> String {
        if !self.installed {
            return t("未安装（不纳入门槛检查）", "Not installed (not required)").to_owned();
        }
        if !self.registered {
            return t(
                "本机助手未注册 · 点下方连接按钮注册",
                "Local helper not registered — click Connect",
            )
            .to_owned();
        }
        if !self.connected {
            return t(
                "未检测到扩展心跳 · 请在扩展页加载/启用扩展",
                "No extension heartbeat — load or enable the extension",
            )
            .to_owned();
        }
        if self.total == 0 || self.granted < self.total {
            return translated_format!(
                "网站权限未授齐（{}/{}）· 点扩展图标一键授权",
                "Site permissions incomplete ({}/{}) — use Allow all in popup",
                self.granted,
                self.total
            );
        }
        translated_format!(
            "已就绪 · 已连接，权限已授齐（{}/{}）",
            "Ready · connected, all sites granted ({}/{})",
            self.granted,
            self.total
        )
    }
}

pub fn blockers(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .filter(|i| i.installed && !i.ready())
        .map(|i| i.kind.label().to_string())
        .collect()
}

pub fn probe() -> Vec<Item> {
    let now = browser::now();
    BrowserKind::ALL
        .into_iter()
        .map(|kind| {
            let p = browser::folder().and_then(|dir| browser::presence_for(&dir, kind.id(), now));
            Item {
                kind,
                installed: installed(kind),
                registered: manifest_registered(kind),
                connected: p.is_some(),
                granted: p.as_ref().map_or(0, |v| v.granted),
                total: p.as_ref().map_or(0, |v| v.total),
            }
        })
        .collect()
}

fn open_extensions_page(kind: BrowserKind) {
    if let Some(exe) = browser_exe(kind) {
        let _ = Command::new(exe).arg(kind.extension_url()).spawn();
    }
}

/// Register native messaging helper for the chosen browser(s), sync stable
/// extension folders, open each browser's extension management page and reveal
/// the exact unpacked extension folder to load in Explorer.
pub fn setup(_hwnd: windows_sys::Win32::Foundation::HWND, only: Option<BrowserKind>) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let helper = exe.with_file_name("essay-web-host.exe");
    if !helper.is_file() {
        return Err(t(
            "找不到 essay-web-host.exe。请通过安装包完整安装后再试。",
            "essay-web-host.exe is missing. Reinstall with the full installer.",
        )
        .into());
    }
    let targets: Vec<BrowserKind> = match only {
        Some(k) => vec![k],
        None => {
            let found: Vec<BrowserKind> = BrowserKind::ALL.into_iter().filter(|k| installed(*k)).collect();
            if found.is_empty() { vec![BrowserKind::Chrome] } else { found }
        }
    };
    let mut lines = Vec::new();
    let mut failures = Vec::new();
    for kind in targets {
        let output = Command::new(&helper)
            .args(["--connect", kind.id()])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match output {
            Ok(out) if out.status.success() => {
                if let Some(dir) = stable_extension_dir(kind) {
                    open_extensions_page(kind);
                    if dir.is_dir() {
                        let _ = shell::folder(&dir, true);
                    }
                    lines.push(format!(
                        "{}: {}",
                        kind.label(),
                        dir.display()
                    ));
                }
            }
            Ok(out) => {
                let detail = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                failures.push(format!("{} ({detail})", kind.label()));
            }
            Err(e) => failures.push(format!("{} ({e})", kind.label())),
        }
    }
    if lines.is_empty() {
        return Err(translated_format!(
            "原生助手注册失败：{}。请确认软件安装位置可访问。",
            "Native helper registration failed: {}. Check the app install location.",
            failures.join(", ")
        ));
    }
    let summary = translated_format!(
        "已完成本机助手注册并打开扩展页。请在「开发者模式」下点「加载已解压的扩展程序」选择下列对应文件夹（不要直接拖文件夹进页面）：\n{}\n然后点击扩展图标 →「一键授权全部目录内 AI 网站」，回来点「刷新」。",
        "Registered local helper and opened extension pages. Enable Developer mode and use Load unpacked (do not drag the folder) on the matching folders below:\n{}\nThen click the extension icon and Allow all catalogued AI sites, then click Refresh.",
        lines.join("\n")
    );
    if !failures.is_empty() {
        Ok(format!("{summary}\n\n{}", failures.join(", ")))
    } else {
        Ok(summary)
    }
}

pub fn open_extension_root() -> Result<(), String> {
    let root = stable_root().ok_or_else(|| {
        t("找不到本机扩展目录。", "Extension folder unavailable.").to_owned()
    })?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    shell::folder(&root, false)
}

impl App {
    pub fn browser_gate_blockers(&self) -> Vec<String> {
        if cfg!(test) && !self.browser_gate_test_enforce {
            return Vec::new();
        }
        blockers(&probe())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_gate_matrix_covers_uninstalled_partial_and_disconnected() {
        let base = Item {
            kind: BrowserKind::Chrome,
            installed: true,
            registered: true,
            connected: true,
            granted: 68,
            total: 68,
        };
        assert!(base.ready());
        assert!(Item { installed: false, connected: false, granted: 0, ..base.clone() }.ready());
        assert!(!Item { connected: false, ..base.clone() }.ready());
        assert!(!Item { registered: false, ..base.clone() }.ready());
        assert!(!Item { granted: 40, ..base.clone() }.ready());
        assert!(!Item { granted: 0, total: 0, ..base.clone() }.ready());
        let items = [
            Item { kind: BrowserKind::Edge, ..base.clone() },
            Item { kind: BrowserKind::Firefox, installed: false, connected: false, ..base.clone() },
            Item { granted: 10, ..base },
        ];
        assert_eq!(blockers(&items), vec!["Chrome".to_string()]);
    }

    #[test]
    fn gate_enforcement_flag_controls_blockers() {
        let mut app = App::default();
        assert!(app.browser_gate_blockers().is_empty());
        app.browser_gate_test_enforce = true;
        assert_eq!(app.browser_gate_blockers(), blockers(&probe()));
    }

    #[test]
    fn browser_paths_and_manifest_constant_match_native_host() {
        assert_eq!(BrowserKind::Edge.extension_sub(), "edge");
        assert_eq!(BrowserKind::Chrome.extension_sub(), "chromium");
        assert!(HOST_MANIFEST.ends_with(".json"));
    }
}
