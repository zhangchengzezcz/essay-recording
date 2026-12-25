use super::*;
use essay_history::{catalog::CATALOG, evidence};
use image::{Rgb, RgbImage};
fn observation(name: &str, origin: &str, start: i64, seconds: i64) -> Value {
    let when = |x| chrono::DateTime::from_timestamp(x, 0).unwrap().to_rfc3339();
    json!({"session":"A721","observation":{"tool":name,"source":origin,"rule":CATALOG.revision,
        "started":when(start),"ended":when(start+seconds),"ms":seconds*1000}})
}
#[test]
fn unconfirmed_multi_purpose_foreground_and_correction() {
    let t = Case::new();
    t.call("ai-visit", observation("ChatGPT", "desktop", 0, 360));
    let web = t
        .call("ai-visit", observation("ChatGPT", "web", 360, 120))
        .entries[0]
        .id;
    t.call("ai-visit", observation("DeepSeek", "web", 480, 180));
    let cursor = t
        .call("ai-visit", observation("Cursor", "desktop", 660, 13))
        .entries[0]
        .id;
    let s = t.call("ai-visit", observation("Antigravity", "desktop", 673, 19));
    assert_eq!(s.activity.totals.len(), 4);
    assert_eq!(s.activity.totals[0].ms, 480_000);
    assert_eq!(s.activity.totals[0].count, 2);
    assert_eq!(s.activity.review.len(), 5);
    assert!(s.activity.review[..2]
        .iter()
        .all(|r| r.tool == "ChatGPT" && r.total_ms == 480000 && r.note == 0));
    assert!(s.activity.notes.is_empty() && s.activity.visits.iter().all(|v| v.status == "pending"));
    let appendix = s
        .activity
        .visits
        .iter()
        .map(|v| (v.id, v.note))
        .collect::<Vec<_>>();
    let selection = json!({"appendix":appendix});
    let text = t.call("report", &selection).report.text();
    assert!(text.contains("未确认") && text.contains("Antigravity") && text.contains("Cursor"));
    let next=t.call("ai-note",json!({"statement":{"visit":cursor,"status":"used","purpose":"表格制作","markdown":"核实列名。"}}));
    assert!(run(&t.dir, "report", &selection.to_string()).is_err());
    let note = &next.activity.notes[0];
    assert_eq!(note.statement.tool, "Cursor");
    let selected = t
        .call("report", json!({"notes":[{"id":note.id,"text":true}]}))
        .report
        .text();
    assert!(
        selected.contains("表格制作")
            && !selected.contains("13 秒")
            && !selected.contains("ChatGPT")
    );
    let s = t.call(
        "ai-note",
        json!({"statement":{"visit":web,"status":"mistake"}}),
    );
    assert_eq!(s.activity.totals[0].ms, 360000);
    assert_eq!(s.activity.totals[0].count, 1);
    assert_eq!(s.activity.visits.len(), 5);
    assert_eq!(s.activity.review.len(), 4);
    assert!(s.activity.review.iter().all(|r| r.visit != web));
    let bad = s.activity.notes[0].id;
    assert!(run(
        &t.dir,
        "report",
        &json!({"notes":[{"id":bad,"time":true}]}).to_string()
    )
    .is_err());
    let s = t.call(
        "ai-note",
        json!({"prior":bad,"statement":{"visit":web,"status":"browsed"}}),
    );
    assert_eq!(s.activity.totals[0].ms, 480000);
    let report = t
        .call(
            "report",
            json!({"appendix":s.activity.visits.iter().map(|v|(v.id,v.note)).collect::<Vec<_>>()}),
        )
        .report
        .text();
    assert!(
        report.contains("只是浏览") && report.contains("使用了 AI") && !report.contains("核实列名")
    );
    assert!(run(
        &t.dir,
        "ai-visit",
        &observation("Unknown", "desktop", 10, 10).to_string()
    )
    .is_err());
}

