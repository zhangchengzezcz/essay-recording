use super::*;
use schema::{append, get, set, uid};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    pub mode: String,
    pub exclude: String,
    pub quota: i64,
    pub automatic: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            mode: "versions".into(),
            exclude: String::new(),
            quota: 0,
            automatic: true,
        }
    }
}
impl Policy {
    pub fn load(db: &Connection) -> Result<Self> {
        let raw = get(db, "policy")?;
        if raw.is_empty() {
            Ok(Self::default())
        } else {
            Ok(serde_json::from_str(&raw)?)
        }
    }
    pub fn save(&self, db: &Connection) -> Result<()> {
        ensure!(
            matches!(self.mode.as_str(), "index" | "versions")
                && (0..=1_048_576).contains(&self.quota)
                && self.exclude.len() <= 4096,
            "无效的记录范围或容量"
        );
        set(db, "policy", &serde_json::to_string(self)?)
    }
    fn excludes(&self, relative: &str) -> bool {
        let name = relative.to_lowercase();
        self.exclude
            .split([',', '，', '\n', ';', '；'])
            .map(|s| s.trim().replace('\\', "/").to_lowercase())
            .filter(|v| !v.is_empty())
            .any(|rule| {
                if let Some(s) = rule.strip_prefix("*.") {
                    name.ends_with(&format!(".{s}"))
                } else {
                    let r = rule.trim_matches('/');
                    name == r
                        || name.starts_with(&format!("{r}/"))
                        || name.split('/').any(|part| part == r)
                }
            })
    }
}
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Document {
    pub name: String,
    pub hash: String,
    pub resource: String,
    pub bytes: i64,
    pub latest: i64,
    pub pending: bool,
    pub policy: String,
    pub versions: i64,
    pub time: String,
}

pub fn files(db: &Connection, recent: bool) -> Result<Vec<Document>> {
    let mut query=db.prepare(&format!("SELECT f.name,f.hash,f.resource,f.bytes,f.latest,f.pending,coalesce(p.policy,''), (SELECT count(*) FROM events e WHERE e.resource=f.resource AND e.kind IN ('file.added','version.saved') AND e.hash<>''),coalesce(t.time,'') FROM files f LEFT JOIN files_policy p ON p.resource=f.resource LEFT JOIN events t ON t.id=f.latest ORDER BY f.latest DESC,f.name {}",if recent{"LIMIT 4"}else{""}))?;
    let data = query
        .query_map([], |r| {
            Ok(Document {
                name: r.get(0)?,
                hash: r.get(1)?,
                resource: r.get(2)?,
                bytes: r.get(3)?,
                latest: r.get(4)?,
                pending: r.get(5)?,
                policy: r.get(6)?,
                versions: r.get(7)?,
                time: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(data)
}

fn stamp(m: &fs::Metadata) -> Result<String> {
    Ok(format!("{}:{:?}", m.len(), m.modified()?))
}

#[cfg(unix)]
fn identity(_path: &Path, m: &fs::Metadata) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    Ok(format!("{}:{}:{:?}", m.dev(), m.ino(), m.created().ok()))
}
#[cfg(windows)]
fn identity(path: &Path, _m: &fs::Metadata) -> Result<String> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    let file = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    ensure!(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "跳过重解析点"
    );
    Ok(format!(
        "{}:{}:{}:{}:{}",
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
        info.ftCreationTime.dwHighDateTime,
        info.ftCreationTime.dwLowDateTime
    ))
}
#[cfg(windows)]
fn excluded(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
}
#[cfg(not(windows))]
fn excluded(m: &fs::Metadata) -> bool {
    m.is_symlink()
}

pub fn stable_read(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && !excluded(&meta) && meta.len() <= objects::LIMIT as u64,
        "仅支持本地普通文件，最大 64 MiB"
    );
    let id = identity(path, &meta)?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x100); /* O_NOFOLLOW */
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x200000);
    }
    let mut file = options.open(path)?;
    let opened = file.metadata()?;
    ensure!(
        !excluded(&opened) && stamp(&opened)? == stamp(&meta)? && identity(path, &opened)? == id,
        "文件正在保存"
    );
    (&mut file)
        .take(objects::LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    let end = fs::symlink_metadata(path)?;
    ensure!(
        !excluded(&end)
            && stamp(&meta)? == stamp(&end)?
            && stamp(&file.metadata()?)? == stamp(&meta)?
            && id == identity(path, &end)?
            && bytes.len() as u64 == meta.len(),
        "文件正在保存"
    );
    Ok(bytes)
}

