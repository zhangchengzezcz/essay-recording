//! Short-lived local mailbox between a browser's native messaging process and
//! the foreground observer. No URLs, tab IDs, account or project identifiers.
use crate::catalog;
use anyhow::{ensure, Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const CHROMIUM: &str = "chrome-extension://lhllfjcgpjegnlfckembmlnaedcgpdco/";
pub const FIREFOX: &str = "activity@essay-recording.local";
pub const TTL: u64 = 3200;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn folder() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    #[cfg(not(windows))]
    let base = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support");
    Some(base.join("essay recording").join("Browser"))
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() > 2048 {
        return None;
    }
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
fn write<T: Serialize>(dir: &Path, name: &str, value: &T) -> Result<()> {
    if !dir.exists() {
        let mut b = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        b.recursive(true).create(dir)?;
    }
    ensure!(dir.symlink_metadata()?.is_dir(), "无法使用浏览器连接目录");
    let tmp = dir.join(format!(".{name}-{}-{}", std::process::id(), now()));
    let mut opt = fs::OpenOptions::new();
    opt.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opt.mode(0o600);
    }
    let mut file = opt.open(&tmp)?;
    let result = (|| -> Result<()> {
        file.write_all(&serde_json::to_vec(value)?)?;
        drop(file);
        fs::rename(&tmp, dir.join(name))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
struct Gate {
    browser: String,
    token: String,
    at: u64,
}
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Pulse {
    pub browser: String,
    pub token: String,
    pub tool: String,
    // Changes on a tab switch. This is a local sequence number, not a tab ID.
    pub epoch: u64,
    pub at: u64,
    pub state: String,
    pub granted: u32,
    pub total: u32,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Presence {
    pub browser: String,
    pub at: u64,
    pub granted: u32,
    pub total: u32,
}


pub fn presence(dir: &Path, now_at: u64) -> Option<Presence> {
    read::<Presence>(&dir.join("presence.json")).filter(|p| {
        matches!(p.browser.as_str(), "chrome" | "edge" | "firefox" | "safari")
            && p.at <= now_at + 200
            && now_at.saturating_sub(p.at) <= 5000
            && p.total <= 2000
            && (p.total == 0 || p.granted <= p.total)
    })
}

/// # Safety
/// `dir` is a live NUL-terminated UTF-8 path. Result released via essay_history_free.
#[no_mangle]
pub unsafe extern "C" fn essay_browser_presence(
    dir: *const std::ffi::c_char,
) -> *mut std::ffi::c_char {
    if dir.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(path) = std::ffi::CStr::from_ptr(dir).to_str() else {
        return std::ptr::null_mut();
    };
    let Some(value) = presence(Path::new(path), now()) else {
        return std::ptr::null_mut();
    };
    serde_json::to_string(&value)
        .ok()
        .and_then(|s| std::ffi::CString::new(s).ok())
        .map_or(std::ptr::null_mut(), std::ffi::CString::into_raw)
}

#[derive(Default)]
pub struct Link {
    gate: Gate,
    directory: Option<PathBuf>,
}
static SAFARI: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// # Safety
/// The app supplies a NUL-terminated path obtained from the signed app group.
#[no_mangle]
pub unsafe extern "C" fn essay_safari_group(path: *const std::ffi::c_char) {
    if let Ok(value) = std::ffi::CStr::from_ptr(path).to_str() {
        if Path::new(value).is_absolute() {
            let _ = SAFARI.set(PathBuf::from(value));
        }
    }
}

/// # Safety
/// Both arguments must be live UTF-8 C strings for this call. The extension
/// must release the result with essay_history_free.
#[no_mangle]
pub unsafe extern "C" fn essay_safari_reply(
    path: *const std::ffi::c_char,
    input: *const std::ffi::c_char,
) -> *mut std::ffi::c_char {
    let payload = std::ffi::CStr::from_ptr(input).to_bytes();
    let response = (|| -> Option<Reply> {
        if payload.len() > 2048 {
            return None;
        }
        let d = Path::new(std::ffi::CStr::from_ptr(path).to_str().ok()?);
        receive(d, serde_json::from_slice(payload).ok()?, &["safari"], now()).ok()
    })()
    .unwrap_or_default();
    std::ffi::CString::new(serde_json::to_vec(&response).unwrap())
        .unwrap()
        .into_raw()
}

impl Link {
    fn gate_directory(&self) -> Option<PathBuf> {
        self.directory.clone().or_else(|| {
            if self.gate.browser == "safari" {
                SAFARI.get().cloned()
            } else {
                folder()
            }
        })
    }
    pub fn with_directory(dir: PathBuf) -> Self {
        Self {
            directory: Some(dir),
            gate: Gate::default(),
        }
    }
    pub fn update(&mut self, browser: &str, at: u64) -> Result<Option<Pulse>> {
        if browser.is_empty() {
            self.off();
            return Ok(None);
        }
        ensure!(
            matches!(browser, "chrome" | "edge" | "firefox" | "safari"),
            "不支持此浏览器"
        );
        if self.gate.browser != browser || self.gate.at.abs_diff(at) > TTL {
            self.off();
            self.gate = Gate {
                browser: browser.into(),
                token: format!(
                    "{:x}-{:x}",
                    std::process::id(),
                    SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
                ),
                at: 0,
            };
        }
        let dir = self.gate_directory().context("无法找到浏览器连接目录")?;
        if self.gate.at == 0 || self.gate.at.abs_diff(at) >= 850 {
            self.gate.at = at;
            write(&dir, "active.json", &self.gate)?;
        }
        Ok(read::<Pulse>(&dir.join("pulse.json")).filter(|p| {
            p.browser == browser
                && p.token == self.gate.token
                && at.abs_diff(p.at) <= TTL
                && p.at <= at + 100
                && valid(p)
        }))
    }
    pub fn off(&mut self) {
        if self.gate.browser.is_empty() {
            return;
        }
        if let Some(dir) = self.gate_directory() {
            let gate = dir.join("active.json");
            if read::<Gate>(&gate).is_some_and(|g| g.token == self.gate.token) {
                let _ = fs::remove_file(gate);
                let _ = fs::remove_file(dir.join("pulse.json"));
            }
        }
        self.gate = Gate::default();
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        self.off();
    }
}
fn valid(p: &Pulse) -> bool {
    let tool_ok = match p.state.as_str() {
        "match" => catalog::known(&p.tool, "web"),
        "other" | "outside" | "permission" | "unverified" | "unavailable" | "inactive"
        | "poll" => p.tool.is_empty(),
        _ => false,
    };
    tool_ok && p.total <= 2000 && (p.total == 0 || p.granted <= p.total)
}

#[derive(Serialize, Deserialize, Default)]
pub struct Reply {
    pub enabled: bool,
    pub token: String,
}

/// The gate is created only for a current, authorized foreground browser.
/// A browser cannot keep it open itself. A stale answer must never revive it.
fn now_at_saturating(at: u64, old: &Presence) -> bool {
    at >= old.at && at - old.at < 1500
}

pub fn receive(dir: &Path, mut p: Pulse, allowed: &[&str], at: u64) -> Result<Reply> {
    ensure!(
        allowed.contains(&p.browser.as_str()) && valid(&p),
        "识别消息无效"
    );
    if p.state == "poll" {
        let fresh = read::<Presence>(&dir.join("presence.json"))
            .is_some_and(|old| now_at_saturating(at, &old));
        if !fresh {
            let _ = write(dir, "presence.json", &Presence {
                browser: p.browser.clone(), at, granted: p.granted, total: p.total,
            });
        }
    }
    let Some(gate) = read::<Gate>(&dir.join("active.json"))
        .filter(|v| v.browser == p.browser && v.at.abs_diff(at) <= TTL && !v.token.is_empty())
    else {
        return Ok(Reply::default());
    };
    if p.state != "poll" {
        if p.token != gate.token {
            return Ok(Reply::default());
        }
        p.at = at;
        write(dir, "pulse.json", &p)?;
    }
    Ok(Reply {
        enabled: true,
        token: gate.token,
    })
}

pub fn serve(
    input: &mut impl Read,
    output: &mut impl Write,
    dir: &Path,
    allowed: &[&str],
) -> Result<()> {
    loop {
        let mut length = [0; 4];
        if let Err(e) = input.read_exact(&mut length) {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                return Ok(());
            }
            return Err(e.into());
        }
        let size = u32::from_le_bytes(length);
        ensure!((1..=2048).contains(&size), "无效消息");
        let mut data = vec![0; size as usize];
        input.read_exact(&mut data)?;
        let response = receive(dir, serde_json::from_slice(&data)?, allowed, now())?;
        let bytes = serde_json::to_vec(&response)?;
        output.write_all(&(bytes.len() as u32).to_le_bytes())?;
        output.write_all(&bytes)?;
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_gate_expiry_and_minimal_messages() {
        let root =
            std::env::temp_dir().join(format!("essay-gate-{}-{}", std::process::id(), now()));
        let mut link = Link::with_directory(root.clone());
        let at = now();
        let mut p = Pulse {
            browser: "chrome".into(),
            state: "poll".into(),
            ..Default::default()
        };
        assert!(!receive(&root, p.clone(), &["chrome"], at).unwrap().enabled);
        let seen = presence(&root, at + 10).expect("poll heartbeat visible before recording");
        assert_eq!(seen.at, at);
        assert!(link.update("chrome", at).unwrap().is_none());
        assert!(receive(&root, p.clone(), &["firefox"], at).is_err());
        p.token = receive(&root, p.clone(), &["chrome"], at).unwrap().token;
        p.state = "match".into();
        p.tool = "ChatGPT".into();
        receive(&root, p.clone(), &["chrome"], at).unwrap();
        assert_eq!(
            link.update("chrome", at + 10).unwrap().unwrap().tool,
            "ChatGPT"
        );
        assert!(
            !receive(&root, p.clone(), &["chrome"], at + TTL + 1)
                .unwrap()
                .enabled
        );
        assert!(link.update("chrome", at + TTL + 1).unwrap().is_none());
        assert!(
            !receive(&root, p.clone(), &["chrome"], at + TTL + 2)
                .unwrap()
                .enabled
        );
        assert!(
            serde_json::from_str::<Pulse>(r#"{"state":"other","url":"private query"}"#).is_err()
        );
        link.off();
        assert!(!root.join("pulse.json").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