#[test]
fn specific_revision_and_version_without_implicit_text_or_logs() {
    let t = Case::new();
    let file = t.files.join("私密文件.md");
    fs::write(&file, "私密旧稿\n短句。").unwrap();
    let one = t.bind().files[0].latest;
    fs::write(&file, "新稿\n短句。").unwrap();
    let two = t.call("rescan", "").files[0].latest;
    let renamed = t.files.join("新文件名.md");
    fs::rename(&file, &renamed).unwrap();
    t.call("rescan", "");
    fs::write(&renamed, "新稿\n更短。").unwrap();
    let three = t.call("rescan", "").files[0].latest;
    let legacy = t.call("declare", "原说明").entries[0].id;
    t.call("declare", "另一条声明");
    let s=t.call("ai-note",json!({"prior":legacy,"statement":{"status":"used","tool":"Gemini","version":two,
        "markdown":"## 取舍\n我把问题改成了[开放提问](file:///tmp/PRIVATE)。\n\n![alt](https://SECRET)\n\n<script>ALERT</script>",
        "excerpt":"这是节选"}}));
    let id = s.activity.notes[0].id;
    assert_eq!(s.activity.notes[0].revision, 2);
    assert!(!s.activity.note(legacy).unwrap().current);
    t.call(
        "ai-note",
        json!({"prior":id,"statement":{"status":"used","tool":"Gemini","markdown":"更晚的编辑"}}),
    );
    t.call(
        "ai-note",
        json!({"prior":legacy,"statement":{"status":"manual","markdown":"分支"}}),
    );
    let body=t.call("report",json!({"notes":[{"id":id,"text":true}],"versions":[two],"sessions":false,"events":[["not-a-time","session.paused"]]}));
    let text = body.report.text();
    for word in [
        "原说明",
        "另一条声明",
        "私密",
        "短句",
        "更晚",
        "节选内容",
        "这是节选",
        "分支",
        "PRIVATE",
        "SECRET",
        "ALERT",
        "alt",
        "暂停",
        "未分享",
        "新文件名",
        "第 1 版",
    ] {
        assert!(!text.contains(word), "{word} was visible in {text}");
    }
    assert!(text.contains("第 2 版") && text.contains("开放提问"));
    assert!(body.entries.is_empty() && body.activity.notes.is_empty());
    for denied in [
        json!({}),
        json!({"versions":[two],"diffs":true}),
        json!({"sessions":true}),
        json!({"notes":[{"id":id}]}),
    ] {
        assert!(run(&t.dir, "report", &denied.to_string()).is_err());
    }
    let text = t
        .call(
            "report",
            json!({"versions":[one,two],"diffs":true,"redactions":"私密"}),
        )
        .report;
    assert!(!serde_json::to_string(&text).unwrap().contains("私密旧稿"));
    let preview = t.call("estimate", "1");
    t.call("prune", format!("1\n{}", preview.token));
    let after = t
        .call(
            "report",
            json!({"versions":[two,three],"notes":[{"id":id,"version":true,"excerpt":true}]}),
        )
        .report
        .text();
    assert!(after.contains("第 2 版") && after.contains("第 3 版") && after.contains("这是节选"));
    assert!(!after.contains("开放提问"));
    assert!(contents(&t.dir, two).is_ok() && contents(&t.dir, one).is_err());
    let restore = t.import(&t.export(), true);
    let reloaded = run(&restore, "list", "").unwrap();
    assert_eq!(
        reloaded
            .entries
            .iter()
            .find(|e| e.id == two)
            .unwrap()
            .ordinal,
        Some(2)
    );
    assert_eq!(reloaded.activity.notes.len(), 5);
    assert_eq!(
        reloaded.activity.notes.iter().filter(|n| n.current).count(),
        3
    );
    assert_eq!(
        fs::read_dir(&t.dir)
            .unwrap()
            .filter(|p| p
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("before-activity"))
            .count(),
        1
    );
}