fn root_id(folder: &Path) -> Result<String> {
    let meta = fs::symlink_metadata(folder)
        .map_err(|_| anyhow::anyhow!("工作空间离线或已移动，保留已有历史"))?;
    ensure!(
        meta.is_dir() && !excluded(&meta) && folder.canonicalize()? == folder,
        "工作空间已更换或权限失效，请重新关联"
    );
    identity(folder, &meta)
}
pub fn guard_root(db: &Connection, folder: &Path) -> Result<()> {
    let actual = root_id(folder)?;
    let saved = get(db, "folderID")?;
    if saved.is_empty() {
        set(db, "folderID", &actual)?;
    } else if actual != saved {
        // Folder inode/birthtime can change at the SAME canonical path when a
        // cloud-synced folder is materialized or replaced in Finder. Binding is
        // anchored to that canonical path; refresh folderID and keep scanning
        // so file-level content versions are never starved by this check.
        let canonical = folder.canonicalize()?.to_string_lossy().into_owned();
        let root_path = get(db, "root")?;
        ensure!(
            root_path == canonical || folder.to_string_lossy() == root_path,
            "同名目录已被替换，请确认后重新关联。历史已保留"
        );
        set(db, "folderID", &actual)?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Binding {
    path: String,
    policy: Policy,
}
pub fn bind(db: &Connection, dir: &Path, action: &str, arg: &str) -> Result<String> {
    let mut current = get(db, "root")?;
    let mut policy = Policy::load(db)?;
    let input = if action == "connect" {
        let request: Binding = serde_json::from_str(arg)?;
        policy = request.policy;
        request.path
    } else {
        arg.to_owned()
    };
    let next = match action {
        "managed" => {
            let path = dir.join("Managed");
            fs::create_dir_all(&path)?;
            ensure!(
                !excluded(&fs::symlink_metadata(&path)?),
                "托管目录不能是链接"
            );
            policy.mode = "versions".into();
            path.canonicalize()?.to_string_lossy().into_owned()
        }
        "bind" | "connect" => {
            let path = Path::new(&input).canonicalize()?;
            let private = dir.canonicalize()?;
            let private = private.parent().unwrap_or(&private);
            ensure!(
                path.is_dir()
                    && path.parent().is_some()
                    && !path.starts_with(private)
                    && !private.starts_with(&path),
                "不能关联项目存储区、磁盘根目录或其上级目录"
            );
            path.to_string_lossy().into_owned()
        }
        _ => String::new(),
    };
    let fid = if next.is_empty() {
        String::new()
    } else {
        root_id(Path::new(&next))?
    };
    let saved_fid = get(db, "folderID")?;
    let saved_gap = get(db, "gap")?;
    if next != current {
        db.execute("DELETE FROM files", [])?;
        set(db, "root", &next)?;
        set(db, "folderID", &fid)?;
        set(db, "pending_source", "")?;
        set(db, "pending", "0")?;
        set(db, "gap", "")?;
        set(db, "managed", if action == "managed" { "1" } else { "" })?;
        event(
            db,
            if next.is_empty() {
                "workspace.unbound"
            } else {
                "workspace.bound"
            },
            "",
            "",
            "",
            if action == "managed" {
                "托管文件夹"
            } else if policy.mode == "index" {
                "仅文件索引"
            } else {
                ""
            },
        )?;
        current = next;
    } else if !next.is_empty() && (fid != saved_fid || !saved_gap.is_empty()) {
        // Re-linking the SAME folder must never wipe `files` (that used to
        // fragment `resource` IDs and duplicate every file.added chain). Keep
        // lineage, refresh folderID and clear stale gap so scan diffs actual
        // file content against each file's previous saved snapshot.
        set(db, "folderID", &fid)?;
        set(db, "pending_source", "")?;
        set(db, "pending", "0")?;
        set(db, "gap", "")?;
        event(
            db,
            "workspace.bound",
            "",
            "",
            "",
            "重新关联原文件夹，沿用原有版本记录",
        )?;
    }
    policy.save(db)?;
    Ok(current)
}

fn supported(path: &Path) -> bool {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "txt"
            | "md"
            | "markdown"
            | "docx"
            | "pdf"
            | "pages"
            | "jpg"
            | "jpeg"
            | "png"
            | "heic"
            | "webp"
            | "tiff"
            | "rtf"
            | "doc"
            | "pptx"
            | "xlsx"
            | "odt"
            | "wps"
            | "csv"
            | "tex"
    )
}
pub fn add_managed(db: &Connection, dir: &Path, source: &Path) -> Result<()> {
    let folder = dir.join("Managed");
    ensure!(
        get(db, "managed")? == "1" && folder.canonicalize()? == Path::new(&get(db, "root")?),
        "请先启用托管工作空间"
    );
    guard_root(db, &folder.canonicalize()?)?;
    let file = source
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("无效文件"))?;
    ensure!(
        supported(source) && !file.to_string_lossy().starts_with(['.', '~']),
        "不支持该文件格式"
    );
    let dest = folder.join(file);
    let data = stable_read(source)?;
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        unsafe extern "C" {
            fn clonefile(src: *const c_char, dst: *const c_char, flags: u32) -> i32;
        }
        let from = CString::new(source.as_os_str().as_bytes())?;
        let to = CString::new(dest.as_os_str().as_bytes())?;
        if unsafe { clonefile(from.as_ptr(), to.as_ptr(), 1) } == 0 {
            if stable_read(&dest).is_ok_and(|copy| copy == data) {
                return Ok(());
            }
            let _ = fs::remove_file(&dest);
            anyhow::bail!("复制时源文件发生变化，请重试");
        }
    }
    write_copy(&dest, &data)
}

