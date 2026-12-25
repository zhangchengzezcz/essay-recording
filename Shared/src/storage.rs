use super::*;

#[derive(Default, Serialize, Deserialize, Debug, Clone)]
pub struct Usage {
    pub objects: i64,
    pub logical: i64,
    pub files: i64,
    pub versions: i64,
    pub sources: i64,
    pub indexed: i64,
    pub stored: i64,
    pub cache: i64,
    pub database: i64,
    pub screenshots: i64,
    pub managed: i64,
    pub exports: i64,
    pub recent: String,
    pub last_check: String,
    pub deltas: i64,
    pub reclaimable: i64,
    pub expiring: i64,
    pub pending: i64,
}

fn disk_stats(dir: &Path, usage: &mut Usage) {
    for file in walkdir::WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if !file.file_type().is_file() {
            continue;
        }
        let Ok(meta) = file.metadata() else { continue };
        let Ok(path) = file.path().strip_prefix(dir) else {
            continue;
        };
        let size = meta.len() as i64;
        if path.starts_with("Managed") {
            usage.managed += size;
        } else if path.starts_with("frames")
            || path.starts_with("originals")
            || (path.components().count() == 1
                && matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("jpg" | "heic" | "png")
                ))
        {
            usage.screenshots += size;
        } else if file
            .file_name()
            .to_string_lossy()
            .starts_with("history.sqlite")
        {
            usage.database += size;
        } else if path != Path::new("project.json") {
            usage.exports += size;
        }
    }
}