#[test]
fn sanitized_attachment_order_missing_data_and_archive() {
    let t = Case::new();
    let src = t.base.join("SENSITIVE_SOURCE.png");
    RgbImage::from_fn(100, 80, |x, _| {
        if x < 20 {
            Rgb([252, 0, 0])
        } else {
            Rgb([255, 255, 255])
        }
    })
    .save(&src)
    .unwrap();
    let mut bytes = fs::read(&src).unwrap();
    bytes.extend(b"EXIF-SENSITIVE");
    let origin = essay_history::sha256(&bytes);
    let photo = json!({"origin":origin,"data":evidence::encode(&bytes),"crop":[0.2,0.0,1.0,1.0],"masks":[[0.5,0.0,0.9,1.0]]});
    let draft =
        json!({"statement":{"tool":"Antigravity","status":"manual"},"pictures":[photo,photo]});
    let s = t.call("ai-note", &draft);
    let n = &s.activity.notes[0];
    assert_eq!(s.usage.objects, 1);
    assert!(s.activity.protected.contains(&origin));
    assert!(!s.activity.legacy_pictures);
    let (a, b) = (n.images[0], n.images[1]);
    assert_ne!(a, b);
    let clean = contents(&t.dir, a).unwrap();
    assert!(!String::from_utf8_lossy(&clean).contains("EXIF-SENSITIVE"));
    let image = evidence::decode(&clean).unwrap();
    assert_eq!(image.dimensions(), (80, 80));
    assert!(!image.pixels().any(|p| p[0] == 252));
    assert_eq!(image.get_pixel(41, 20).0, [30, 30, 30]);
    let second=t.call("ai-note",json!({"prior":n.id,"statement":{"status":"manual","markdown":"不选的内容"},"pictures":[{"id":b},{"id":a}]}));
    let second_id = second.activity.notes[0].id;
    let choice = json!({"notes":[{"id":second_id,"images":[a,b]}]}).to_string();
    let report = t.call("report", &choice).report;
    assert_eq!(report.pictures[0].id, b);
    assert!(!report.text().contains("不选的内容"));
    let bytes_before = fs::read(&src).unwrap();
    assert_eq!(bytes_before, &bytes[..bytes_before.len()]);
    let imported = t.import(&t.export(), false);
    assert_eq!(contents(&imported, b).unwrap(), clean);
    let imported_state = run(&imported, "list", "").unwrap();
    assert!(imported_state.activity.protected.contains(&origin));
    let mut selection = json!({
        "frames": ["2026-12-20T05:11:00Z", "2026-12-20T05:12:00Z"],
        "frame_hashes": [origin, origin],
        "originals": [0]
    });
    assert!(run(&imported, "report-pair", &selection.to_string()).is_err());
    selection["originals"] = json!([0, 1]);
    let explicit = run(&imported, "report-pair", &selection.to_string()).unwrap();
    assert_eq!(explicit.report.pictures.len(), 2);
    selection["frame_hashes"] = json!([]);
    assert!(run(&imported, "report-pair", &selection.to_string()).is_err());
    assert!(run(&imported, "verify", "").is_ok());
    assert!(run(
        &t.dir,
        "ai-note",
        &json!({"statement":{"status":"manual"},"pictures":[photo,{"data":"invalid"}]}).to_string()
    )
    .is_err());
    assert_eq!(t.call("list", "").activity.notes.len(), 2);
    t.db().execute("UPDATE objects SET data=X'00'", []).unwrap();
    assert!(run(&t.dir, "report", &choice).is_err() && run(&t.dir, "verify", "").is_err());
}

