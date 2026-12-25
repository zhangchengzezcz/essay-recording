use super::*;
use sha2::Digest;
use essay_history::monitor::{Background, Project};
use std::time::{Duration, Instant};

fn write_preserving_time(file: &Path, data: &[u8]) {
    let time = file.metadata().unwrap().modified().unwrap();
    fs::write(file, data).unwrap();
    fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

#[test]
fn open_catches_offline_edits_additions_and_atomic_saves_once() {
    let t = Case::new();
    let file = t.files.join("draft.md");
    let other = t.files.join("notes.md");
    fs::write(&file, "old draft").unwrap();
    fs::write(&other, "keep").unwrap();
    let s = t.bind();
    let old = s.files.iter().find(|f| f.name == "draft.md").unwrap();
    let id = old.resource.clone();
    let first = old.latest;
    drop(s);
    write_preserving_time(&file, b"new draft");
    fs::write(t.files.join("source.txt"), "new").unwrap();
    fs::write(&other, "keep").unwrap();
    let s = t.call("open", "");
    assert_eq!((s.files.len(), s.usage.versions), (3, 4));
    let changed = s.files.iter().find(|f| f.resource == id).unwrap();
    assert_eq!(changed.versions, 2);
    assert_eq!(contents(&t.dir, first).unwrap(), b"old draft");
    assert_eq!(contents(&t.dir, changed.latest).unwrap(), b"new draft");
    for event in &s.entries[..2] {
        assert!(event.detail.starts_with("重开后发现"), "{}", event.detail);
        assert!(event.session.is_empty());
    }
    assert_eq!(t.call("open", "").entries.len(), s.entries.len());
    let stage = t.files.join(".draft-saving");
    fs::write(&stage, b"atomic-1").unwrap();
    fs::rename(&stage, &file).unwrap();
    let s = t.call("open", "");
    assert_eq!(s.usage.versions, 5);
    assert_eq!(s.entries[0].resource, id);
    assert_eq!(s.entries[0].parent, changed.hash);
    fs::write(&stage, b"atomic-1").unwrap();
    fs::rename(&stage, &file).unwrap();
    assert_eq!(t.call("open", "").entries.len(), s.entries.len());
    assert_eq!(t.call("verify", "").usage.versions, 5);
}

#[test]
fn opening_legacy_project_honors_opt_out_and_recovers_from_lost_access() {
    let t = Case::new();
    let file = t.files.join("old.md");
    fs::write(&file, "before").unwrap();
    t.bind();
    t.db()
        .execute(
            "UPDATE settings SET v=? WHERE k='policy'",
            [r#"{"mode":"versions","exclude":"","quota":0}"#],
        )
        .unwrap();
    write_preserving_time(&file, b"edited");
    assert_eq!(t.call("open", "").usage.versions, 2);
    t.call("policy", json!({"mode":"versions","automatic":false}));
    fs::write(&file, "opted out").unwrap();
    let paused = t.call("open", "");
    assert_eq!(paused.usage.versions, 2);
    assert!(!paused.policy.automatic);
    t.call("policy", json!({"mode":"versions","automatic":true}));
    let other = t.base.join("unmounted");
    fs::rename(&t.files, &other).unwrap();
    let gap = t.call("open", "");
    assert!(!gap.message.is_empty());
    assert_eq!(t.call("list", "").workspace_issue, gap.message);
    assert_eq!(gap.entries[0].kind, "coverage.gap");
    assert_eq!(gap.files.len(), 1);
    assert_eq!(gap.entries.len(), t.call("open", "").entries.len());
    fs::rename(&other, &t.files).unwrap();
    let ok = t.call("open", "");
    assert_eq!(ok.entries[0].kind, "coverage.resumed");
    assert!(ok.message.is_empty());
    assert!(ok.workspace_issue.is_empty());
}

#[test]
fn returning_to_an_already_watched_project_rechecks_content() {
    let t = Case::new();
    let file = t.files.join("draft.txt");
    fs::write(&file, "one").unwrap();
    t.bind();
    let mut worker = Background::default();
    let mut p = Project {
        dir: t.dir.clone(),
        ..Default::default()
    };
    let wait = |worker: &mut Background, p: &Project, expected| {
        let start = Instant::now();
        loop {
            for update in worker.poll(vec![p.clone()], false) {
                assert!(update.warning.is_empty(), "{}", update.warning);
            }
            if t.call("list", "").usage.versions == expected {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "No refresh for {expected} versions"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    worker.poll(vec![p.clone()], false);
    let start = Instant::now();
    while !t
        .db()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE k='verified')",
            [],
            |r| r.get::<_, bool>(0),
        )
        .unwrap()
    {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(50));
    }
    write_preserving_time(&file, b"two");
    p.refresh = "selected".into();
    wait(&mut worker, &p, 2);
    write_preserving_time(&file, b"tri");
    worker.poll(vec![p.clone()], true);
    wait(&mut worker, &p, 3);
    drop(worker);
    assert_eq!(t.call("open", "").usage.versions, 3);
}

#[test]
fn legacy_manifest_retains_the_previous_bytes_and_real_discovery_time() {
    let t = Case::new();
    let folder = t.files.canonicalize().unwrap();
    let db = t.db();
    db.execute_batch("CREATE TABLE settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);
        CREATE TABLE events(id INTEGER PRIMARY KEY AUTOINCREMENT,time TEXT,kind TEXT,name TEXT,hash TEXT,parent TEXT,detail TEXT);
        CREATE TABLE files(name TEXT PRIMARY KEY,hash TEXT,stamp TEXT,identity TEXT);
        CREATE TABLE objects(hash TEXT PRIMARY KEY,base TEXT,prefix INTEGER,suffix INTEGER,depth INTEGER,data BLOB,encoded INTEGER,bytes INTEGER);").unwrap();
    db.execute(
        "INSERT INTO settings VALUES('root',?)",
        [folder.to_str().unwrap()],
    )
    .unwrap();
    let hash = sha256(b"first");
    db.execute(
        "INSERT INTO objects VALUES(?,'',0,0,0,?,0,5)",
        rusqlite::params![&hash, b"first".as_slice()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO events VALUES(1,'2026-12-19T01:00:00Z','file.added','lesson.md',?,'','')",
        [&hash],
    )
    .unwrap();
    db.execute(
        "INSERT INTO files VALUES('lesson.md',?,'legacy','')",
        [&hash],
    )
    .unwrap();
    drop(db);
    fs::write(folder.join("lesson.md"), "final").unwrap();
    fs::write(folder.join("extra.txt"), "notes").unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    let state = t.call("open", "");
    assert_eq!(state.usage.versions, 3);
    let v = state
        .entries
        .iter()
        .find(|e| e.kind == "version.saved")
        .unwrap();
    assert_eq!(v.parent, hash);
    assert_eq!(v.resource, "legacy:lesson.md");
    assert!(
        chrono::DateTime::parse_from_rfc3339(&v.time)
            .unwrap()
            .timestamp_millis()
            >= now
    );
    assert!(v.detail.starts_with("重开后发现"));
    assert!(v.session.is_empty());
    assert_eq!(contents(&t.dir, 1).unwrap(), b"first");
    assert_eq!(contents(&t.dir, v.id).unwrap(), b"final");
    assert_eq!(t.call("open", "").entries.len(), 3);
    assert_eq!(t.call("verify", "").usage.versions, 3);
}

#[test]
fn reopened_additions_and_edits_match_sha256_and_pass_verify() {
    let t = Case::new();
    let a = t.files.join("a.md");
    let b = t.files.join("b.md");
    fs::write(&a, "before-A").unwrap();
    fs::write(&b, "before-B").unwrap();
    let s = t.bind();
    let a_id = s.files.iter().find(|f| f.name == "a.md").unwrap().resource.clone();
    let b_id = s.files.iter().find(|f| f.name == "b.md").unwrap().resource.clone();
    drop(s);
    // Offline edit + offline addition while the app is closed.
    fs::write(&a, "after-A offline edit").unwrap();
    fs::write(t.files.join("c.md"), "added while closed").unwrap();
    let s = t.call("open", "");
    for (id, expected) in [
        (&a_id, &b"after-A offline edit"[..]),
        (&b_id, &b"before-B"[..]),
    ] {
        let f = s.files.iter().find(|f| &f.resource == id).unwrap();
        let latest = s.entries.iter().find(|e| e.resource == *id && !e.hash.is_empty()).unwrap();
        let bytes = contents(&t.dir, f.latest).unwrap();
        assert_eq!(bytes, expected);
        assert_eq!(format!("{:x}", sha2::Sha256::digest(&bytes)), latest.hash);
    }
    let c = s.files.iter().find(|f| f.name == "c.md").unwrap();
    let c_bytes = contents(&t.dir, c.latest).unwrap();
    assert_eq!(c_bytes, b"added while closed");
    let verified = t.call("verify", "");
    assert!(verified.message.contains("已校验"), "{}", verified.message);
}
