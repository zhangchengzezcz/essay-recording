//! Build all browser packages from the exact same rules compiled into the app.
use anyhow::Result;
use essay_history::{browser::FIREFOX, catalog::CATALOG};
use serde_json::json;
use std::{collections::BTreeSet, env, fs, path::PathBuf};
fn main() -> Result<()> {
    let output = PathBuf::from(env::args_os().nth(1).expect("browser output path"));
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../Browser");
    let key = fs::read_to_string(source.join("chromium.key.txt"))?;
    let mut routes = Vec::new();
    let mut origins = BTreeSet::new();
    for tool in &CATALOG.tools {
        for rule in &tool.web {
            let route = rule.trim_end_matches('/').to_ascii_lowercase();
            let host = route.split('/').next().unwrap();
            assert!(!host.contains('*') && !host.contains(':') && host.contains('.'));
            origins.insert(format!("https://{host}/*"));
            routes.push((route, tool.name.clone()));
        }
    }
    routes.sort_by_key(|r| std::cmp::Reverse(r.0.len()));
    for browser in ["chromium", "firefox", "safari"] {
        let root = output.join(browser);
        fs::create_dir_all(&root)?;
        for item in ["background.js", "match.js", "popup.js", "popup.html"] {
            fs::copy(source.join("extension").join(item), root.join(item))?;
        }
        fs::copy(
            source.join("../build/IconTools/Previews/EssayRecording-64.png"),
            root.join("app.png"),
        )?;
        let catalog = json!({"browser":browser,"revision":CATALOG.revision,"exclude":CATALOG.exclude,"routes":routes});
        fs::write(
            root.join("catalog.js"),
            format!("const rules = {catalog};\n"),
        )?;
        let mut manifest = json!({
            "manifest_version":3,
            "name":"essay recording",
            "version":"1.3.6",
            "icons":{"64":"app.png"},
            "description":"Match permitted AI tool sites locally for a writing project.",
            "permissions":["alarms","nativeMessaging"],
            "optional_host_permissions":origins,
            "action":{"default_popup":"popup.html"},
            "incognito":"not_allowed"
        });
        if browser == "chromium" {
            manifest["background"] = json!({"service_worker":"background.js"});
            manifest["key"] = json!(key.trim());
        } else {
            manifest["background"] =
                json!({"scripts":["catalog.js","match.js","background.js"],"persistent":false});
            if browser == "safari" {
                manifest.as_object_mut().unwrap().remove("incognito");
                manifest["background"]
                    .as_object_mut()
                    .unwrap()
                    .remove("persistent");
            }
            if browser == "firefox" {
                manifest["browser_specific_settings"] = json!({"gecko":{"id":FIREFOX,"strict_min_version":"140.0",
                    "data_collection_permissions":{"required":["none"]}}});
            }
        }
        fs::write(
            root.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
    }
    fs::copy(source.join("README.md"), output.join("README.md"))?;
    Ok(())
}
