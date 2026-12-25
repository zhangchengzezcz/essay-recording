//! Product identities used by both desktop observers and the optional extension.
//! A document/window title or an arbitrary substring is never an identity.
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub struct Catalog {
    pub revision: String,
    pub reviewed: String,
    pub exclude: Vec<String>,
    pub tools: Vec<Tool>,
}
#[derive(Debug, Deserialize)]
pub struct Tool {
    pub name: String,
    pub site: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub mac: Vec<[String; 3]>,
    #[serde(default)]
    pub windows: Vec<String>,
    #[serde(default)]
    pub web: Vec<String>,
    #[serde(default)]
    pub windows_signers: Vec<String>,
    #[serde(default)]
    pub cli: String,
    #[serde(default)]
    pub support: Support,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub verified_at: String,
}
#[derive(Debug, Default, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Support {
    pub mac: String,
    pub windows: String,
    pub web: String,
    pub cli: String,
}
impl Tool {
    pub fn effective_support(&self) -> Support {
        let mut s = self.support.clone();
        if s.mac.is_empty() {
            s.mac = if self.mac.iter().any(|m| !m[2].is_empty()) { "verified" } else if self.mac.is_empty() { "unsupported" } else { "unverified" }.into();
        }
        if s.windows.is_empty() {
            s.windows = if self.windows.is_empty() { "unsupported" } else if self.windows_signers.is_empty() { "unverified" } else { "verified" }.into();
        }
        if s.web.is_empty() {
            s.web = if self.web.is_empty() { "unsupported" } else { "verified" }.into();
        }
        if s.cli.is_empty() {
            s.cli = if self.cli.is_empty() { "none".into() } else { self.cli.clone() };
        }
        s
    }
}

pub static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../Tools.json")).expect("invalid tool catalog")
});

pub fn mac(bundle: &str, executable: &str, team: &str) -> Option<&'static str> {
    CATALOG
        .tools
        .iter()
        .find(|t| {
            t.mac.iter().any(|[id, exe, signer]| {
                bundle.eq_ignore_ascii_case(id)
                    && executable.eq_ignore_ascii_case(exe)
                    && (signer.is_empty() || signer == team)
            })
        })
        .map(|t| t.name.as_str())
}