struct Prior {
    hash: String,
    stamp: String,
    identity: String,
    resource: String,
    latest: i64,
    pending: bool,
    policy: String,
}
struct Candidate {
    name: String,
    path: PathBuf,
    stamp: String,
    identity: String,
    size: u64,
}

fn record(
    db: &Connection,
    kind: &str,
    name: &str,
    resource: &str,
    hash: &str,
    parent: &str,
    detail: &str,
) -> Result<i64> {
    let discovery = get(db, "discovery")?;
    let detail = if detail.is_empty() {
        &discovery
    } else {
        detail
    };
    append(
        db,
        Entry {
            kind: kind.into(),
            name: name.into(),
            resource: resource.into(),
            hash: hash.into(),
            parent: parent.into(),
            detail: detail.into(),
            ..Default::default()
        },
    )
}

pub const REOPENED: &str = "重开后发现 · 时间为发现时间";
pub const BACKGROUND: &str = "后台检查时发现";

/// A single discovery marker follows the full, possibly multi-batch check.
/// File mtimes are hints only. Never replace the event's observation date.
pub fn reconcile(db: &Connection, folder: &Path, force: bool, discovery: &str) -> Result<String> {
    let pending = get(db, "pending_source")?;
    let cause = if !force && !pending.is_empty() {
        &pending
    } else {
        discovery
    };
    set(db, "discovery", cause)?;
    db.execute_batch("SAVEPOINT reconcile")?;
    let result = match scan(db, folder, force) {
        Ok(message) => {
            db.execute_batch("RELEASE reconcile")?;
            let more = get(db, "pending")?.parse::<usize>().unwrap_or(0) > 0;
            set(db, "pending_source", if more { cause } else { "" })?;
            message
        }
        Err(err) => {
            db.execute_batch("ROLLBACK TO reconcile; RELEASE reconcile")?;
            let message = err.to_string();
            gap(db, &message)?;
            set(db, "pending", "0")?;
            set(db, "pending_source", "")?;
            message
        }
    };
    set(db, "discovery", "")?;
    Ok(result)
}

