use essay_history::{contents, run, sha256, State};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
struct Case {
    base: PathBuf,
    dir: PathBuf,
    files: PathBuf,
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}
impl Case {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let base = std::env::temp_dir().join(format!(
            "essay-safety-{}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let dir = base.join("projects").join("session");
        let files = base.join("work");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir(&files).unwrap();
        fs::write(dir.join("project.json"),json!({"id":"x","title":"测试","frames":[],"interval":1,"seconds":0,"counts":[0,0,0,0],"apps":{},"deleted":[]}).to_string()).unwrap();
        Self { base, dir, files }
    }
    fn call(&self, action: &str, arg: impl ToString) -> State {
        run(&self.dir, action, &arg.to_string()).unwrap()
    }
    fn bind(&self) -> State {
        self.call("bind", self.files.display())
    }
    fn db(&self) -> Connection {
        Connection::open(self.dir.join("history.sqlite")).unwrap()
    }
    fn export(&self) -> PathBuf {
        let dest = self.base.join("project.zip");
        self.call("archive", dest.display());
        dest
    }
    fn import(&self, archive: &Path, mac: bool) -> PathBuf {
        let parent = self.dir.parent().unwrap();
        let imported = run(
            parent,
            if mac { "import-mac" } else { "import-windows" },
            archive.to_str().unwrap(),
        )
        .unwrap();
        parent.join(imported.message)
    }
}
#[test]
fn indexed_files_exclusions_offline_and_new_directory_at_same_name() {
    let t = Case::new();
    let draft = t.files.join("草稿.md");
    fs::write(&draft, "private text").unwrap();
    fs::create_dir(t.files.join("私人")).unwrap();
    fs::write(t.files.join("私人/hidden.md"), "sensitive").unwrap();
    fs::write(t.files.join("extra.jpg"), "skip").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&draft, t.files.join("redirect.md")).unwrap();
    let s = t.call(
        "connect",
        json!({"path":t.files,"policy":{"mode":"index","exclude":"私人, *.jpg","quota":2}}),
    );
    assert_eq!(s.files.len(), 1);
    assert_eq!(s.usage.objects, 0);
    assert!(s.files[0].hash.is_empty());
    let resource = &s.files[0].resource;
    let s = t.call("file-policy", format!("{resource}\nversions"));
    assert_eq!(s.usage.versions, 1);
    assert_eq!(
        contents(&t.dir, s.files[0].latest).unwrap(),
        b"private text"
    );
    fs::rename(&t.files, t.base.join("moved")).unwrap();
    let gap = t.call("scan", "my-session");
    assert_eq!(gap.entries[0].kind, "coverage.gap");
    assert_eq!(gap.entries[0].session, "my-session");
    assert_eq!(gap.files.len(), 1);
    assert_eq!(
        gap.entries.len(),
        t.call("scan", "my-session").entries.len()
    );
    fs::create_dir(&t.files).unwrap();
    fs::write(&draft, "different user").unwrap();
    // Same canonical path is still the associated folder: refresh identity and
    // reconcile real content instead of starving scans with a directory error.
    let replacement = t.call("scan", "s2");
    assert!(!replacement.message.contains("同名目录"));
    assert_eq!(replacement.usage.versions, 2);
    assert_eq!(replacement.files[0].resource, *resource);
    assert_eq!(fs::read_to_string(draft).unwrap(), "different user");
    assert_eq!(contents(&t.dir, replacement.files[0].latest).unwrap(), b"different user");
    #[cfg(unix)]
    {
        // Replacing the folder with a symlink must still be rejected as unsafe.
        fs::rename(&t.files, t.base.join("real-again")).unwrap();
        std::os::unix::fs::symlink(t.base.join("real-again"), &t.files).unwrap();
        let link_scan = t.call("scan", "s3");
        assert_eq!(link_scan.entries[0].kind, "coverage.gap");
        assert!(!t.files.symlink_metadata().unwrap().is_dir() || t.files.symlink_metadata().unwrap().file_type().is_symlink());
    }
}
#[test]
fn quota_does_not_truncate_content_or_duplicate_existing_bytes() {
    let t = Case::new();
    let mut state = 7u32;
    let bytes: Vec<u8> = (0..1_400_000)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    fs::write(t.files.join("data.pdf"), &bytes).unwrap();
    let s = t.call(
        "connect",
        json!({"path":t.files,"policy":{"mode":"versions","quota":1}}),
    );
    assert_eq!(s.usage.objects, 0);
    assert_eq!(s.usage.pending, 1);
    assert!(!s.more);
    let s = t.call("policy", json!({"mode":"versions","quota":2}));
    assert_eq!(s.usage.versions, 1);
    assert_eq!(s.usage.pending, 0);
    fs::write(t.files.join("copy.pdf"), &bytes).unwrap();
    let s = t.call("rescan", "");
    assert_eq!((s.usage.objects, s.usage.versions), (1, 2));
    assert_eq!(s.usage.logical, 2_800_000);
    assert_eq!(contents(&t.dir, s.files[0].latest).unwrap(), bytes);
}
#[test]
fn managed_copy_tracking_and_protected_recovery() {
    let t = Case::new();
    let source = t.files.join("a.md");
    fs::write(&source, "untouched").unwrap();
    assert!(run(&t.dir, "bind", t.base.to_str().unwrap()).is_err());
    assert!(t.call("managed", "").managed);
    let s = t.call("add-managed", source.display());
    assert_eq!(s.files.len(), 1);
    assert!(run(&t.dir, "add-managed", source.to_str().unwrap()).is_err());
    let copy = t.dir.join("Managed/a.md");
    fs::write(&copy, "revised").unwrap();
    let changed = t.call("scan", "working");
    assert_eq!(changed.entries[0].session, "working");
    assert_eq!(fs::read_to_string(&source).unwrap(), "untouched");
    let args = format!("{}\n{}", s.files[0].latest, copy.display());
    assert!(run(&t.dir, "restore", &args).is_err());
    assert_eq!(fs::read_to_string(copy).unwrap(), "revised");
    assert!(t.call("unbind", "").root.is_empty());
    assert_eq!(t.call("list", "").usage.versions, 2);
}
#[test]
fn deltas_pins_associations_and_stale_cleanup_preview() {
    let t = Case::new();
    let path = t.files.join("draft.txt");
    let original = (0..3000)
        .map(|i| format!("entry {i}\n"))
        .collect::<String>();
    fs::write(&path, &original).unwrap();
    let a = t.bind().files[0].latest;
    let mut ids = vec![a];
    for i in 1..=12 {
        fs::write(&path, format!("{original}step {i}")).unwrap();
        ids.push(t.call("rescan", "").files[0].latest);
    }
    assert!(t.call("list", "").usage.deltas > 0);
    let diff = t.call("diff", format!("{}\n{}", ids[11], ids[3]));
    assert_eq!(diff.preview, "第 3001 段 · step 【改为 11】\n");
    assert_eq!(diff.changes[0].runs[1].before.as_deref(), Some("3"));
    let reverse = t.call("diff", format!("{}\n{}", ids[3], ids[11]));
    assert_eq!(reverse.preview, "第 3001 段 · step 【改为 3】\n");
    let r = t.call("link", "https://example.org/source").sources[0].id;
    t.call("associate", format!("{r}\n{}", ids[4]));
    t.call("pin", a);
    let preview = t.call("estimate", 2);
    assert_eq!(preview.usage.expiring, 9);
    t.call("detach", format!("{r}\n{}", ids[4]));
    assert!(run(&t.dir, "prune", &format!("2\n{}", preview.token)).is_err());
    let next = t.call("estimate", 2);
    assert_eq!(next.usage.expiring, 10);
    let result = t.call("prune", format!("2\n{}", next.token));
    assert_eq!(result.usage.versions, 3);
    assert_eq!(contents(&t.dir, a).unwrap(), original.as_bytes());
    assert_eq!(
        contents(&t.dir, ids[12]).unwrap(),
        format!("{original}step 12").as_bytes()
    );
    assert!(contents(&t.dir, ids[4]).is_err());
    t.call("verify", "");
    let restored = t.import(&t.export(), true);
    assert_eq!(
        contents(&restored, ids[12]).unwrap(),
        format!("{original}step 12").as_bytes()
    );
    assert!(run(&restored, "verify", "")
        .unwrap()
        .entries
        .iter()
        .any(|e| e.id == a && e.pinned));
}
#[test]
fn sources_citations_page_text_and_docx_revisions_round_trip() {
    let t = Case::new();
    let path = t.files.join("论文.docx");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    zip.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(br#"<w:document><w:p><w:del><w:r><w:t>deleted idea</w:t></w:r></w:del><w:r><w:t>Kept</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>table</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:document>"#).unwrap();
    zip.finish().unwrap();
    let v = t.bind().files[0].latest;
    let id = t.call("collect", v).sources[0].id;
    let diff = t.call("diff", id);
    assert!(diff.preview.contains("table") && !diff.preview.contains("deleted idea"));
    t.call(
        "citation",
        format!(
            "{id}\n{}",
            json!({"title":"A source","author":"Chen","date":"2026","url":"https://example.org"})
        ),
    );
    t.call("associate", format!("{id}\n{v}"));
    t.call("note", format!("{id}\n本地资料"));
    t.call(
        "pages",
        format!(
            "{id}\n{}",
            json!([{"page":2,"source":"ocr","text":"Only OCR text"}])
        ),
    );
    t.call(
        "annotation",
        format!("{id}\n{}", json!({"page":2,"text":"校对","selected":"A"})),
    );
    for word in ["Chen", "only ocr", "校对", "本地资料", "kept"] {
        assert_eq!(t.call("search", word).hits, vec![id]);
    }
    assert!(t.call("search", "deleted idea").hits.is_empty());
    let dir = t.import(&t.export(), false);
    let restored = run(&dir, "read-pages", &id.to_string()).unwrap();
    assert_eq!(restored.pages[0].page, 2);
    assert_eq!(restored.sources[0].related, vec![v]);
    assert_eq!(restored.sources[0].notes, 2);
    assert!(restored.root.is_empty());
    t.call("remove-reference", format!("{id}\n"));
    assert!(t.call("search", "only ocr").hits.is_empty());
    assert_eq!(t.call("verify", "").usage.versions, 1);
}
#[test]
fn manifest_and_screenshot_corruption_are_rejected() {
    let t = Case::new();
    let image = b"\xff\xd8\xff\xe0synthetic";
    let path = t.dir.join("x.jpg");
    fs::write(&path, image).unwrap();
    let mut p: Value =
        serde_json::from_slice(&fs::read(t.dir.join("project.json")).unwrap()).unwrap();
    let frame = json!({"file":"x.jpg","sha256":sha256(image),"time":"2026-12-12T12:00:00+08:00","session":"old-id","included":true,"note":""});
    p["frames"] = json!([frame, frame]);
    p["events"] = json!([{"id":"test","kind":"session.started","time":"2026-12-12T12:00:00+08:00","session":"old-id","detail":""}]);
    p["appUsageTrackingAuthorized"] = json!(true);
    p["linkedTaskTitle"] = json!("private task");
    fs::write(t.dir.join("project.json"), p.to_string()).unwrap();
    t.call("verify", "");
    let archive = t.export();
    let mac = t.import(&archive, true);
    let mp: Value = serde_json::from_slice(&fs::read(mac.join("project.json")).unwrap()).unwrap();
    assert_eq!(mp["frames"][0]["session"], mp["events"][0]["session"]);
    assert_eq!(mp["frames"][0]["capturedAt"], "2026-12-12T04:00:00Z");
    assert_eq!(fs::read_dir(mac.join("frames")).unwrap().count(), 1);
    assert!(mp["appUsageTrackingAuthorized"].is_null() && mp["linkedTaskTitle"].is_null());
    let mut original = zip::ZipArchive::new(fs::File::open(&archive).unwrap()).unwrap();
    let path2 = t.base.join("bad.zip");
    let mut altered = zip::ZipWriter::new(fs::File::create(&path2).unwrap());
    for i in 0..original.len() {
        let mut entry = original.by_index(i).unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        if entry.name() == "frames/x.jpg" {
            bytes.push(1);
        }
        altered
            .start_file(entry.name(), zip::write::SimpleFileOptions::default())
            .unwrap();
        altered.write_all(&bytes).unwrap();
    }
    altered.finish().unwrap();
    let dir = t.dir.parent().unwrap();
    let before = fs::read_dir(dir).unwrap().count();
    assert!(run(dir, "import-windows", path2.to_str().unwrap()).is_err());
    assert_eq!(before, fs::read_dir(dir).unwrap().count());
    fs::write(&path, "damaged").unwrap();
    assert!(run(&t.dir, "verify", "").is_err());
    let output = t.base.join("unsaved.zip");
    assert!(run(&t.dir, "archive", output.to_str().unwrap()).is_err());
    assert!(!output.exists());
}
#[test]
fn legacy_database_is_migrated_and_event_mutation_detected() {
    let t = Case::new();
    let db = t.db();
    db.execute_batch("CREATE TABLE events(id INTEGER PRIMARY KEY AUTOINCREMENT,time TEXT,kind TEXT,name TEXT,hash TEXT,parent TEXT,detail TEXT);
        INSERT INTO events VALUES(1,'2026-11-18T09:00:00Z','ai.declared','','','','old');").unwrap();
    drop(db);
    let s = t.call("verify", "");
    assert_eq!(s.entries[0].detail, "old");
    assert_eq!(s.entries[0].digest.len(), 64);
    t.db()
        .execute("UPDATE events SET detail='mutated' WHERE id=1", [])
        .unwrap();
    assert!(run(&t.dir, "verify", "").is_err());
    assert!(run(
        &t.dir,
        "archive",
        t.base.join("blocked.zip").to_str().unwrap()
    )
    .is_err());
}

#[test]
fn paragraph_cache_migration_and_redaction_before_markup() {
    let t = Case::new();
    let path = t.files.join("草稿.md");
    fs::write(&path, "Project PRIVATE\n起初文本").unwrap();
    let first = t.bind().files[0].latest;
    fs::write(&path, "Project PRIVATE-23\n起初的文本").unwrap();
    let next = t.call("rescan", "").files[0].latest;
    let expected = t.call("diff", next);
    assert_eq!(expected.changes.len(), 2);
    assert_eq!(expected.changes[0].added, 3);
    // Simulate a project with the old, compressed line-cache format.
    let legacy = zstd::encode_all(br#"["legacy",[]]"#.as_slice(), 1).unwrap();
    t.db()
        .execute("UPDATE diff_cache SET version=2,content=?", [legacy])
        .unwrap();
    let migrated = t.call("diff", next);
    assert_eq!(migrated.preview, expected.preview);
    assert_eq!(migrated.changes[1].runs[1].text, "的");
    let report = t.call("report-diff", format!("{next}\n{first}\nprivate-23"));
    assert!(!report.preview.contains("PRIVATE") && !report.preview.contains("23"));
    assert!(report.preview.contains("已隐藏段落") && report.preview.contains("起初【+的】文本"));
    assert!(report.changes.is_empty() && report.entries.is_empty());
    assert_eq!(
        t.call("report-diff", first).preview,
        "未选择两个版本，不附正文。"
    );
    assert_eq!(t.call("diff", next).preview, expected.preview);
    let plain = t.call("diff", format!("{next}\n0"));
    assert_eq!(plain.preview, "Project PRIVATE-23\n起初的文本\n");
    assert_eq!(
        contents(&t.dir, first).unwrap(),
        "Project PRIVATE\n起初文本".as_bytes()
    );
}

#[test]
fn docx_runs_are_joined_before_comparing_and_binary_files_stay_snapshots() {
    let t = Case::new();
    let doc = t.files.join("论文.docx");
    let save = |first: &str, second: &str| {
        let mut zip = zip::ZipWriter::new(fs::File::create(&doc).unwrap());
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        write!(zip,"<w:document><w:p><w:r><w:t>{first}</w:t></w:r><w:r><w:t>{second}</w:t></w:r></w:p><w:p><w:r><w:t>下一段</w:t></w:r></w:p></w:document>").unwrap();
        zip.finish().unwrap();
    };
    save("请输出那段", "内容的 prompt。");
    t.bind();
    save("请输出", "这段内容的 prompt。");
    let d = t.call("diff", t.call("rescan", "").files[0].latest);
    assert_eq!(d.changes.len(), 1);
    assert_eq!(d.changes[0].replacements, 1);
    assert_eq!(d.changes[0].runs[1].text, "这");
    assert_eq!(d.changes[0].runs[1].before.as_deref(), Some("那"));
    assert_eq!(d.preview.matches("prompt").count(), 1);
    assert!(!d.preview.contains("下一段"));
    fs::write(t.files.join("sample.pdf"), b"%PDF").unwrap();
    let pdf = t
        .call("rescan", "")
        .files
        .into_iter()
        .find(|f| f.name == "sample.pdf")
        .unwrap();
    let d = t.call("diff", pdf.latest);
    assert!(d.changes.is_empty() && d.preview.contains("原件快照"));
}

#[path = "cases/activity.rs"]
mod activity;

#[path = "cases/reopen.rs"]
mod reopen;
