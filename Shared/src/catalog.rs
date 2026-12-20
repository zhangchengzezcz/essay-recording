//! Product identities used by both desktop observers and the optional extension.
//! A document/window title or an arbitrary substring is never an identity.
use serde::Deserialize;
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
        let mut names = std::collections::HashSet::new();
        for t in &CATALOG.tools {
            assert!(names.insert(&t.name));
        }
    }
}