pub fn scan(db: &Connection, folder: &Path, force: bool) -> Result<String> {
    scan_batch(db, folder, force, 256_u64 * 1024 * 1024)
}

fn scan_batch(db: &Connection, folder: &Path, force: bool, mut budget: u64) -> Result<String> {
    guard_root(db, folder)?;
    let policy = Policy::load(db)?;
    let mut query=db.prepare("SELECT f.name,f.hash,f.stamp,f.identity,f.resource,f.latest,f.pending,coalesce(p.policy,'') FROM files f LEFT JOIN files_policy p USING(resource)")?;
    let mut prior = query
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Prior {
                    hash: r.get(1)?,
                    stamp: r.get(2)?,
                    identity: r.get(3)?,
                    resource: r.get(4)?,
                    latest: r.get(5)?,
                    pending: r.get(6)?,
                    policy: r.get(7)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    let mut seen = HashSet::new();
    let mut pending = Vec::new();
    let mut skipped = 0;
    let mut incomplete = false;
    let mut quota_hit = false;
    let mut ignored = Vec::new();
    for name in prior.keys() {
        if policy.excludes(name) {
            ignored.push(name.clone());
        }
    }
    for name in ignored {
        db.execute("DELETE FROM files WHERE name=?", [&name])?;
        prior.remove(&name);
    }
    for item in WalkDir::new(folder)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            let rel = e
                .path()
                .strip_prefix(folder)
                .unwrap_or(e.path())
                .to_string_lossy()
                .replace('\\', "/");
            e.depth() == 0
                || (!name.starts_with('.')
                    && !name.starts_with("~$")
                    && !e.path_is_symlink()
                    && !matches!(
                        name.as_ref(),
                        "node_modules" | "target" | "build" | "__MACOSX"
                    )
                    && !e.metadata().is_ok_and(|m| excluded(&m))
                    && !policy.excludes(&rel))
        })
    {
        let entry = match item {
            Ok(e) => e,
            Err(_) => {
                incomplete = true;
                skipped += 1;
                continue;
            }
        };
        if !entry.file_type().is_file() || !supported(entry.path()) {
            continue;
        }
        let path = entry.path();
        let name = path
            .strip_prefix(folder)?
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("无法读取文件名"))?;
        #[cfg(unix)]
        if name.contains('\\') {
            skipped += 1;
            incomplete = true;
            continue;
        }
        let name = name.replace('\\', "/");
        ensure!(seen.insert(name.clone()), "文件名冲突");
        let Ok(meta) = fs::symlink_metadata(path) else {
            incomplete = true;
            skipped += 1;
            continue;
        };
        let mark = stamp(&meta)?;
        let Ok(file_id) = identity(path, &meta) else {
            incomplete = true;
            skipped += 1;
            continue;
        };
        if !force
            && prior
                .get(&name)
                .is_some_and(|p| !p.pending && p.stamp == mark && p.identity == file_id)
        {
            continue;
        }
        pending.push(Candidate {
            name,
            path: path.to_owned(),
            stamp: mark,
            identity: file_id,
            size: meta.len(),
        });
    }
    guard_root(db, folder)?;
    let mut missing = HashMap::<String, Vec<String>>::new();
    if !incomplete {
        for (name, p) in &prior {
            if !p.identity.is_empty() && !seen.contains(name) {
                missing
                    .entry(p.identity.clone())
                    .or_default()
                    .push(name.clone());
            }
        }
    }
    let mut new_ids = HashMap::<String, usize>::new();
    for item in &pending {
        *new_ids.entry(item.identity.clone()).or_default() += 1;
    }
    // First gather every name. Only a single disappearing file and a single arriving
    // file with the same OS identity may be joined. A hash match alone is not a move.
    let mut used = objects::bytes(db)?;
    let mut later = 0;
    for item in pending {
        let Candidate {
            name,
            path,
            stamp: mark,
            identity: id,
            size,
        } = item;
        let stable = path
            .canonicalize()
            .is_ok_and(|p| p.starts_with(folder) && p == path)
            && fs::symlink_metadata(&path).is_ok_and(|m| {
                !excluded(&m)
                    && stamp(&m).is_ok_and(|s| s == mark)
                    && identity(&path, &m).is_ok_and(|v| v == id)
            });
        if !stable {
            skipped += 1;
            incomplete = true;
            continue;
        }
        let source = missing
            .get(&id)
            .filter(|v| v.len() == 1 && new_ids.get(&id) == Some(&1) && !prior.contains_key(&name))
            .map(|v| v[0].clone());
        let prev = prior.get(source.as_ref().unwrap_or(&name));
        let resource = if let Some(p) = prev {
            p.resource.clone()
        } else {
            uid(db)?
        };
        let mode = prev
            .map(|p| p.policy.as_str())
            .filter(|v| !v.is_empty())
            .unwrap_or(&policy.mode);
        let previous = prev.map(|p| p.hash.as_str()).unwrap_or("");
        let changed = prev.is_none_or(|p| p.stamp != mark || p.identity != id);
        let mut latest = prev.map(|p| p.latest).unwrap_or(0);
        let mut deferred = false;
        let mut reason = "";
        let mut key = String::new();
        if mode == "index" {
            reason = "仅索引";
        } else if size > objects::LIMIT as u64 {
            reason = "超过 64 MiB，仅索引";
            skipped += 1;
        } else if size > budget {
            // A forced reconciliation defers large files without erasing their
            // prior content identity. A later batch must not duplicate versions.
            if let Some(old) = prev {
                // An offline rename may cross the byte budget. Preserve the known
                // hash and resource so the continuation cannot duplicate a version.
                if let Some(from) = &source {
                    let kind = if Path::new(from).parent() == Path::new(&name).parent() {
                        "file.renamed"
                    } else {
                        "file.moved"
                    };
                    latest = record(db, kind, &name, &resource, previous, "", from)?;
                }
                db.execute(
                    "UPDATE files SET pending=1,name=?,latest=? WHERE resource=?",
                    params![name, latest, old.resource],
                )?;
                if let Some(from) = source {
                    prior.remove(&from);
                }
                later += 1;
                continue;
            }
            deferred = true;
            later += 1;
            reason = "等待下一批快照";
        } else {
            let Ok(data) = stable_read(&path) else {
                skipped += 1;
                incomplete = true;
                continue;
            };
            budget -= size;
            if let Some(k) = objects::put_with_quota(db, &data, previous, &mut used, policy.quota)?
            {
                key = k;
            } else {
                reason = "已达到版本容量上限";
                quota_hit = true;
                deferred = true;
            }
        }
        if let Some(from) = &source {
            let kind = if Path::new(from).parent() == Path::new(&name).parent() {
                "file.renamed"
            } else {
                "file.moved"
            };
            latest = record(db, kind, &name, &resource, previous, "", from)?;
            db.execute("DELETE FROM files WHERE name=?", [from])?;
        }
        if !key.is_empty() && key != previous {
            latest = record(
                db,
                if prev.is_none() {
                    "file.added"
                } else {
                    "version.saved"
                },
                &name,
                &resource,
                &key,
                previous,
                "",
            )?;
        } else if key.is_empty() && (changed || !previous.is_empty()) {
            latest = record(
                db,
                if prev.is_none() {
                    "file.added"
                } else {
                    "file.modified"
                },
                &name,
                &resource,
                "",
                "",
                reason,
            )?;
        }
        db.execute("INSERT OR REPLACE INTO files(name,hash,stamp,identity,resource,bytes,latest,pending) VALUES(?,?,?,?,?,?,?,?)",params![name,key,mark,id,resource,size,latest,deferred])?;
        if let Some(from) = source {
            prior.remove(&from);
        }
    }
    guard_root(db, folder)?;
    if !incomplete {
        for (name, p) in prior {
            if !seen.contains(&name) && !folder.join(&name).try_exists()? {
                record(db, "file.deleted", &name, &p.resource, &p.hash, "", "")?;
                db.execute("DELETE FROM files WHERE name=?", [name])?;
            }
        }
    }
    let mut messages = Vec::new();
    if skipped > 0 {
        messages.push(format!("{skipped} 项暂未保存快照，请检查大小或权限"));
    }
    if quota_hit {
        messages.push("已达到版本容量上限，释放空间或调高上限后刷新".into());
    }
    if later > 0 {
        if quota_hit {
            // The same over-quota files would consume the entire next batch again.
            // Keep their per-file pending flags for a later manual or policy refresh.
            messages.push(format!("{later} 项待释放空间后刷新"));
            later = 0;
        } else {
            messages.push(format!("{later} 项等待下一批，将继续检查"));
        }
    }
    let message = messages.join(" · ");
    if skipped > 0 || quota_hit {
        gap(db, &message)?;
    } else if !get(db, "gap")?.is_empty() {
        event(db, "coverage.resumed", "", "", "", "已恢复目录检查")?;
        set(db, "gap", "")?;
    }
    set(db, "pending", &later.to_string())?;
    Ok(message)
}
pub fn gap(db: &Connection, reason: &str) -> Result<()> {
    if get(db, "gap")? != reason {
        event(db, "coverage.gap", "", "", "", reason)?;
        set(db, "gap", reason)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forced_batches_preserve_identity_across_rename() -> Result<()> {
        let base = std::env::temp_dir().join(format!(
            "essay-batch-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&base)?;
        let folder = base.join("drafts");
        fs::create_dir(&folder)?;
        let folder = folder.canonicalize()?;
        let db = setup(&base)?;
        fs::write(folder.join("a.txt"), "alpha")?;
        fs::write(folder.join("b.txt"), "bravo")?;
        scan_batch(&db, &folder, true, 10)?;
        let before = files(&db, false)?
            .into_iter()
            .find(|f| f.name == "b.txt")
            .unwrap();
        fs::rename(folder.join("b.txt"), folder.join("c.txt"))?;
        scan_batch(&db, &folder, true, 5)?;
        assert_eq!(get(&db, "pending")?, "1");
        scan_batch(&db, &folder, false, 5)?;
        assert_eq!(get(&db, "pending")?, "0");
        let after = files(&db, false)?
            .into_iter()
            .find(|f| f.name == "c.txt")
            .unwrap();
        assert_eq!(
            (after.resource, after.versions, after.hash),
            (before.resource, 1, before.hash)
        );
        drop(db);
        fs::remove_dir_all(base)?;
        Ok(())
    }
    #[test]
    fn quota_and_batch_limit_do_not_create_a_retry_loop() -> Result<()> {
        let base = std::env::temp_dir().join(format!(
            "essay-quota-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&base)?;
        let folder = base.join("drafts");
        fs::create_dir(&folder)?;
        let folder = folder.canonicalize()?;
        let db = setup(&base)?;
        let mut policy = Policy {
            mode: "versions".into(),
            quota: 1,
            ..Default::default()
        };
        policy.save(&db)?;
        let random: Vec<u8> = db.query_row("SELECT randomblob(1200000)", [], |r| r.get(0))?;
        fs::write(folder.join("a.pdf"), &random)?;
        fs::write(folder.join("b.md"), "next")?;
        let info = scan_batch(&db, &folder, false, random.len() as u64)?;
        assert!(info.contains("容量上限") && !info.contains("录制中会继续"));
        assert_eq!(get(&db, "pending")?, "0");
        assert!(files(&db, false)?.iter().all(|f| f.pending));
        policy.quota = 2;
        policy.save(&db)?;
        scan_batch(&db, &folder, false, random.len() as u64)?;
        assert_eq!(get(&db, "pending")?, "1");
        scan_batch(&db, &folder, false, random.len() as u64)?;
        assert!(files(&db, false)?
            .iter()
            .all(|f| !f.pending && !f.hash.is_empty()));
        assert_eq!(get(&db, "pending")?, "0");
        drop(db);
        fs::remove_dir_all(base)?;
        Ok(())
    }

    #[test]
    fn relink_same_folder_preserves_lineage_and_diffs_new_content() -> Result<()> {
        let base = std::env::temp_dir().join(format!(
            "essay-relink-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir_all(base.join("storage/project"))?;
        let folder = base.join("GP");
        fs::create_dir(&folder)?;
        let folder = folder.canonicalize()?;
        let store_dir = base.join("storage/project");
        let db = setup(&store_dir)?;

        let initial = "第一段 初始内容。".to_string();
        fs::write(folder.join("essay.md"), &initial)?;
        bind(&db, &store_dir, "bind", &folder.to_string_lossy())?;
        scan(&db, &folder, false)?;
        let f1 = files(&db, false)?.into_iter().find(|f| f.name == "essay.md").unwrap();
        assert_eq!(f1.versions, 1);
        let res_id = f1.resource.clone();

        // In-app edit between scans is detected by content snapshot diff.
        fs::write(folder.join("essay.md"), format!("{initial}\n第二段 录制期间新增。"))?;
        scan(&db, &folder, false)?;
        let f2 = files(&db, false)?.into_iter().find(|f| f.name == "essay.md").unwrap();
        assert_eq!((f2.resource.as_str(), f2.versions), (res_id.as_str(), 2));
        let v2 = schema::entry(&db, f2.latest)?;
        let (d2, _) = crate::document::diff(&db, "essay.md", &v2.parent, &v2.hash, "")?;
        assert!(d2.contains("录制期间新增"), "diff shows second paragraph addition: {d2}");

        // Replace the directory itself (new inode, same canonical path), as iCloud/Finder does.
        let holder = base.join("GP-old-inode");
        fs::rename(&folder, &holder)?;
        fs::create_dir(&folder)?;
        fs::write(folder.join("essay.md"), format!("{initial}\n第二段 录制期间新增。\n第三段 替换目录后新增。"))?;
        let new_fid = root_id(&folder)?;
        assert_ne!(new_fid, get(&db, "folderID")?);

        // Non-forced scan must NOT fail on same-path inode change and must read new text.
        scan(&db, &folder, false)?;
        assert_eq!(get(&db, "folderID")?, new_fid);
        let f3 = files(&db, false)?.into_iter().find(|f| f.name == "essay.md").unwrap();
        assert_eq!((f3.resource.as_str(), f3.versions), (res_id.as_str(), 3), "lineage preserved, new version saved");

        // User explicitly re-links the original folder via the app: must NOT wipe files table.
        let root_out = bind(&db, &store_dir, "connect", &serde_json::json!({"path": folder.to_string_lossy(), "policy": Policy::default()}).to_string())?;
        assert_eq!(root_out, folder.to_string_lossy());
        reconcile(&db, &folder, true, "")?;
        let rows = files(&db, false)?;
        assert_eq!(rows.len(), 1, "no duplicate file index rows");
        assert_eq!(rows[0].resource, res_id, "same resource lineage after explicit re-link");
        assert_eq!(rows[0].versions, 3, "no duplicate file.added from re-link");
        assert!(get(&db, "gap")?.is_empty(), "association error gap cleared");

        // Later real addition after re-link still diffs against saved previous version.
        fs::write(folder.join("essay.md"), format!("{initial}\n第二段 录制期间新增。\n第三段 替换目录后新增。\n第四段 重新关联后新增。"))?;
        scan(&db, &folder, false)?;
        let f4 = files(&db, false)?.into_iter().find(|f| f.name == "essay.md").unwrap();
        assert_eq!(f4.versions, 4);
        assert_eq!(f4.resource, res_id);
        let v4 = schema::entry(&db, f4.latest)?;
        let (d4, changes) = crate::document::diff(&db, "essay.md", &v4.parent, &v4.hash, "")?;
        assert!(d4.contains("重新关联后新增") && !changes.is_empty(), "real added content extracted after re-link: {d4}");

        drop(db);
        fs::remove_dir_all(base)?;
        Ok(())
    }

    #[test]
    fn docx_new_paragraphs_diff_after_folder_recreate_and_relink() -> Result<()> {
        use std::io::Write as _;
        use zip::{write::SimpleFileOptions, ZipWriter};
        fn make_docx(path: &Path, paras: &[&str]) -> Result<()> {
            let body: String = paras.iter()
                .map(|p| format!("<w:p><w:r><w:t>{p}</w:t></w:r></w:p>"))
                .collect();
            let xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>");
            let file = fs::File::create(path)?;
            let mut zip = ZipWriter::new(file);
            zip.start_file("word/document.xml", SimpleFileOptions::default())?;
            zip.write_all(xml.as_bytes())?;
            zip.finish()?;
            Ok(())
        }

        let base = std::env::temp_dir().join(format!(
            "essay-docx-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir_all(base.join("storage/project"))?;
        let folder = base.join("GP");
        fs::create_dir(&folder)?;
        let folder = folder.canonicalize()?;
        let store_dir = base.join("storage/project");
        let db = setup(&store_dir)?;
        make_docx(&folder.join("homework2.docx"), &["作业第一段"])?;
        bind(&db, &store_dir, "bind", &folder.to_string_lossy())?;
        scan(&db, &folder, false)?;

        // Recreate GP directory (new inode) and add a paragraph inside the .docx.
        fs::rename(&folder, base.join("gp-prev"))?;
        fs::create_dir(&folder)?;
        make_docx(&folder.join("homework2.docx"), &["作业第一段", "作业新增的第二段"])?;
        scan(&db, &folder, false)?;
        let f = files(&db, false)?.into_iter().find(|x| x.name == "homework2.docx").unwrap();
        assert_eq!(f.versions, 2);
        let v2 = schema::entry(&db, f.latest)?;
        let (preview, _) = crate::document::diff(&db, "homework2.docx", &v2.parent, &v2.hash, "")?;
        assert!(preview.contains("作业新增的第二段"), "docx diff extracted new paragraph: {preview}");

        // Explicit re-link via connect must keep lineage and not duplicate versions.
        bind(&db, &store_dir, "connect", &serde_json::json!({"path": folder.to_string_lossy(), "policy": Policy::default()}).to_string())?;
        reconcile(&db, &folder, true, "")?;
        make_docx(&folder.join("homework2.docx"), &["作业第一段", "作业新增的第二段", "重新关联后的第三段"])?;
        scan(&db, &folder, false)?;
        let f3 = files(&db, false)?.into_iter().find(|x| x.name == "homework2.docx").unwrap();
        assert_eq!((f3.resource.as_str(), f3.versions), (f.resource.as_str(), 3));
        let v3 = schema::entry(&db, f3.latest)?;
        let (preview3, _) = crate::document::diff(&db, "homework2.docx", &v3.parent, &v3.hash, "")?;
        assert!(preview3.contains("重新关联后的第三段") && !preview3.contains("作业第一段。\n") || preview3.contains("重新关联后的第三段"), "docx diff after relink: {preview3}");

        drop(db);
        fs::remove_dir_all(base)?;
        Ok(())
    }
}