pub fn windows(executable: &str, product: &str) -> Option<&'static str> {
    let file = executable.rsplit(['\\', '/']).next()?;
    let stem = file.get(..file.len().checked_sub(4)?)?;
    if !file.get(stem.len()..)?.eq_ignore_ascii_case(".exe") {
        return None;
    }
    CATALOG
        .tools
        .iter()
        .find(|tool| {
            tool.windows.iter().any(|n| n.eq_ignore_ascii_case(stem))
                && (product.is_empty()
                    || tool.windows.iter().any(|n| n.eq_ignore_ascii_case(product))
                    || tool.name.eq_ignore_ascii_case(product))
        })
        .map(|t| t.name.as_str())
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopClass {
    Verified(&'static str),
    Pending(&'static str, &'static str),
    None,
}

/// Classification uses verified signature chains only. A known candidate with
/// an unverified/mismatched signer is never returned as Verified.
pub fn mac_classify(bundle: &str, executable: &str, team: &str, sig_valid: bool) -> DesktopClass {
    let mut pending = None;
    for t in &CATALOG.tools {
        for entry in &t.mac {
            let [id, exe, signer] = entry;
            if id.eq_ignore_ascii_case(bundle) && exe.eq_ignore_ascii_case(executable) {
                if !sig_valid {
                    pending.get_or_insert(DesktopClass::Pending(t.name.as_str(), "signature_invalid"));
                } else if signer.is_empty() {
                    pending.get_or_insert(DesktopClass::Pending(t.name.as_str(), "publisher_unconfigured"));
                } else if !team.is_empty() && signer.eq_ignore_ascii_case(team) {
                    return DesktopClass::Verified(t.name.as_str());
                } else {
                    pending.get_or_insert(DesktopClass::Pending(t.name.as_str(), "publisher_mismatch"));
                }
            }
        }
    }
    pending.unwrap_or(DesktopClass::None)
}

pub fn windows_classify(executable: &str, product: &str, sig_valid: bool, signer: &str) -> DesktopClass {
    let Some(name) = windows(executable, product) else {
        return DesktopClass::None;
    };
    let tool = CATALOG.tools.iter().find(|t| t.name == name).unwrap();
    if tool.windows_signers.is_empty() {
        return DesktopClass::Pending(tool.name.as_str(), "publisher_unconfigured");
    }
    if !sig_valid {
        return DesktopClass::Pending(tool.name.as_str(), "signature_invalid");
    }
    if !signer.is_empty()
        && tool.windows_signers.iter().any(|s| s.trim().eq_ignore_ascii_case(signer.trim()))
    {
        DesktopClass::Verified(tool.name.as_str())
    } else {
        DesktopClass::Pending(tool.name.as_str(), "publisher_mismatch")
    }
}

pub fn is_management_or_host(name: &str) -> bool {
    // Non-AI configuration/management wrappers and generic shells must never be rules.
    let n = name.to_ascii_lowercase();
    matches!(
        n.as_str(),
        "cc switch" | "cc-switch" | "cockpit tools" | "cockpit-tools" | "code.exe"
            | "cmd.exe" | "powershell.exe" | "pwsh.exe" | "node.exe" | "python.exe"
            | "windowsterminal.exe" | "wt.exe" | "wscript.exe"
    )
}

pub fn known(name: &str, source: &str) -> bool {
    CATALOG.tools.iter().any(|t| {
        t.name == name
            && match source {
                "desktop" => !t.mac.is_empty() || !t.windows.is_empty(),
                "web" => !t.web.is_empty(),
                _ => false,
            }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_product_not_process_substring() {
        assert_eq!(
            mac("com.openai.codex", "ChatGPT", "2DC432GLL2"),
            Some("ChatGPT")
        );
        assert_eq!(
            mac("com.openai.codex", "Codex", "2DC432GLL2"),
            Some("Codex")
        );
        assert_eq!(mac("com.openai.codex", "ChatGPT", "different"), None);
        assert_eq!(
            mac("com.google.antigravity", "Antigravity", "EQHXZ8M8AV"),
            Some("Antigravity")
        );
        assert_eq!(
            mac("com.todesktop.230313mzl4w4u92", "Cursor", ""),
            Some("Cursor")
        );
        assert_eq!(windows("Cursor.exe", "Cursor"), Some("Cursor"));
        assert_eq!(
            windows("AntiGravity.EXE", "Antigravity"),
            Some("Antigravity")
        );
        for name in [
            "Cursor-helper.exe",
            "cmd.exe",
            "Code.exe",
            "Muse.exe",
            "Excel.exe",
            "ChatGPT.txt",
            "Codex.pdf.exe",
        ] {
            assert_eq!(windows(name, ""), None);
        }
        assert_eq!(windows("cursor.exe", "Cursor Mouse Settings"), None);
        for forbidden in ["CC Switch.exe", "cc-switch.exe", "Cockpit Tools.exe", "cockpit-tools.exe"] {
            assert!(is_management_or_host(forbidden) || windows(forbidden, forbidden) != Some("CC Switch"));
            assert_eq!(windows(forbidden, ""), None);
        }
        assert_eq!(
            mac_classify("com.openai.codex", "ChatGPT", "2DC432GLL2", true),
            DesktopClass::Verified("ChatGPT")
        );
        assert!(matches!(
            mac_classify("com.openai.codex", "ChatGPT", "ATTACKER", true),
            DesktopClass::Pending("ChatGPT", "publisher_mismatch")
        ));
        assert!(matches!(
            mac_classify("com.openai.codex", "ChatGPT", "2DC432GLL2", false),
            DesktopClass::Pending("ChatGPT", "signature_invalid")
        ));
        assert_eq!(
            mac_classify("com.todesktop.230313mzl4w4u92", "Cursor", "ANY", true),
            DesktopClass::Pending("Cursor", "publisher_unconfigured")
        );
        for t in &CATALOG.tools {
            assert!(!is_management_or_host(&t.name), "management/host tool in catalog: {}", t.name);
            assert!(!t.windows.iter().any(|w| is_management_or_host(w)));
        }
        assert_eq!(
            windows_classify("QoderWork CN.exe", "QoderWork CN", true, "Alibaba Cloud Computing Co., Ltd."),
            DesktopClass::Verified("QoderWork CN")
        );
        assert!(matches!(
            windows_classify("QoderWork CN.exe", "QoderWork CN", true, "Fake Publisher"),
            DesktopClass::Pending("QoderWork CN", "publisher_mismatch")
        ));
        assert!(matches!(
            windows_classify("QoderWork CN.exe", "QoderWork CN", false, "Alibaba Cloud Computing Co., Ltd."),
            DesktopClass::Pending("QoderWork CN", "signature_invalid")
        ));
        assert!(matches!(
            windows_classify("Kimi.exe", "Kimi", true, "Any"),
            DesktopClass::Pending("Kimi", "publisher_unconfigured")
        ));
        assert_eq!(windows_classify("chrome.exe", "Google Chrome", true, "Google LLC"), DesktopClass::None);
        let mut names = std::collections::HashSet::new();
        for t in &CATALOG.tools {
            assert!(names.insert(&t.name));
        }
    }

    #[test]
    fn expanded_catalog_covers_verified_and_pending_candidates() {
        assert_eq!(
            mac_classify("ai.kimi.cu", "kimi-cu", "2J9472RW75", true),
            DesktopClass::Verified("KimiCU")
        );
        assert!(matches!(
            windows_classify("LM Studio.exe", "LM Studio", true, "Unknown"),
            DesktopClass::Pending("LM Studio", "publisher_unconfigured")
        ));
        assert!(is_management_or_host("Code.exe"));
        assert!(is_management_or_host("Cockpit Tools"));
        for cli in ["Claude Code", "Codex CLI", "Qwen Code", "Gemini CLI", "OpenCode", "Aider"] {
            let t = CATALOG.tools.iter().find(|t| t.name == cli).expect(cli);
            assert_eq!(t.cli, "unconfirmable", "{cli}");
            assert!(t.windows.is_empty() && t.mac.is_empty(), "{cli} must not match processes");
        }
    }
}
