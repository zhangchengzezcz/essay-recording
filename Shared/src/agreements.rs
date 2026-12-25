//! Embedded, offline bilingual documents. One receipt per independent policy
//! revision, separate from onboarding, project data and system permissions.
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{c_char, CStr, CString},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[derive(Clone, Serialize, Debug)]
pub struct Paragraph {
    pub level: u8,
    pub text: String,
    /// Native renderers use `kind` and `cells` for layout; `text` remains the
    /// canonical plain-text representation used for receipt revisions.
    pub kind: String,
    pub cells: Vec<String>,
    pub emphasis: bool,
}
#[derive(Clone, Serialize, Debug)]
pub struct Policy {
    pub id: &'static str,
    pub version: &'static str,
    pub revision: String,
    pub title: String,
    pub paragraphs: Vec<Paragraph>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub id: String,
    pub version: String,
    pub revision: String,
    pub time: String,
}
fn clean_inline(line: &str) -> String {
    line.replace("**", "")
        .replace("<https://", "https://")
        .replace("<http://", "http://")
        .trim_end_matches('>')
        .replace(">。", "。")
        .replace(">.", ".")
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| clean_inline(c.trim()))
        .collect()
}

fn separator_row(line: &str) -> bool {
    let parts = cells(line);
    !parts.is_empty()
        && parts.iter().all(|p| {
            let s = p.trim().trim_matches(':');
            !s.is_empty() && s.chars().all(|c| c == '-')
        })
}

fn paragraphs(source: &str) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut section_started = false;
    for raw in source.lines() {
        let line = raw.trim();
        if line.is_empty() || (line.starts_with('|') && separator_row(line)) {
            continue;
        }
        if line.starts_with('|') {
            let cells = cells(line);
            let header = !out.last().is_some_and(|p: &Paragraph| {
                p.kind == "table_header" || p.kind == "table_row"
            });
            out.push(Paragraph {
                level: 0,
                text: cells.join("    "),
                cells,
                kind: if header { "table_header" } else { "table_row" }.into(),
                emphasis: header,
            });
            continue;
        }
        let hashes = line.chars().take_while(|c| *c == '#').count();
        if hashes > 0 {
            section_started = true;
            out.push(Paragraph {
                level: hashes as u8,
                text: clean_inline(line.trim_start_matches('#').trim()),
                cells: vec![],
                kind: "heading".into(),
                emphasis: true,
            });
            continue;
        }
        let bold = line.starts_with("**");
        let kind = if bold {
            if line.starts_with("**Essay Recording") {
                "subtitle"
            } else {
                "notice"
            }
        } else if !section_started {
            "meta"
        } else {
            "text"
        };
        out.push(Paragraph {
            level: 0,
            text: clean_inline(line),
            cells: vec![],
            kind: kind.into(),
            emphasis: bold,
        });
    }
    out
}
fn build(id: &'static str, zh: &str, en: &str, english: bool) -> Policy {
    let mut contents = String::new();
    for variant in [zh, en] {
        for p in paragraphs(variant) {
            contents.extend(p.text.chars().filter(|c| !c.is_whitespace()));
        }
        contents.push('\0');
    }
    let mut items = paragraphs(if english { en } else { zh });
    let title = items.remove(0).text;
    Policy {
        id,
        version: "1.0",
        revision: crate::sha256(contents.as_bytes()),
        title,
        paragraphs: items,
    }
}

