pub mod watch;
// Both desktop apps call this local engine. Paths are private to the project.
// A single SQLite transaction owns each change, including the object bytes.
mod archive;
mod document;
mod objects;
mod research;
mod schema;
mod storage;
mod workspace;
use anyhow::{ensure, Result};
use chrono::Utc;
pub use objects::hash as sha256;
pub use research::{Annotation, Citation, Source};
use rusqlite::{params, Connection};
use schema::{append, get, set, setup};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{c_char, CStr, CString},
    fs,
    io::Write,
    path::{Path, PathBuf},
};
pub use storage::Usage;
pub use workspace::{Document, Policy};

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Entry {
    #[serde(alias = "seq")]
    pub id: i64,
    pub time: String,
    pub kind: String,
    pub name: String,
    pub hash: String,
    pub detail: String,
    pub parent: String,
    pub resource: String,
    pub session: String,
    pub related: i64,
    pub offset: Option<i32>,
    pub digest: String,
    pub pinned: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct State {
    pub root: String,
    pub entries: Vec<Entry>,
    pub bytes: i64,
    pub hits: Vec<i64>,
    pub message: String,
    pub preview: String,
    pub policy: Policy,
    pub files: Vec<Document>,
    pub usage: Usage,
    pub sources: Vec<Source>,
    pub pages: Vec<Annotation>,
    pub managed: bool,
    pub more: bool,
    pub token: String,
    pub changes: Vec<document::Change>,
}

fn event(
    db: &Connection,
    kind: &str,
    name: &str,
    hash: &str,
    parent: &str,
    detail: &str,
) -> Result<()> {
    append(
        db,
        Entry {
            kind: kind.into(),
            name: name.into(),
            hash: hash.into(),
            parent: parent.into(),
            detail: detail.into(),
            ..Default::default()
        },
    )?;
    Ok(())
}

fn args(value: &str) -> Result<(&str, &str)> {
    value
        .split_once('\n')
        .ok_or_else(|| anyhow::anyhow!("缺少参数"))
}

fn file(db: &Connection, id: &str) -> Result<(String, String, String)> {
    Ok(db.query_row(
        "SELECT name,hash,parent FROM events WHERE id=?",
        [id.parse::<i64>()?],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}

fn write_copy(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    if let Err(e) = out.write_all(bytes).and_then(|_| out.sync_all()) {
        drop(out);
        let _ = fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}

pub fn run(dir: &Path, action: &str, arg: &str) -> Result<State> {
    if matches!(action, "import-mac" | "import-windows") {
        return archive::import(dir, Path::new(arg), action == "import-mac");
    }
    let mut db = setup(dir)?;
    let mut state = State::default();
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut root = get(&tx, "root")?;
    let mut scan = false;
    let mut full = false;
    let mut compact = false;
    let mut scoped = false;
    match action {
        "list" | "summary" | "archive" | "archive-previews" => {}
        "search" => state.hits = document::matching(&tx, arg)?,
        "bind" | "connect" | "managed" | "unbind" => {
            root = workspace::bind(&tx, dir, action, arg)?;
            scan = true;
        }
        "policy" => {
            let policy: Policy = serde_json::from_str(arg)?;
            policy.save(&tx)?;
            tx.execute("UPDATE files SET pending=1", [])?;
            event(
                &tx,
                "workspace.policy",
                "",
                "",
                "",
                if policy.mode == "index" {
                    "仅文件索引"
                } else {
                    "保存文件版本"
                },
            )?;
            scan = true;
        }
        "file-policy" => {
            let (resource, mode) = args(arg)?;
            ensure!(
                matches!(mode, "index" | "versions" | ""),
                "未知的文件记录方式"
            );
            ensure!(
                tx.execute("UPDATE files SET pending=1 WHERE resource=?", [resource])? == 1,
                "请重新选择文件"
            );
            tx.execute(
                "INSERT OR REPLACE INTO files_policy VALUES(?,?)",
                params![resource, mode],
            )?;
            scan = true;
        }
        "add-managed" => {
            workspace::add_managed(&tx, dir, Path::new(arg))?;
            scan = true;
        }
        "scan" | "rescan" => {
            if !arg.is_empty() {
                set(&tx, "active", arg)?;
                scoped = true;
            }
            scan = true;
        }
        "reference" | "link" | "note" | "collect" | "citation" | "associate" | "detach"
        | "annotation" | "pages" | "remove-reference" => {
            state.message = research::apply(&tx, action, arg)?;
        }
        "read-pages" => state.pages = research::pages(&tx, arg.parse()?)?,
        "declare" => {
            ensure!(
                !arg.trim().is_empty() && arg.len() <= 100_000,
                "请输入说明，最多 100 KB"
            );
            event(&tx, "ai.declared", "", "", "", arg.trim())?;
        }
        "revise" => {
            let (id, detail) = args(arg)?;
            let original = schema::entry(&tx, id.parse()?)?;
            ensure!(
                original.kind == "ai.declared" && !detail.trim().is_empty(),
                "无效声明"
            );
            append(
                &tx,
                Entry {
                    kind: original.kind,
                    detail: detail.trim().into(),
                    related: original.id,
                    ..Default::default()
                },
            )?;
        }
        "diff" => {
            let (id, base) = arg.split_once('\n').unwrap_or((arg, ""));
            let e = schema::entry(&tx, id.parse()?)?;
            ensure!(!e.hash.is_empty(), "此时间点未保留正文快照");
            let mut parent = e.parent.clone();
            if !base.is_empty() {
                if base == "0" {
                    parent.clear();
                } else {
                    let chosen = schema::entry(&tx, base.parse()?)?;
                    ensure!(
                        !e.resource.is_empty()
                            && e.resource == chosen.resource
                            && !chosen.hash.is_empty(),
                        "请选择同一文件的版本"
                    );
                    parent = chosen.hash;
                }
            }
            let (preview, changes) = document::diff(&tx, &e.name, &parent, &e.hash)?;
            state.preview = preview;
            state.changes = changes;
        }
        "pin" | "unpin" => {
            let e = schema::entry(&tx, arg.parse()?)?;
            ensure!(!e.hash.is_empty(), "没有可保留的快照");
            if action == "pin" {
                tx.execute("INSERT OR IGNORE INTO pins VALUES(?)", [e.id])?;
            } else {
                tx.execute("DELETE FROM pins WHERE id=?", [e.id])?;
            }
        }
        "restore" => {
            let (id, dest) = args(arg)?;
            let e = schema::entry(&tx, id.parse()?)?;
            ensure!(!e.hash.is_empty(), "这个版本没有快照");
            let data = objects::read(&tx, &e.hash)?;
            write_copy(Path::new(dest), &data)?;
            append(
                &tx,
                Entry {
                    kind: "version.restoredCopy".into(),
                    resource: e.resource,
                    name: e.name,
                    hash: e.hash,
                    related: e.id,
                    ..Default::default()
                },
            )?;
            state.message = "已校验并另存为新文件".into();
        }
        "verify" => {
            state.message = storage::verify(&tx)?;
            let (checked, legacy) = archive::check_frames(dir)?;
            if checked + legacy > 0 {
                state.message.push_str(&format!(
                    "。已核对 {checked} 张截图，另有 {legacy} 张旧截图仅检查文件可读性。"
                ));
            }
        }
        "storage" => {
            full = true;
        }
        "clear-cache" => {
            tx.execute_batch("DELETE FROM search; DELETE FROM diff_cache;")?;
            compact = true;
            full = true;
            state.message = "已清除搜索与差异缓存".into();
        }
        "estimate" | "prune" => {
            let (count, bytes, token) = storage::retention(&tx, arg, action == "prune")?;
            state.usage.expiring = count;
            state.usage.reclaimable = bytes;
            state.token = token;
            compact = action == "prune";
            full = true;
            if compact {
                state.message = format!("已按预览移除 {count} 个旧版本");
            }
        }
        _ => anyhow::bail!("不支持的操作"),
    }
    if scan && !root.is_empty() {
        tx.execute_batch("SAVEPOINT reconcile")?;
        match workspace::scan(&tx, Path::new(&root), action == "rescan") {
            Ok(message) => {
                state.message = message;
                tx.execute_batch("RELEASE reconcile")?;
            }
            Err(e) if matches!(action, "scan" | "rescan") => {
                tx.execute_batch("ROLLBACK TO reconcile; RELEASE reconcile;")?;
                let reason = e.to_string();
                workspace::gap(&tx, &reason)?;
                set(&tx, "pending", "0")?;
                state.message = reason;
            }
            Err(e) => return Err(e),
        }
    }
    if scoped {
        set(&tx, "active", "")?;
    }
    if matches!(action, "archive" | "archive-previews") {
        schema::validate(&tx)?;
        let (dest, previews) = if action == "archive-previews" {
            let (folder, destination) = args(arg)?;
            (destination, Some(Path::new(folder)))
        } else {
            (arg, None)
        };
        archive::save(&tx, dir, Path::new(dest), previews)?;
        state.message = "已导出归档".into();
    }
    tx.commit()?;
    if compact
        && db
            .execute_batch(
                "PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);",
            )
            .is_err()
    {
        state
            .message
            .push_str("。已提交清理，数据库可用空间将在后续写入时复用。");
    }
    state.root = root;
    state.managed = get(&db, "managed")? == "1";
    state.more = get(&db, "pending")?.parse::<usize>().unwrap_or_default() > 0;
    state.policy = Policy::load(&db)?;
    state.files = workspace::files(&db, action == "summary")?;
    let mut usage = storage::stats(&db, dir, full)?;
    usage.expiring = state.usage.expiring;
    usage.reclaimable = state.usage.reclaimable;
    state.bytes = usage.stored;
    state.usage = usage;
    if action != "summary" {
        state.entries = schema::list(&db, "")?;
        state.sources = research::sources(&db)?;
    }
    Ok(state)
}

/// # Safety
/// All inputs must be valid, NUL-terminated UTF-8 strings for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn essay_history_run(
    dir: *const c_char,
    action: *const c_char,
    arg: *const c_char,
) -> *mut c_char {
    let reply = std::panic::catch_unwind(|| {
        let string = |p| CStr::from_ptr(p).to_string_lossy().into_owned();
        match run(&PathBuf::from(string(dir)), &string(action), &string(arg)) {
            Ok(s) => serde_json::to_string(&s).unwrap(),
            Err(e) => serde_json::json!({"error":e.to_string()}).to_string(),
        }
    })
    .unwrap_or_else(|_| r#"{"error":"历史操作失败"}"#.into());
    CString::new(reply).unwrap().into_raw()
}

/// # Safety
/// Pass a null pointer or the unmodified result of essay_history_run exactly once.
#[no_mangle]
pub unsafe extern "C" fn essay_history_free(reply: *mut c_char) {
    if !reply.is_null() {
        drop(CString::from_raw(reply))
    }
}

// Only verified bytes of an existing history row are exposed to system readers.
pub fn contents(dir: &Path, id: i64) -> Result<Vec<u8>> {
    let db = setup(dir)?;
    let (_, key, _) = file(&db, &id.to_string())?;
    objects::read(&db, &key)
}

/// # Safety
/// dir must be a valid NUL-terminated UTF-8 string and size must be writable.
#[no_mangle]
pub unsafe extern "C" fn essay_contents(dir: *const c_char, id: i64, size: *mut usize) -> *mut u8 {
    let path = CStr::from_ptr(dir).to_string_lossy();
    match contents(Path::new(path.as_ref()), id) {
        Ok(bytes) => {
            *size = bytes.len();
            Box::into_raw(bytes.into_boxed_slice()) as *mut u8
        }
        Err(_) => std::ptr::null_mut(),
    }
}
/// # Safety
/// Use the original pointer and byte count from essay_contents exactly once.
#[no_mangle]
pub unsafe extern "C" fn essay_contents_free(buffer: *mut u8, size: usize) {
    if !buffer.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            buffer, size,
        )))
    }
}
