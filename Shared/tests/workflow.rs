use essay_history::run;
use std::{fs, io::Write, path::PathBuf};
struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn full_workflow() {
    let temp = Fixture(std::env::temp_dir().join(format!(
        "essay-test-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    )));
    let db = temp.0.join("projects/test");
    let root = temp.0.join("linked");
    fs::create_dir_all(&db).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(db.join("project.json"),r#"{"id":"x","title":"Essay","interval":1,"frames":[],"seconds":60,"counts":[0,0,0,0],"apps":{},"deleted":[]}"#).unwrap();
    let source = root.join("草稿.md");
    fs::write(&source, "old\nsecond").unwrap();
    fs::write(root.join("copy.md"), "old\nsecond").unwrap();
    let start = run(&db, "bind", root.to_str().unwrap()).unwrap();
    assert_eq!(start.entries[0].hash, start.entries[1].hash);
    fs::write(&source, "new\nsecond").unwrap();
    let state = run(&db, "rescan", "").unwrap();
    assert_eq!(state.entries[0].kind, "version.saved");
    let diff = run(&db, "diff", &state.entries[0].id.to_string()).unwrap();
    assert_eq!(diff.changes.len(), 1);
    assert_eq!(
        diff.changes[0].runs[0].kind,
        essay_history::EditKind::Replace
    );
    assert_eq!(diff.changes[0].runs[0].before.as_deref(), Some("old"));
    assert_eq!(diff.preview, "第 1 段 · 【改为 new】\n");
    let dest = temp.0.join("copy.md");
    let cmd = format!("{}\n{}", start.entries[0].id, dest.display());
    run(&db, "restore", &cmd).unwrap();
    assert_eq!(fs::read_to_string(dest).unwrap(), "old\nsecond");
    assert!(run(
        &db,
        "restore",
        &format!("{}\n{}", start.entries[0].id, source.display())
    )
    .is_err());
    assert_eq!(fs::read_to_string(&source).unwrap(), "new\nsecond");
    fs::rename(&source, root.join("new.md")).unwrap();
    assert_eq!(
        run(&db, "scan", "").unwrap().entries[0].kind,
        "file.renamed"
    );
    fs::remove_file(root.join("new.md")).unwrap();
    assert_eq!(
        run(&db, "scan", "").unwrap().entries[0].kind,
        "file.deleted"
    );
    run(&db, "unbind", "").unwrap();
    let doc = temp.0.join("draft.docx");
    let mut zip = zip::ZipWriter::new(fs::File::create(&doc).unwrap());
    zip.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(b"<w:document><w:p><w:r><w:t>Hello</w:t></w:r><w:r><w:t> world</w:t></w:r></w:p></w:document>").unwrap();
    zip.finish().unwrap();
    let r = run(&db, "reference", doc.to_str().unwrap()).unwrap();
    assert!(run(&db, "diff", &r.entries[0].id.to_string())
        .unwrap()
        .preview
        .contains("Hello world"));
    assert_eq!(
        run(&db, "search", "WORLD").unwrap().hits,
        vec![r.entries[0].id]
    );
    run(&db, "link", "https://example.org").unwrap();
    run(&db, "declare", "edited").unwrap();
    run(&db, "verify", "").unwrap();
    let archive = temp.0.join("export.zip");
    run(&db, "archive", archive.to_str().unwrap()).unwrap();
    let imported = run(
        db.parent().unwrap(),
        "import-mac",
        archive.to_str().unwrap(),
    )
    .unwrap();
    let copy = db.parent().unwrap().join(imported.message);
    let restored = run(&copy, "list", "").unwrap();
    assert!(restored.root.is_empty());
    assert!(restored.entries.iter().any(|e| e.kind == "ai.declared"));
    let mut zip = zip::ZipArchive::new(fs::File::open(archive).unwrap()).unwrap();
    assert!(zip.by_name("manifest.json").is_ok());
    assert!(zip.by_name("history.jsonl").is_ok());
    assert!(zip.by_name("history.sqlite").is_err());
}

#[test]
fn delta_recovery_and_watcher() {
    use essay_history::watch::Monitor;
    let temp = Fixture(std::env::temp_dir().join(format!(
        "essay-delta-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    )));
    let dir = temp.0.join("private/history");
    let root = temp.0.join("workspace");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir(&root).unwrap();
    let mut watch = Monitor::start(&root).unwrap();
    assert!(watch.due());
    let mut body = (0..1000).map(|i| format!("{:08}\n", i)).collect::<String>();
    let source = root.join("note.txt");
    fs::write(&source, &body).unwrap();
    run(&dir, "bind", root.to_str().unwrap()).unwrap();
    body.push_str("final");
    fs::write(&source, &body).unwrap();
    let start = std::time::Instant::now();
    while !watch.due() {
        assert!(start.elapsed().as_secs() < 8);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let state = run(&dir, "scan", "").unwrap();
    let latest = &state.entries[0];
    assert_eq!(latest.kind, "version.saved");
    let db = rusqlite::Connection::open(dir.join("history.sqlite")).unwrap();
    let depth: usize = db
        .query_row(
            "SELECT depth FROM objects WHERE hash=?",
            [&latest.hash],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(depth, 1);
    assert_eq!(
        essay_history::contents(&dir, latest.id).unwrap(),
        body.as_bytes()
    );
    db.execute("UPDATE objects SET data=x'00' WHERE hash=?", [&latest.hash])
        .unwrap();
    assert!(run(&dir, "verify", "").is_err());
    let dest = temp.0.join("damaged.txt");
    assert!(run(
        &dir,
        "restore",
        &format!("{}\n{}", latest.id, dest.display())
    )
    .is_err());
    assert!(!dest.exists());
}