fn policies(english: bool) -> [Policy; 3] {
    macro_rules! doc {
        ($key:literal) => {
            build(
                $key,
                include_str!(concat!("../../docs/agreements/zh-Hans/", $key, ".md")),
                include_str!(concat!("../../docs/agreements/en/", $key, ".md")),
                english,
            )
        };
    }
    [doc!("terms"), doc!("privacy"), doc!("recording")]
}
pub fn documents(english: bool) -> &'static [Policy; 3] {
    static ZH: LazyLock<[Policy; 3]> = LazyLock::new(|| policies(false));
    static EN: LazyLock<[Policy; 3]> = LazyLock::new(|| policies(true));
    if english {
        &EN
    } else {
        &ZH
    }
}
fn path(root: &Path, policy: &Policy) -> PathBuf {
    root.join(format!("{}-{}.json", policy.id, policy.revision))
}
pub fn accepted_at(root: &Path, policy: &Policy) -> Option<String> {
    let file = path(root, policy);
    if !file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 2048)
    {
        return None;
    }
    let r: Receipt = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    (r.id == policy.id
        && r.version == policy.version
        && r.revision == policy.revision
        && chrono::DateTime::parse_from_rfc3339(&r.time).is_ok())
    .then_some(r.time)
}
pub fn missing(root: &Path) -> Option<usize> {
    documents(false)
        .iter()
        .position(|p| accepted_at(root, p).is_none())
}
pub fn accept(root: &Path, id: &str, revision: &str) -> Result<()> {
    let policy = documents(false)
        .iter()
        .find(|p| p.id == id && p.revision == revision)
        .context("Policy changed")?;
    if accepted_at(root, policy).is_some() {
        return Ok(());
    }
    fs::create_dir_all(root)?;
    ensure!(
        root.symlink_metadata()?.is_dir(),
        "Invalid receipt directory"
    );
    let receipt = Receipt {
        id: id.to_owned(),
        version: policy.version.into(),
        revision: revision.to_owned(),
        time: chrono::Utc::now().to_rfc3339(),
    };
    let dest = path(root, policy);
    let temp = root.join(format!(
        ".{id}-{}-{}",
        std::process::id(),
        crate::browser::now()
    ));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| -> Result<()> {
        file.write_all(&serde_json::to_vec(&receipt)?)?;
        file.sync_all()?;
        drop(file);
        // A corrupt receipt cannot grant access. Replace only that exact file.
        if dest.try_exists()? {
            ensure!(
                dest.symlink_metadata()?.is_file(),
                "Invalid agreement receipt"
            );
            fs::remove_file(&dest)?;
        }
        fs::rename(&temp, dest)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

/// A private device backup. Only walk the application's own projects, without
/// opening SQLite, reconciling folders or following aliases to linked originals.
pub fn export_data(projects: &Path, output: &Path, profile: &[u8]) -> Result<()> {
    use zip::{write::SimpleFileOptions, ZipWriter};
    let parent = output
        .parent()
        .context("No output folder")?
        .canonicalize()?;
    ensure!(
        !projects.exists() || !parent.starts_with(projects.canonicalize()?),
        "Choose a destination outside project storage"
    );
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut zip = ZipWriter::new(opts.open(output)?);
    let result = (|| -> Result<()> {
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let mut has_data = !profile.is_empty();
        if has_data {
            zip.start_file("Profile.json", options)?;
            zip.write_all(profile)?;
        }
        if projects.try_exists()? {
            ensure!(
                projects.symlink_metadata()?.is_dir(),
                "Invalid project storage"
            );
            for f in fs::read_dir(projects)? {
                let folder = f?.path();
                if !folder.symlink_metadata()?.is_dir()
                    || !folder
                        .join("project.json")
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file())
                {
                    continue;
                }
                for entry in walkdir::WalkDir::new(&folder)
                    .follow_links(false)
                    .follow_root_links(false)
                {
                    let entry = entry?;
                    let meta = fs::symlink_metadata(entry.path())?;
                    #[cfg(windows)]
                    {
                        use std::os::windows::fs::MetadataExt;
                        ensure!(
                            meta.file_attributes() & 0x400 == 0,
                            "Reparse point in local project"
                        );
                    }
                    ensure!(!meta.is_symlink(), "Linked file in local project");
                    if !meta.is_file() {
                        continue;
                    }
                    let name = entry
                        .path()
                        .strip_prefix(projects)?
                        .components()
                        .map(|c| {
                            let s = c.as_os_str().to_str().context("Invalid filename")?;
                            ensure!(
                                !s.contains(['/', '\\', ':']) && !matches!(s, "." | ".."),
                                "Unsafe archive path"
                            );
                            Ok(s)
                        })
                        .collect::<Result<Vec<_>>>()?
                        .join("/");
                    if name.ends_with("history.sqlite-shm") {
                        continue;
                    }
                    let mut src = fs::File::open(entry.path())?;
                    ensure!(src.metadata()?.is_file(), "Invalid backup input");
                    zip.start_file(format!("Projects/{name}"), options)?;
                    has_data = true;
                    let count = std::io::copy(&mut src, &mut zip)?;
                    ensure!(
                        count == meta.len() && src.metadata()?.modified()? == meta.modified()?,
                        "Project changed during backup"
                    );
                }
            }
        }
        ensure!(has_data, "No project data");
        zip.finish()?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(output);
    }
    result
}

/// # Safety
/// Pass valid NUL-terminated UTF-8. Release the reply via essay_history_free.
/// An empty policy ID is read-only and cannot create a receipt.
#[no_mangle]
pub unsafe extern "C" fn essay_agreements(
    root: *const c_char,
    id: *const c_char,
    revision: *const c_char,
    english: bool,
) -> *mut c_char {
    let reply = std::panic::catch_unwind(|| -> Result<String> {
        if root.is_null() || id.is_null() || revision.is_null() {
            anyhow::bail!("Invalid request");
        }
        let base = Path::new(CStr::from_ptr(root).to_str()?);
        ensure!(base.is_absolute(), "Invalid agreement directory");
        let key = CStr::from_ptr(id).to_str()?;
        if !key.is_empty() {
            accept(base, key, CStr::from_ptr(revision).to_str()?)?;
        }
        let list = documents(english)
            .iter()
            .map(|p| serde_json::json!({"document":p,"accepted":accepted_at(base,p)}))
            .collect::<Vec<_>>();
        Ok(serde_json::to_string(&list)?)
    });
    reply
        .ok()
        .and_then(Result::ok)
        .and_then(|s| CString::new(s).ok())
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// Pass valid NUL-terminated UTF-8 paths and optional JSON profile data.
#[no_mangle]
pub unsafe extern "C" fn essay_backup_local(
    projects: *const c_char,
    dest: *const c_char,
    profile: *const c_char,
) -> bool {
    std::panic::catch_unwind(|| -> Result<()> {
        ensure!(
            !projects.is_null() && !dest.is_null() && !profile.is_null(),
            "Missing backup data"
        );
        export_data(
            Path::new(CStr::from_ptr(projects).to_str()?),
            Path::new(CStr::from_ptr(dest).to_str()?),
            CStr::from_ptr(profile).to_bytes(),
        )
    })
    .is_ok_and(|res| res.is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bilingual_upgrades_have_independent_explicit_receipts() {
        let root = std::env::temp_dir().join(format!(
            "terms-{}-{}",
            std::process::id(),
            crate::browser::now()
        ));
        assert_eq!(missing(&root), Some(0));
        assert!(!root.exists());
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("welcome.version"), "1.3.3").unwrap();
        for (i, p) in documents(false).iter().enumerate() {
            let en = &documents(true)[i];
            assert_eq!(p.revision, en.revision);
            assert_eq!(
                p.paragraphs.iter().filter(|p| p.level == 2).count(),
                en.paragraphs.iter().filter(|p| p.level == 2).count()
            );
            assert!(p.paragraphs.len() > 13 && en.paragraphs.len() > 13);
            assert_eq!(missing(&root), Some(i));
            assert!(accept(&root, p.id, "unknown-revision").is_err());
            accept(&root, p.id, &p.revision).unwrap();
            let time = accepted_at(&root, en).unwrap();
            accept(&root, en.id, &en.revision).unwrap();
            assert_eq!(accepted_at(&root, p), Some(time));
        }
        assert_eq!(missing(&root), None);
        let mut next = documents(false)[1].clone();
        next.revision = "substantive-revision".into();
        assert!(accepted_at(&root, &next).is_none());
        fs::write(path(&root, &documents(true)[1]), b"damaged").unwrap();
        assert_eq!(missing(&root), Some(1));
        assert!(accepted_at(&root, &documents(false)[2]).is_some());
        assert_eq!(
            fs::read_to_string(root.join("welcome.version")).unwrap(),
            "1.3.3"
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn presentation_structure_keeps_every_word_and_formatting_does_not_change_revision() {
        for (i, zh) in documents(false).iter().enumerate() {
            let en = &documents(true)[i];
            assert_eq!(zh.revision, en.revision);
            for p in zh.paragraphs.iter().chain(en.paragraphs.iter()) {
                assert!(!p.text.contains("**"));
            }
        }
        let privacy_zh = documents(false)
            .iter()
            .find(|p| p.id == "privacy")
            .unwrap();
        let rows: Vec<_> = privacy_zh
            .paragraphs
            .iter()
            .filter(|p| p.kind == "table_row")
            .collect();
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().all(|r| r.cells.len() == 2));
        assert!(documents(false)
            .iter()
            .find(|p| p.id == "recording")
            .unwrap()
            .paragraphs
            .iter()
            .any(|p| p.kind == "notice"));

        // Formatting-only changes (extra blank lines, spaces and bold markers)
        // must keep the exact revision so users are not re-prompted.
        let variant = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/agreements/zh-Hans/privacy.md"),
        )
        .unwrap()
        .replace("\n\n", "\n\n\n")
        .replace("核心记录功能可离线使用。", "**核心记录功能可离线使用。**");
        let en_source = include_str!("../../docs/agreements/en/privacy.md");
        let reformatted = build("privacy", &variant, en_source, false);
        assert_eq!(reformatted.revision, privacy_zh.revision);
        // Substantive text changes still change the revision.
        let changed = variant.replace("核心记录功能可离线使用。", "核心记录功能离线可用。");
        assert_ne!(
            build("privacy", &changed, en_source, false).revision,
            privacy_zh.revision
        );
    }

    #[test]
    fn restricted_backup_reads_only_application_files_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!(
            "backup-{}-{}",
            std::process::id(),
            crate::browser::now()
        ));
        let dir = root.join("local/example");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("project.json"), "{}").unwrap();
        fs::write(root.join("original.txt"), "private").unwrap();
        let dest = root.join("private.zip");
        export_data(&root.join("local"), &dest, b"{}").unwrap();
        assert!(export_data(&root.join("local"), &dest, b"{}").is_err());
        assert!(export_data(&root.join("local"), &dir.join("archive.zip"), b"{}").is_err());
        let zip = zip::ZipArchive::new(fs::File::open(&dest).unwrap()).unwrap();
        assert_eq!(zip.len(), 2);
        assert!(zip.file_names().all(|n| !n.contains("original")));
        drop(zip);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("original.txt"), dir.join("alias")).unwrap();
            let bad = root.join("bad.zip");
            assert!(export_data(&root.join("local"), &bad, b"{}").is_err() && !bad.exists());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
