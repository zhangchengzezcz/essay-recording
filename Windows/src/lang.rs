//! The display language is independent of the local profile and policy revisions.
//! Only pass source strings here. Never translate filenames, author text or evidence.
use crate::{fs, root};

#[derive(Copy, Clone, Default, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Language {
    #[default]
    System,
    Chinese,
    English,
}

#[cfg(not(test))]
static ENGLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
thread_local!(static ENGLISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

pub fn english() -> bool {
    #[cfg(not(test))]
    {
        ENGLISH.load(std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(test)]
    {
        ENGLISH.with(|e| e.get())
    }
}
pub fn t(zh: &'static str, en: &'static str) -> &'static str {
    if english() {
        en
    } else {
        zh
    }
}
impl Language {
    fn path() -> std::path::PathBuf {
        root().with_file_name("display-language")
    }
    pub fn load() -> Self {
        let v = match fs::read_to_string(Self::path()).as_deref() {
            Ok("en") => Self::English,
            Ok("zh-Hans") => Self::Chinese,
            _ => Self::System,
        };
        v.apply();
        v
    }
    pub fn resolve(self, ui: u16) -> bool {
        match self {
            Self::System => ui & 0x03ff != 0x04,
            Self::English => true,
            Self::Chinese => false,
        }
    }
    pub fn apply(self) {
        let en = self.resolve(unsafe { GetUserDefaultUILanguage() });
        #[cfg(not(test))]
        ENGLISH.store(en, std::sync::atomic::Ordering::Relaxed);
        #[cfg(test)]
        ENGLISH.with(|e| e.set(en));
    }
    pub fn save(self) -> std::io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("tmp");
        fs::write(
            &tmp,
            match self {
                Self::System => "system",
                Self::Chinese => "zh-Hans",
                Self::English => "en",
            },
        )?;
        fs::rename(tmp, path)?;
        self.apply();
        Ok(())
    }
}

pub fn status(name: &str) -> &'static str {
    essay_history::report::description(name, english())
}
pub fn purpose(name: &str) -> &str {
    essay_history::report::purpose(name, english())
}
pub fn interval(visit: &essay_history::ai::Visit) -> String {
    essay_history::report::interval_for(visit, english())
}
pub fn web_status(code: &str) -> &'static str {
    match code {
        "ready" => t("已连接", "Connected"),
        "permission" => t("网站权限不足", "Website permission missing"),
        "unverified" => t("标签来源未核验", "Active tab unverified"),
        "no_heartbeat" => t("扩展无心跳，原因未确定", "No extension heartbeat · cause undetermined"),
        "connecting" => t("连接中", "Connecting"),
        "away" => t("等待浏览器", "Waiting for browser"),
        _ => t("等待状态", "Waiting for status"),
    }
}

pub fn duration(ms: u64) -> String {
    if !english() {
        return essay_history::report::duration(ms);
    }
    if ms < 1000 {
        return "<1 s".into();
    }
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
