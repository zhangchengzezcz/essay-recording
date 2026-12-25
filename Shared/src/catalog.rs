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

pub fn windows(executable: &str, _product: &str) -> Option<&'static str> {
    let file = executable.rsplit(['\\', '/']).next()?;
    let stem = file.get(..file.len().checked_sub(4)?)?;
    if !file.get(stem.len()..)?.eq_ignore_ascii_case(".exe") {
        return None;
    }
    CATALOG
        .tools
        .iter()
        .find(|tool| {
            // Candidate matching uses exact executable stem; localization of
            // ProductName/FileDescription must not hide a known AI app. Official
            // confirmation still requires Authenticode CN match in classify.
            tool.windows.iter().any(|n| n.eq_ignore_ascii_case(stem))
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
    let file = executable.rsplit(['\\', '/']).next().unwrap_or(executable);
    if is_management_or_host(file) {
        return DesktopClass::None;
    }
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
            | "windowsterminal.exe" | "wt.exe" | "wscript.exe" | "ollama.exe"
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
        assert_eq!(windows("cursor.exe", "Cursor Mouse Settings"), Some("Cursor"));
        assert!(matches!(windows_classify("Cursor.exe", "Cursor Mouse Settings", true, "Evil Corp"), DesktopClass::Pending(_, _)));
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
        assert_eq!(
            windows_classify("Kimi.exe", "Kimi", true, "北京月之暗面科技有限公司"),
            DesktopClass::Verified("Kimi")
        );
        assert!(matches!(
            windows_classify("Kimi.exe", "Kimi", true, "Any"),
            DesktopClass::Pending("Kimi", "publisher_mismatch")
        ));
        assert!(matches!(
            windows_classify("Kimi.exe", "Kimi", false, "北京月之暗面科技有限公司"),
            DesktopClass::Pending("Kimi", "signature_invalid")
        ));
        assert_eq!(windows_classify("chrome.exe", "Google Chrome", true, "Google LLC"), DesktopClass::None);
        let mut names = std::collections::HashSet::new();
        let mut exe_stems = std::collections::HashSet::new();
        let mut mac_pairs = std::collections::HashMap::new();
        for t in &CATALOG.tools {
            assert!(names.insert(&t.name));
            for w in &t.windows {
                assert!(
                    exe_stems.insert(w.to_ascii_lowercase()),
                    "windows executable stem shared by multiple tools: {w}"
                );
                assert!(
                    !is_management_or_host(&format!("{w}.exe")),
                    "management/host executable in windows rules: {w}"
                );
            }
            for entry in &t.mac {
                assert!(entry[0].contains('.'), "bundle id must look like a reverse-DNS id: {}", entry[0]);
                if let Some(other) = mac_pairs.insert(
                    (entry[0].to_ascii_lowercase(), entry[1].to_ascii_lowercase()),
                    &t.name,
                ) {
                    assert_eq!(other, &t.name, "mac bundle+executable pair mapped to multiple tools");
                }
            }
        }
    }

    #[test]
    fn classify_rejects_host_runtimes_even_if_catalog_candidate_matches() {
        for (exe, signer) in [
            ("node.exe", "OpenJS Foundation"),
            ("powershell.exe", "Microsoft Corporation"),
            ("Code.exe", "Microsoft Corporation"),
            ("cmd.exe", "Microsoft Corporation"),
            ("ollama.exe", "Ollama Inc."),
        ] {
            assert_eq!(
                windows_classify(exe, exe, true, signer),
                DesktopClass::None,
                "{exe} must never be AI desktop evidence"
            );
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
        assert!(is_management_or_host("ollama.exe"));
        for cli in [
            "Claude Code", "Codex CLI", "Qwen Code", "Gemini CLI", "OpenCode", "Aider",
            "Kimi CLI", "Qoder CLI", "Pi", "Oh My Pi", "Crush", "Grok Build CLI", "GitHub Copilot",
        ] {
            let t = CATALOG.tools.iter().find(|t| t.name == cli).expect(cli);
            assert_eq!(t.cli, "unconfirmable", "{cli}");
            assert_eq!(t.support.cli, "unconfirmable", "{cli} support.cli");
            assert!(t.windows.is_empty() && t.mac.is_empty(), "{cli} must not match processes");
            assert_eq!(t.effective_support().cli, "unconfirmable", "{cli}");
            assert!(!known(cli, "desktop"), "{cli} must not be desktop-known");
        }
    }

    #[test]
    fn shared_electron_host_and_regional_merges_require_exact_bundle_and_signer() {
        // Tencent desktop family shares CFBundleExecutable=Electron and Team ID FN2V63AD2J;
        // they must be separated strictly by Bundle ID.
        assert_eq!(
            mac_classify("com.tencent.workbuddy.mac", "Electron", "FN2V63AD2J", true),
            DesktopClass::Verified("WorkBuddy")
        );
        assert_eq!(
            mac_classify("com.workbuddy.workbuddy-ai", "Electron", "FN2V63AD2J", true),
            DesktopClass::Verified("WorkBuddy")
        );
        assert_eq!(
            mac_classify("com.tencent.codebuddy", "Electron", "FN2V63AD2J", true),
            DesktopClass::Verified("CodeBuddy")
        );
        assert_eq!(
            mac_classify("com.tencent.codebuddycn", "Electron", "FN2V63AD2J", true),
            DesktopClass::Verified("CodeBuddy CN")
        );
        // Same Team ID but unknown/non-catalog bundle id must not match any tool.
        assert_eq!(
            mac_classify("com.tencent.qqbrowser", "Electron", "FN2V63AD2J", true),
            DesktopClass::None
        );
        assert_eq!(
            mac_classify("com.tencent.codebuddy", "CodeBuddy", "FN2V63AD2J", true),
            DesktopClass::None
        );
        assert_eq!(
            mac_classify("com.tencent.codebuddy", "Electron", "ATTACKER", true),
            DesktopClass::Pending("CodeBuddy", "publisher_mismatch")
        );
        assert_eq!(
            mac_classify("com.tencent.codebuddy", "Electron", "FN2V63AD2J", false),
            DesktopClass::Pending("CodeBuddy", "signature_invalid")
        );
    }

    #[test]
    fn multi_signer_regional_stems_and_unsigned_repacked_variants() {
        // Trae family: multiple official CNs across global/CN/SOLO identities.
        assert_eq!(
            windows_classify("TRAE SOLO CN.exe", "TRAE SOLO CN", true, "北京引力弹弓科技有限公司"),
            DesktopClass::Verified("Trae")
        );
        assert_eq!(
            windows_classify("trae solo cn.EXE", "任意本地化名称", true, "北京引力弹弓科技有限公司"),
            DesktopClass::Verified("Trae")
        );
        assert_eq!(
            windows_classify("Trae CN.exe", "Trae CN", true, "北京春田知韵科技有限公司"),
            DesktopClass::Verified("Trae")
        );
        assert_eq!(
            windows_classify("Trae CN.exe", "Trae CN", true, "SPRING (SG) PTE. LTD"),
            DesktopClass::Verified("Trae")
        );
        assert_eq!(
            windows_classify("TraeWork CN.exe", "TraeWork CN", true, "北京引力弹弓科技有限公司"),
            DesktopClass::None
        );
        assert_eq!(
            windows_classify("TRAE SOLO CN.exe", "TraeWork CN", true, "Evil Corp"),
            DesktopClass::Pending("Trae", "publisher_mismatch")
        );
        assert_eq!(
            windows_classify("TRAE SOLO CN.exe", "TraeWork CN", false, "北京引力弹弓科技有限公司"),
            DesktopClass::Pending("Trae", "signature_invalid")
        );
        // Cursor desktop renamed Grok Build: executable stem and Anysphere signer remain Cursor.
        assert_eq!(
            windows_classify("Cursor.exe", "Grok Build", true, "Anysphere, Inc."),
            DesktopClass::Verified("Cursor")
        );
        assert_eq!(
            windows_classify("Grok Build.exe", "Grok Build", true, "Anysphere, Inc."),
            DesktopClass::None
        );
        // CodeBuddy CN verified on Windows, CodeBuddy candidate stem still Pending until signer pinned.
        assert_eq!(
            windows_classify("CodeBuddy CN.exe", "CodeBuddy CN", true, "Tencent Technology (Shenzhen) Company Limited"),
            DesktopClass::Verified("CodeBuddy CN")
        );
        assert_eq!(
            windows_classify("CodeBuddy.exe", "CodeBuddy", true, "Tencent Technology (Shenzhen) Company Limited"),
            DesktopClass::Pending("CodeBuddy", "publisher_unconfigured")
        );
        // Management tools never appear as verified AI regardless of signer.
        assert_eq!(
            windows_classify("CC Switch.exe", "CC Switch", true, "Someone"),
            DesktopClass::None
        );
        assert_eq!(
            windows_classify("Cockpit Tools.exe", "Cockpit Tools", true, "Someone"),
            DesktopClass::None
        );
        // Devin cloud web entry is distinct from local Windsurf IDE rules.
        assert!(known("Devin", "web"));
        assert!(!known("Devin", "desktop"));
        assert!(known("CodeBuddy", "desktop"));
    }
}