#[test]
fn only_student_can_declare_no_ai() {
    let t = Case::new();
    let s = t.call("ai-note", json!({"statement":{"status":"none"}}));
    let id = s.activity.notes[0].id;
    let text = t
        .call("report", json!({"notes":[{"id":id,"text":true}]}))
        .report
        .text();
    assert!(text.contains("学生自述") && text.contains("未使用 AI"));
    let ordinary = t
        .call(
            "report",
            json!({"sessions":true,"events":[["2026-12-19T09:12:43Z","session.started"]]}),
        )
        .report
        .text();
    assert!(!ordinary.contains("AI") && ordinary.contains("开始记录"));
}
#[test]
fn startup_catches_same_size_same_timestamp_edit_and_watches_inactive_projects() {
    use essay_history::monitor::{Background, Project};
    let t = Case::new();
    let file = t.files.join("background.txt");
    fs::write(&file, "draft one").unwrap();
    t.bind();
    let time = file.metadata().unwrap().modified().unwrap();
    fs::write(&file, "draft two").unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(time)
        .unwrap();
    assert_eq!(t.call("scan", "").usage.versions, 1);
    let mut watch = Background::default();
    let p = Project {
        dir: t.dir.clone(),
        ..Default::default()
    };
    let wait = |watch: &mut Background, expected| {
        let start = std::time::Instant::now();
        loop {
            let notifications = watch.poll(vec![p.clone()], false);
            for n in notifications {
                assert!(n.warning.is_empty(), "{}", n.warning);
            }
            let s = t.call("list", "");
            if s.usage.versions == expected {
                return s;
            }
            assert!(
                start.elapsed().as_secs() < 10,
                "expected {expected} versions"
            );
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    };
    let s = wait(&mut watch, 2);
    assert_eq!(s.entries[0].detail, "重开后发现 · 时间为发现时间");
    assert!(s.entries[0].session.is_empty());
    fs::write(&file, "third draft").unwrap();
    let s = wait(&mut watch, 3);
    assert_eq!(s.entries[0].detail, "后台检查时发现");
    drop(watch);
    let mut paused = Background::default();
    t.call("policy", json!({"mode":"versions","automatic":false}));
    fs::write(&file, "not until enabled").unwrap();
    paused.poll(vec![p], true);
    drop(paused);
    assert_eq!(t.call("list", "").usage.versions, 3);
    assert_eq!(fs::read_to_string(file).unwrap(), "not until enabled");
}
#[test]
fn bilingual_deletion_audit_counts_frames_not_visits_and_respects_edges() {
    let t = Case::new();
    let a = t.call("ai-visit", observation("Cursor", "desktop", 60, 60));
    let v = a.activity.visits[0].id;
    let note=t.call("ai-note",json!({"statement":{"visit":v,"status":"used","purpose":"表格制作","markdown":"学生原文，不擅自翻译"},"include":true}));
    assert_eq!(note.prepared, vec![note.activity.notes[0].id]);
    let options = json!({"retained":3,"frames":["1970-01-01T00:00:20Z","1970-01-01T00:00:25Z"],"deleted":["1970-01-01T00:01:01Z","1970-01-01T08:01:01+08:00","1970-01-01T00:02:00Z"],"notes":[{"id":note.prepared[0],"text":true} ]});
    let s = t.call("report-pair", &options);
    let cn = s.report.text();
    let en = s.english.text();
    assert!(
        cn.contains("未附 1 张") && cn.contains("已删除 3 张") && cn.contains("2 张的原截图时间")
    );
    assert!(
        en.contains("Omitted 1")
            && en.contains("Deleted 3")
            && en.contains("Time overlap")
            && en.contains("Spreadsheet work")
    );
    assert!(cn.contains("学生原文") && en.contains("学生原文"));
    assert_eq!(s.report.pictures.len(), s.english.pictures.len());
    let mistake = t.call(
        "ai-note",
        json!({"prior":note.prepared[0],"statement":{"visit":v,"status":"mistake"}}),
    );
    assert!(mistake.prepared.is_empty());
    let result = t.call("report-pair", json!({"deleted":["1970-01-01T00:01:01Z"]}));
    assert!(
        !result.english.text().contains("Cursor") && result.english.text().contains("No eligible")
    );
}

#[test]
fn teacher_scope_both_languages_require_distinct_reasons_and_never_reveal_withheld_items() {
    let t = Case::new();
    let cursor = t
        .call("ai-visit", observation("Cursor", "desktop", 60, 40))
        .activity
        .visits[0]
        .id;
    let s = t.call("ai-visit", observation("ChatGPT", "web", 180, 70));
    let web = s.activity.visits[0].id;
    let note=t.call("ai-note",json!({"statement":{"visit":cursor, "status":"used","purpose":"文档编辑","markdown":"- [保留原意](https://example.invalid/PRIVATE_URL)\n- 已核对"},"include":true}));
    let id = note.prepared[0];
    let mut selection = json!({
        "audit":{"apps":true,"signals":[
            ["1970-01-01T00:00:01Z","session.started","PRIVATE_TITLE"],
            ["1970-01-01T00:00:01Z","scope.changed","display,apps,ai,web,PRIVATE_FLAG"],
            ["1970-01-01T00:00:02Z","activity.app","/Users/PRIVATE_USER/app"],
            ["1970-01-01T00:01:00Z","activity.app","Cursor"],
            ["1970-01-01T00:01:48Z","session.paused","PRIVATE_REASON"],
            ["1970-01-01T00:02:49Z","session.resumed",""],
            ["1970-01-01T00:03:00Z","activity.app","ChatGPT"],
            ["1970-01-01T00:04:28Z","ai.gap","https://example.invalid/PRIVATE_TAB"],
            ["1970-01-01T00:04:56Z","ai.resumed",""],
            ["1970-01-01T00:05:00Z","session.ended",""]]},
        "sessions":true,"retained":2,"frames":["1970-01-01T00:01:28Z","1970-01-01T00:01:34Z"],
        "frame_hashes":["",""],"deleted":["1970-01-01T00:03:37Z"],
        "appendix":[[web,0],[cursor,id]],"notes":[{"id":id,"text":true}]
    });
    assert!(t.call("report-scope", &selection).omissions.is_empty());
    let full = t.call("teacher-pair", &selection);
    let en = full.english.text();
    let zh = full.report.text();
    for text in [&en, &zh] {
        assert!(text.contains("ChatGPT") && text.contains("Cursor") && text.contains("保留原意"));
        assert!(
            text.contains("00:01:48 +00:00 – 00:02:49")
                && text.contains("00:04:28 +00:00 – 00:04:56")
        );
        assert!(!text.contains("PRIVATE_") && !text.contains("• ") && !text.contains("https://"));
    }
    assert!(
        en.contains("Declared AI use")
            && en.contains("Potentially relevant")
            && en.contains("Time overlap")
    );
    assert!(zh.contains("未说明理由") && zh.contains("已声明使用 AI"));
    // System gaps (pause + cause-undetermined web gap) now also carry explicit
    // missing-reason markers alongside the unconfirmed visit, never hidden.
    assert_eq!(
        full.report
            .blocks
            .iter()
            .filter(|b| b.style == "missing")
            .count(),
        3
    );
    let mut explained = selection.clone();
    explained["audit"]["reasons"] = json!({
        "gap:session.paused@1970-01-01T00:01:48+00:00": "会议期间主动暂停",
        "gap:ai.gap@1970-01-01T00:04:28+00:00": "扩展连接排查"
    });
    let explained_report = t.call("teacher-pair", &explained).report.text();
    assert!(explained_report.contains("会议期间主动暂停") && explained_report.contains("扩展连接排查"));
    assert!(explained_report.contains("00:04:28 +00:00 – 00:04:56"));
    assert_eq!(full.report.pictures.len(), 2);
    selection["frames"] = json!([]);
    selection["frame_hashes"] = json!([]);
    selection["audit"]["withheld"] = json!([
        ["id-a", "1970-01-01T00:01:28Z", ""],
        ["id-b", "1970-01-01T00:01:34Z", ""]
    ]);
    selection["appendix"] = json!([[cursor, id]]);
    let rows = t.call("report-scope", &selection).omissions;
    assert_eq!(rows.len(), 3);
    for (n, row) in rows.iter().enumerate() {
        assert!(run(&t.dir, "teacher-pair", &selection.to_string()).is_err());
        selection["audit"]["reasons"][&row.key] = json!(format!("保留个人隐私 {n}"));
    }
    let filtered = t.call("teacher-pair", &selection);
    for doc in [filtered.report, filtered.english] {
        let text = doc.text();
        assert!(!text.contains("ChatGPT") && !text.contains("PRIVATE_") && doc.pictures.is_empty());
        assert_eq!(text.matches("保留个人隐私").count(), 3);
        assert_eq!(
            doc.blocks.iter().filter(|b| b.style == "missing").count(),
            2,
            "omission reasons are complete; two uncovered system gap reasons remain unprovided"
        );
        assert!(doc.blocks.iter().any(|b| b.style == "highlight"));
    }
    for (key, value) in explained["audit"]["reasons"].as_object().unwrap() {
        selection["audit"]["reasons"][key] = value.clone();
    }
    let fully_explained = t.call("teacher-pair", &selection);
    for doc in [fully_explained.report, fully_explained.english] {
        assert_eq!(doc.blocks.iter().filter(|b| b.style == "missing").count(), 0);
        assert!(doc.blocks.iter().any(|b| b.style == "gap" && b.text.contains("00:04:28")));
        assert!(doc.text().contains("会议期间主动暂停"));
    }
    selection["audit"]["reasons"]["frame:id-a"] = json!("   \n  ");
    assert!(run(&t.dir, "teacher-pair", &selection.to_string()).is_err());
    selection["audit"]["reasons"]["frame:id-a"] = json!("题".repeat(501));
    assert!(run(&t.dir, "teacher-pair", &selection.to_string()).is_err());
    selection["appendix"] = json!([[cursor, 0]]);
    assert!(run(&t.dir, "report-scope", &selection.to_string()).is_err());
}

#[test]
fn empty_template_and_private_revision_do_not_declare_use_and_gaps_do_not_imply_it() {
    let t = Case::new();
    let mut selection = json!({"audit":{"signals":[["1970-01-01T00:02:00Z","capture.permission","PRIVATE"],["1970-01-01T00:02:01Z","session.interrupted",""]]},"retained":0});
    let empty = t.call("teacher-pair", &selection);
    assert!(
        !empty.report.text().contains("未说明理由")
            && !empty.english.text().contains("Declared AI")
    );
    let visit = t
        .call("ai-visit", observation("Cursor", "desktop", 10, 34))
        .activity
        .visits[0]
        .id;
    let draft=t.call("ai-note",json!({"statement":{"visit":visit,"status":"used","purpose":"其他","markdown":"## 我问了什么\n\n## 得到了什么回答\n"}}));
    assert!(essay_history::disclosure::needs_reason(
        &draft.activity.visits[0]
    ));
    let edit=t.call("ai-note",json!({"prior":draft.saved_note,"statement":{"visit":visit,"status":"used","purpose":"表格制作","markdown":"PRIVATE_DETAIL"}}));
    selection["appendix"] = json!([[visit, edit.saved_note]]);
    let private = t.call("teacher-pair", &selection);
    let en = private.english.text();
    assert!(
        en.contains("Explanation not shared")
            && !en.contains("Declared AI use")
            && !en.contains("PRIVATE_DETAIL")
    );
    assert!(private.report.text().contains("可能相关（不是定论）"));
    selection["appendix"] = json!([]);
    selection["audit"]["reasons"][format!("visit:{visit}")] = json!("隐私");
    let omitted = t.call("teacher-pair", selection);
    assert!(!omitted.report.text().contains("Cursor"));
}