pub fn stats(db: &Connection, dir: &Path, full: bool) -> Result<Usage> {
    let mut s = Usage::default();
    (s.files, s.indexed, s.pending) = db.query_row(
        "SELECT count(*),coalesce(sum(bytes),0),coalesce(sum(pending),0) FROM files",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    (s.objects, s.stored, s.deltas) = db.query_row(
        "SELECT count(*),coalesce(sum(length(data)),0),coalesce(sum(depth>0),0) FROM objects",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    s.recent = db.query_row(
        "SELECT coalesce((SELECT time FROM events ORDER BY id DESC LIMIT 1),'')",
        [],
        |r| r.get(0),
    )?;
    s.last_check = schema::get(db, "verified")?;
    (s.versions,s.sources,s.logical)=db.query_row("SELECT coalesce(sum(e.kind IN ('file.added','version.saved') AND e.hash<>''),0),coalesce(sum(e.kind IN ('reference.added','reference.link')),0),coalesce(sum(o.bytes),0) FROM events e LEFT JOIN objects o ON o.hash=e.hash WHERE e.kind IN ('file.added','version.saved','reference.added','reference.link')",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    if full {
        disk_stats(dir, &mut s);
        s.cache=db.query_row(
            "WITH RECURSIVE live(hash) AS (SELECT hash FROM files WHERE hash!='' UNION SELECT hash FROM events WHERE hash!='' UNION SELECT parent FROM events WHERE parent!='' UNION SELECT o.base FROM objects o JOIN live l ON o.hash=l.hash WHERE o.base!='') SELECT coalesce((SELECT sum(length(cast(content AS BLOB))) FROM search),0)+(SELECT coalesce(sum(length(content)),0) FROM diff_cache)+(SELECT coalesce(sum(length(data)),0) FROM objects WHERE hash NOT IN (SELECT hash FROM live))",
            [], |r| r.get(0))?;
    }
    Ok(s)
}
pub fn verify(db: &Connection) -> Result<String> {
    let events = schema::validate(db)?;
    let mut stmt = db.prepare("SELECT hash FROM objects")?;
    let mut n = 0;
    for key in stmt.query_map([], |r| r.get::<_, String>(0))? {
        objects::read(db, &key?)?;
        n += 1;
    }
    schema::set(db, "verified", &Utc::now().to_rfc3339())?;
    Ok(format!("已校验 {n} 个版本对象及 {events} 条历史事件"))
}

// A deletion always needs a fresh preview token. Archive and restore transactions
// hold the same database lock. The dependency graph is recalculated before removal.
pub fn retention(db: &Connection, arg: &str, commit: bool) -> Result<(i64, i64, String)> {
    let (raw, token) = arg.split_once('\n').unwrap_or((arg, ""));
    let keep = raw.parse::<i64>()?;
    ensure!((1..=10000).contains(&keep), "至少保留一个版本");
    let head = schema::get(db, "head")?;
    db.execute_batch("CREATE TEMP TABLE retire(id INTEGER PRIMARY KEY);CREATE TEMP TABLE live(hash TEXT PRIMARY KEY);")?;
    db.execute("INSERT INTO retire SELECT id FROM (
        SELECT id,row_number() OVER (PARTITION BY resource ORDER BY id DESC) AS rank FROM events
        WHERE resource!='' AND hash!='' AND kind IN ('version.saved','file.added')
        ) WHERE rank>? AND id NOT IN (SELECT id FROM pins) AND id NOT IN (SELECT related FROM events WHERE related>0 AND kind='reference.added')
        AND id NOT IN (SELECT e.related FROM events e WHERE e.kind='reference.associated'
             AND NOT EXISTS (SELECT 1 FROM events d WHERE d.resource=e.resource AND d.related=e.related
                AND d.kind='reference.detached' AND d.id>e.id))",[keep])?;
    // A version explicitly cited by a student stays available for every
    // revision, even after it drops out of the ordinary retention window.
    for note in ai::Activity::project(&schema::list(db, "")?)?.notes {
        if note.statement.version > 0 {
            db.execute("DELETE FROM retire WHERE id=?", [note.statement.version])?;
        }
    }
    db.execute_batch("INSERT OR IGNORE INTO live SELECT hash FROM files WHERE hash!='';
        INSERT OR IGNORE INTO live SELECT hash FROM events WHERE hash!='' AND id NOT IN (SELECT id FROM retire)
            AND (kind NOT IN ('file.moved','file.renamed','file.deleted','version.restoredCopy') OR id IN (SELECT id FROM pins));
        INSERT OR IGNORE INTO live WITH RECURSIVE ancestors(hash) AS (SELECT hash FROM live UNION SELECT base FROM objects JOIN ancestors USING(hash) WHERE base!='') SELECT hash FROM ancestors;")?;
    let amount: i64 = db.query_row("SELECT count(*) FROM retire", [], |r| r.get(0))?;
    let reclaim:i64=db.query_row("SELECT coalesce(sum(length(data)),0) FROM objects WHERE hash NOT IN (SELECT hash FROM live)",[],|r|r.get(0))?;
    let ids: String = db.query_row(
        "SELECT coalesce(group_concat(id,','),'') FROM (SELECT id FROM retire ORDER BY id)",
        [],
        |r| r.get(0),
    )?;
    let proof = objects::hash(format!("{head}|{keep}|{ids}|{reclaim}").as_bytes());
    if commit {
        ensure!(proof == token, "记录已变化，请重新预览清理范围");
        verify(db)?;
        db.execute_batch("UPDATE events SET kind='version.expired',detail='已按保留策略移除快照',hash='',parent='' WHERE id IN (SELECT id FROM retire);
          UPDATE events SET hash='' WHERE hash!='' AND hash NOT IN (SELECT hash FROM live);
          UPDATE events SET parent='' WHERE parent!='' AND parent NOT IN (SELECT hash FROM events WHERE hash!='');
          DELETE FROM objects WHERE hash NOT IN (SELECT hash FROM live);
          DELETE FROM diff_cache;
          DELETE FROM search;")?;
        schema::reseal(db)?;
        event(
            db,
            "storage.cleaned",
            "",
            "",
            "",
            &format!("移除 {amount} 个旧版本，每个文件保留最近 {keep} 版及固定版本"),
        )?;
        verify(db)?;
    }
    Ok((amount, reclaim, proof))
}

const LIVE_OBJECTS_SQL: &str = "WITH RECURSIVE live(hash) AS (SELECT hash FROM files WHERE hash!='' UNION SELECT hash FROM events WHERE hash!='' UNION SELECT parent FROM events WHERE parent!='' UNION SELECT o.base FROM objects o JOIN live l ON o.hash=l.hash WHERE o.base!='')";

/// Remove ONLY object blobs unreachable from any current file snapshot, history
/// event, parent link or live delta base chain, plus derived search/diff caches.
/// Every historical event hash is kept in `live`, so user history is never lost.
/// Runs `verify` on the surviving store before committing.
pub fn clean_orphans(db: &Connection) -> Result<(i64, i64)> {
    let orphan_bytes: i64 = db.query_row(
        &format!("{LIVE_OBJECTS_SQL} SELECT coalesce(sum(length(data)),0) FROM objects WHERE hash NOT IN (SELECT hash FROM live)"),
        [], |r| r.get(0))?;
    let removed_count: i64 = db.query_row(
        &format!("{LIVE_OBJECTS_SQL} SELECT count(*) FROM objects WHERE hash NOT IN (SELECT hash FROM live)"),
        [], |r| r.get(0))?;
    db.execute(
        &format!("{LIVE_OBJECTS_SQL} DELETE FROM objects WHERE hash NOT IN (SELECT hash FROM live)"),
        [],
    )?;
    db.execute_batch("DELETE FROM diff_cache; DELETE FROM search;")?;
    verify(db)?;
    Ok((removed_count, orphan_bytes))
}


#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn orphan_cleanup_keeps_live_versions_and_frees_garbage() -> Result<()> {
        let base = std::env::temp_dir().join(format!(
            "essay-clean-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&base)?;
        let folder = base.join("docs");
        fs::create_dir(&folder)?;
        let folder = folder.canonicalize()?;
        let store_dir = base.join("storage/project");
        fs::create_dir_all(&store_dir)?;
        let db = setup(&store_dir)?;
        workspace::bind(&db, &store_dir, "bind", &folder.to_string_lossy())?;
        fs::write(folder.join("a.md"), "v1 content")?;
        workspace::scan(&db, &folder, false)?;
        fs::write(folder.join("a.md"), "v2 content updated")?;
        workspace::scan(&db, &folder, false)?;

        let objects_before: i64 = db.query_row("SELECT count(*) FROM objects", [], |r| r.get(0))?;
        // Insert two true orphan objects with NO event/file/base pointing to them.
        objects::put(&db, b"garbage-cache-blob-one", "", false)?;
        objects::put(&db, b"garbage-cache-blob-two", "", false)?;
        assert_eq!(db.query_row("SELECT count(*) FROM objects", [], |r| r.get::<_, i64>(0))?, objects_before + 2);

        let (removed, freed) = clean_orphans(&db)?;
        assert_eq!(removed, 2);
        assert!(freed > 0);
        assert_eq!(db.query_row("SELECT count(*) FROM objects", [], |r| r.get::<_, i64>(0))?, objects_before);

        // Both historical versions must still reconstruct exact bytes.
        let f = workspace::files(&db, false)?.into_iter().find(|x| x.name == "a.md").unwrap();
        let latest = schema::entry(&db, f.latest)?;
        assert_eq!(objects::read(&db, &latest.hash)?, b"v2 content updated");
        assert_eq!(objects::read(&db, &latest.parent)?, b"v1 content");

        // Stale browser mailbox cleanup removes only old active/pulse files.
        let bdir = base.join("mailbox");
        fs::create_dir(&bdir)?;
        fs::write(bdir.join("active.json"), "{}")?;
        fs::write(bdir.join("pulse.json"), "{}")?;
        fs::write(bdir.join("presence-chrome.json"), "{}")?;
        assert_eq!(browser::clean_stale_files_in(&bdir), 0, "fresh active/pulse never removed");
        let past = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
        for name in ["active.json", "pulse.json"] {
            let f = fs::OpenOptions::new().write(true).open(bdir.join(name))?;
            f.set_modified(past)?;
        }
        assert_eq!(browser::clean_stale_files_in(&bdir), 2);
        assert!(bdir.join("presence-chrome.json").exists(), "presence heartbeat preserved");

        drop(db);
        fs::remove_dir_all(base)?;
        Ok(())
    }
}
