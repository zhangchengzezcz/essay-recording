//! Browser-launched, local-only native messaging process. No URLs, network,
//! window scanning, or project access. Explicit setup is a separate command.
use anyhow::{bail, ensure, Context, Result};
use essay_history::browser::{self, CHROMIUM, FIREFOX};
use serde_json::{json, Value};
use std::{env, fs, io, path::PathBuf};

const HOST: &str = "com.zhangchengze.essayrecording.activity";

fn origin(args: &[String]) -> Result<&'static [&'static str]> {
    match args {
        [origin, ..] if origin == CHROMIUM => Ok(&["chrome", "edge"]),
        [path, id, ..]
            if id == FIREFOX
                && std::path::Path::new(path)
                    .file_name()
                    .is_some_and(|s| s == format!("{HOST}.json").as_str()) =>
        {
            Ok(&["firefox"])
        }
        _ => bail!("Unsupported extension"),
    }
}

#[cfg(not(windows))]
fn location(name: &str) -> Result<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").context("Home unavailable")?);
    Ok(home.join("Library/Application Support").join(match name {
        "chrome" => "Google/Chrome/NativeMessagingHosts",
        "edge" => "Microsoft Edge/NativeMessagingHosts",
        "firefox" => "Mozilla/NativeMessagingHosts",
        _ => bail!("Unknown browser"),
    }))
}

#[cfg(windows)]
fn location(name: &str) -> Result<PathBuf> {
    Ok(browser::folder()
        .context("App data unavailable")?
        .join(name))
}

#[cfg(windows)]
fn register(name: &str, path: &std::path::Path, enable: bool) -> Result<()> {
    use std::process::Command;
    let vendor = match name {
        "chrome" => r"Google\Chrome",
        "edge" => r"Microsoft\Edge",
        "firefox" => "Mozilla",
        _ => bail!("Unknown browser"),
    };
    let key = format!(r"HKCU\Software\{vendor}\NativeMessagingHosts\{HOST}");
    let command = PathBuf::from(env::var_os("SystemRoot").context("SystemRoot unavailable")?)
        .join(r"System32\reg.exe");
    let mut reg = Command::new(&command);
    if enable {
        reg.args(["add", &key, "/ve", "/t", "REG_SZ", "/d"])
            .arg(path)
            .arg("/f");
    } else {
        reg.args(["delete", &key, "/ve", "/f"]);
    }
    ensure!(
        reg.status()?.success(),
        "Unable to update the browser registration"
    );
    Ok(())
}

fn configure(name: &str, enable: bool) -> Result<()> {
    ensure!(
        matches!(name, "chrome" | "edge" | "firefox"),
        "Choose a supported browser"
    );
    let dir = location(name)?;
    let path = dir.join(format!("{HOST}.json"));
    let exe = env::current_exe()?;
    let mut descriptor = json!({"name":HOST,"description":"essay recording local activity","path":exe,"type":"stdio"});
    if name == "firefox" {
        descriptor["allowed_extensions"] = json!([FIREFOX]);
    } else {
        descriptor["allowed_origins"] = json!([CHROMIUM]);
    }
    if path.try_exists()? {
        ensure!(
            path.symlink_metadata()?.is_file(),
            "Invalid registration file"
        );
        let current: Value = serde_json::from_slice(&fs::read(&path)?)?;
        ensure!(
            current["name"] == HOST && current["description"] == descriptor["description"],
            "Another installation owns this file"
        );
        if !enable {
            #[cfg(windows)]
            register(name, &path, false)?;
            fs::remove_file(path)?;
            return Ok(());
        }
    } else if !enable {
        return Ok(());
    }
    fs::create_dir_all(&dir)?;
    fs::write(&path, serde_json::to_vec_pretty(&descriptor)?)?;
    #[cfg(windows)]
    register(name, &path, true)?;
    Ok(())
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if let [action, name] = args.as_slice() {
        if matches!(action.as_str(), "--connect" | "--disconnect") {
            return configure(name, action == "--connect");
        }
    }
    let allowed = origin(&args)?;
    browser::serve(
        &mut io::stdin().lock(),
        &mut io::stdout().lock(),
        &browser::folder().context("Application Support unavailable")?,
        allowed,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unregistered_extensions() {
        assert!(origin(&[]).is_err());
        assert!(origin(&[format!("{CHROMIUM}fake")]).is_err());
        assert!(origin(&["other.json".into(), FIREFOX.into()]).is_err());
        assert_eq!(
            origin(&[format!("{HOST}.json"), FIREFOX.into()]).unwrap(),
            ["firefox"]
        );
        assert_eq!(origin(&[CHROMIUM.into()]).unwrap(), ["chrome", "edge"]);
    }
}
