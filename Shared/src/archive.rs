use super::*;
use zip::{write::SimpleFileOptions, ZipWriter};

// Windows may carry an additional JPEG for an original HEIC. Check the original here.
pub fn check_frames(dir: &Path) -> Result<(usize, usize)> {
    let metadata = dir.join("project.json");
    if !metadata.try_exists()? {
        return Ok((0, 0));
    }
    let project: Value = serde_json::from_slice(&fs::read(metadata)?)?;
    let mut checked = 0;
    let mut legacy = 0;
    let mut known = std::collections::HashMap::<String, String>::new();
    for frame in project["frames"].as_array().into_iter().flatten() {
        let mac = frame.get("fileName").is_some();
        let name = frame[if mac { "fileName" } else { "file" }]
            .as_str()
            .unwrap_or("");
        ensure!(valid_image_name(name), "截图文件名错误");
        if !known.contains_key(name) {
            let path = if mac {
                dir.join("frames").join(name)
            } else {
                dir.join(name)
            };
            let digest = objects::hash(&workspace::stable_read(&path)?);
            known.insert(name.to_owned(), digest);
        }
        if let Some(key) = frame["sha256"].as_str().filter(|s| !s.is_empty()) {
            ensure!(key == known[name], "截图校验失败 · {name}");
            checked += 1;
        } else {
            legacy += 1;
        }
    }
    Ok((checked, legacy))
}

// Portable archive contains no directory grants or live database WAL.
pub fn save(db: &Connection, dir: &Path, dest: &Path, previews: Option<&Path>) -> Result<()> {
    let out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)?;
    let result = (|| -> Result<()> {
        let mut writer = ZipWriter::new(out);
        let mut manifest = std::collections::BTreeMap::new();
        let mut total = 0u64;
        let mut add = |name: &str, bytes: &[u8]| -> Result<()> {
            ensure!(
                bytes.len() <= objects::LIMIT && manifest.len() < 99_999,
                "归档超出单项或数量限制"
            );
            if let Some(saved) = manifest.get(name) {
                ensure!(*saved == objects::hash(bytes), "归档同名条目冲突");
                return Ok(());
            }
            total += bytes.len() as u64;
            ensure!(total <= 8 * 1024 * 1024 * 1024, "归档展开大小超过 8 GiB");
            writer.start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )?;
            writer.write_all(bytes)?;
            manifest.insert(name.to_owned(), objects::hash(bytes));
            Ok(())
        };
        let metadata = fs::read(dir.join("project.json"))?;
        let mut project: Value = serde_json::from_slice(&metadata)?;
        let fields = project
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!("项目格式错误"))?;
        for private in [
            "linkedTaskID",
            "linkedTaskTitle",
            "keyboardTelemetryAuthorized",
            "appUsageTrackingAuthorized",
            "aiApps",
            "aiWeb",
            "aiAppsAuthorized",
            "aiWebAuthorized",
            "aiTracking",
            "aiWebsiteTracking",
            "root",
            "bookmark",
            "folderID",
            "workspace",
        ] {
            fields.remove(private);
        }
        add("project.json", &serde_json::to_vec(&project)?)?;
        let mut processed = std::collections::HashSet::new();
        for frame in project["frames"].as_array().into_iter().flatten() {
            let mac = frame.get("fileName").is_some();
            let name = frame[if mac { "fileName" } else { "file" }]
                .as_str()
                .unwrap_or("");
            ensure!(
                !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.'),
                "截图名称无效"
            );
            ensure!(valid_image_name(name), "无法归档无效图片");
            if !processed.insert(name) {
                continue;
            }
            let path = if mac {
                dir.join("frames")
            } else {
                dir.to_owned()
            }
            .join(name);
            let data = workspace::stable_read(&path)?;
            if let Some(hash) = frame["sha256"].as_str().filter(|s| !s.is_empty()) {
                ensure!(objects::hash(&data) == hash, "截图内容已变化");
            }
            add(&format!("frames/{name}"), &data)?;
            if name.to_lowercase().ends_with(".heic") {
                let alternative = if let Some(root) = previews {
                    Some(root.join(format!("{name}.jpg")))
                } else if !mac {
                    frame["preview"]
                        .as_str()
                        .filter(|s| valid_image_name(s))
                        .map(|s| dir.join(s))
                } else {
                    None
                };
                if let Some(path) = alternative {
                    let jpg = workspace::stable_read(&path)?;
                    ensure!(jpg.starts_with(&[0xff, 0xd8]), "无效的 JPEG 预览");
                    add(&format!("previews/{name}.jpg"), &jpg)?;
                }
            }
        }
        let mut events = Vec::new();
        let mut stmt = db.prepare(&format!("{} ORDER BY id", schema::SELECT))?;
        for value in stmt.query_map([], schema::row)? {
            let entry = value?;
            serde_json::to_writer(&mut events, &entry)?;
            events.push(b'\n');
            ensure!(events.len() <= objects::LIMIT, "事件清单过大");
        }
        add("history.jsonl", &events)?;
        let mut pages = Vec::new();
        let mut stmt = db
            .prepare("SELECT resource,page,source,text FROM pages ORDER BY resource,page,source")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            serde_json::to_writer(
                &mut pages,
                &(
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ),
            )?;
            pages.push(b'\n');
            ensure!(pages.len() <= objects::LIMIT, "批注与 OCR 索引超过归档限制");
        }
        add("pages.jsonl", &pages)?;
        let mut stmt = db.prepare("SELECT hash FROM objects WHERE hash IN (SELECT hash FROM events UNION SELECT parent FROM events)")?;
        for key in stmt.query_map([], |r| r.get::<_, String>(0))? {
            let key = key?;
            add(&format!("objects/{key}"), &objects::read(db, &key)?)?;
        }
        writer.start_file("manifest.json", SimpleFileOptions::default())?;
        serde_json::to_writer(
            &mut writer,
            &serde_json::json!({"schemaVersion":db.query_row("PRAGMA user_version",[],|r|r.get::<_,i64>(0))?,"head":schema::get(db,"head")?,"sha256":manifest,"workspaceIncluded":false,"externalFileCount":db.query_row("SELECT count(*) FROM files WHERE hash=''",[],|r|r.get::<_,i64>(0))?}),
        )?;
        writer.finish()?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(dest);
    }
    result
}

use serde_json::{json, Value};
use std::io::Read;
use zip::ZipArchive;

fn take(zip: &mut ZipArchive<fs::File>, name: &str) -> Result<Vec<u8>> {
    let item = zip.by_name(name)?;
    ensure!(
        item.is_file() && !item.is_symlink() && item.size() <= objects::LIMIT as u64,
        "归档条目超限或不是普通文件"
    );
    let mut bytes = Vec::new();
    item.take(objects::LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= objects::LIMIT, "条目过大");
    Ok(bytes)
}
fn checked(zip: &mut ZipArchive<fs::File>, manifest: &Value, name: &str) -> Result<Vec<u8>> {
    let bytes = take(zip, name)?;
    ensure!(
        manifest["sha256"][name].as_str() == Some(&objects::hash(&bytes)),
        "归档校验失败 · {name}"
    );
    Ok(bytes)
}
fn identifier(seed: &str) -> String {
    let key = objects::hash(seed.as_bytes()).to_uppercase();
    format!(
        "{}-{}-4{}-8{}-{}",
        &key[..8],
        &key[8..12],
        &key[13..16],
        &key[17..20],
        &key[20..32]
    )
}
fn valid_image_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains("..")
        && !name.contains(['/', '\\', ':', '\0'])
        && matches!(
            name.rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "jpg" | "jpeg" | "heic" | "png"
        )
}
fn utc_time(time: &Value) -> Result<String> {
    use chrono::TimeZone;
    let raw = time.as_str().unwrap_or("");
    let date = if let Ok(d) = chrono::DateTime::parse_from_rfc3339(raw) {
        d.with_timezone(&Utc)
    } else {
        let date = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S")?;
        chrono::Local
            .from_local_datetime(&date)
            .single()
            .ok_or_else(|| anyhow::anyhow!("无法确定旧记录的本地时区"))?
            .with_timezone(&Utc)
    };
    Ok(date.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}
fn session_key(raw: &str) -> String {
    let uuid = raw.len() == 36
        && raw.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        });
    if uuid {
        raw.to_ascii_uppercase()
    } else {
        identifier(raw)
    }
}
fn session(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(session_key)
}
#[derive(Clone)]
struct StoredFrame {
    name: String,
    preview: Option<String>,
    size: usize,
    digest: String,
}
fn restore_frame(
    zip: &mut ZipArchive<fs::File>,
    manifest: &Value,
    folder: &Path,
    mac: bool,
    name: &str,
    i: usize,
) -> Result<StoredFrame> {
    let data = checked(zip, manifest, &format!("frames/{name}"))?;
    let ext = if data.starts_with(&[0xff, 0xd8]) {
        "jpg"
    } else if data.starts_with(b"\x89PNG") {
        "png"
    } else if data.get(4..8) == Some(b"ftyp") {
        "heic"
    } else {
        anyhow::bail!("不支持的截图格式")
    };
    let stored = format!("frame-{i:08}.{ext}");
    write_copy(&folder.join(&stored), &data)?;
    let mut preview = None;
    let jpg = format!("previews/{name}.jpg");
    if !manifest["sha256"][&jpg].is_null() {
        let bytes = checked(zip, manifest, &jpg)?;
        ensure!(
            ext == "heic" && bytes.starts_with(&[0xff, 0xd8]),
            "无效的预览"
        );
        if !mac {
            let dest = format!("preview-{i:08}.jpg");
            write_copy(&folder.join(&dest), &bytes)?;
            preview = Some(dest);
        }
    }
    Ok(StoredFrame {
        name: stored,
        preview,
        size: data.len(),
        digest: objects::hash(&data),
    })
}
fn rebuild_project(mut p: Value, mac: bool, old_mac: bool, id: &str) -> Result<Value> {
    let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let created = if p["createdAt"].is_string() {
        utc_time(&p["createdAt"])?
    } else {
        now.clone()
    };
    let updated = if p["updatedAt"].is_string() {
        utc_time(&p["updatedAt"])?
    } else {
        now
    };
    let deleted = p[if old_mac {
        "deletedTimestamps"
    } else {
        "deleted"
    }]
    .as_array()
    .into_iter()
    .flatten()
    .map(utc_time)
    .collect::<Result<Vec<_>>>()?;
    let mut events = Vec::new();
    for (i, e) in p["events"].as_array().into_iter().flatten().enumerate() {
        ensure!(
            e["kind"]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s.len() < 100),
            "事件类型无效"
        );
        events.push(json!({"id":identifier(&format!("{id}-event-{i}")),"time":utc_time(&e["time"])?,"kind":e["kind"],"detail":e["detail"].as_str().unwrap_or(""),"session":session(&e["session"])}));
    }
    let presets = [30u64, 60, 120, 300];
    let interval = if old_mac {
        p["intervalSeconds"].as_u64().unwrap_or(60)
    } else {
        p["custom_seconds"]
            .as_u64()
            .or_else(|| presets.get(p["interval"].as_u64()? as usize).copied())
            .unwrap_or(60)
    };
    ensure!((5..=3600).contains(&interval), "无效的截图间隔");
    let index = presets.iter().position(|v| *v == interval);
    let count = |key: &str, idx: usize| {
        if old_mac {
            p[key].as_i64().unwrap_or_default()
        } else {
            p["counts"][idx].as_i64().unwrap_or_default()
        }
    };
    let counts = [
        count("inputKeyPresses", 0),
        count("inputMouseClicks", 1),
        count("inputMouseScrolls", 2),
        count("inputMouseDistancePx", 3),
    ];
    let apps = p[if old_mac { "appUsageSeconds" } else { "apps" }]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let seconds = p[if old_mac {
        "totalActiveSeconds"
    } else {
        "seconds"
    }]
    .as_u64()
    .unwrap_or(0);
    let tracked = p["inputTrackedSeconds"].as_u64().unwrap_or(0);
    ensure!(
        counts
            .iter()
            .all(|n| (0..=1_000_000_000_000_000).contains(n))
            && seconds <= 10_000_000_000
            && tracked <= 10_000_000_000
            && apps
                .values()
                .all(|v| v.as_u64().is_some_and(|n| n <= 10_000_000_000)),
        "无效的统计数据"
    );
    let mut out = json!({"id":id,"title":p["title"],"createdAt":created,"updatedAt":updated,"events":events,"archived":false,"inputTrackedSeconds":tracked});
    out["frames"] = p["frames"].take();
    if mac {
        out["intervalSeconds"] = json!(interval);
        out["totalActiveSeconds"] = json!(seconds);
        out["appUsageSeconds"] = json!(apps);
        out["deletedTimestamps"] = json!(deleted);
        for (key, n) in [
            "inputKeyPresses",
            "inputMouseClicks",
            "inputMouseScrolls",
            "inputMouseDistancePx",
        ]
        .into_iter()
        .zip(counts)
        {
            out[key] = json!(n);
        }
    } else {
        out["interval"] = json!(index.unwrap_or(1));
        out["custom_seconds"] = json!(if index.is_none() {
            Some(interval)
        } else {
            None
        });
        out["seconds"] = json!(seconds);
        out["counts"] = json!(counts);
        out["apps"] = json!(apps);
        out["deleted"] = json!(deleted);
    }
    Ok(out)
}

// Rebuild into a fresh staging directory. No archive member supplies a destination path.
pub fn import(root: &Path, src: &Path, mac: bool) -> Result<State> {
    ensure!(root.is_dir(), "项目目录不存在");
    let mut zip = ZipArchive::new(fs::File::open(src)?)?;
    ensure!(zip.len() <= 100_000, "归档条目过多");
    let manifest: Value = serde_json::from_slice(&take(&mut zip, "manifest.json")?)?;
    let activity = manifest["schemaVersion"] == 3;
    let modern = activity || manifest["schemaVersion"] == 2;
    ensure!(
        modern || manifest["schemaVersion"] == 1,
        "请升级后再打开这个归档"
    );
    let mut names = std::collections::HashSet::new();
    for i in 0..zip.len() {
        let member = zip.by_index(i)?;
        let name = member.name();
        ensure!(
            member.is_file()
                && !member.is_symlink()
                && member.size() <= objects::LIMIT as u64
                && names.insert(name.to_owned()),
            "重复或无效的归档条目"
        );
        ensure!(
            matches!(
                name,
                "manifest.json" | "project.json" | "history.jsonl" | "pages.jsonl"
            ) || ["objects/", "frames/", "previews/"]
                .iter()
                .any(|prefix| name
                    .strip_prefix(prefix)
                    .is_some_and(|leaf| !leaf.is_empty() && !leaf.contains('/'))),
            "未知归档条目"
        );
    }
    let index = manifest["sha256"]
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("无校验清单"))?;
    ensure!(
        index.len() + 1 == zip.len()
            && !index.contains_key("manifest.json")
            && index.keys().all(|n| names.contains(n)),
        "归档内容与清单不符"
    );
    let mut total = 0u64;
    for name in index.keys() {
        ensure!(
            !name.contains("..") && !name.contains(['\\', ':']) && !name.starts_with('/'),
            "无效路径"
        );
        total = total.saturating_add(zip.by_name(name)?.size());
        ensure!(total <= 8 * 1024 * 1024 * 1024, "归档解压超过 8 GiB");
    }
    let mut p: Value = serde_json::from_slice(&checked(&mut zip, &manifest, "project.json")?)?;
    let old_mac = p.get("intervalSeconds").is_some();
    ensure!(
        p["title"].is_string() && p["frames"].is_array(),
        "项目格式错误"
    );
    ensure!(p["frames"].as_array().unwrap().len() <= 100_000, "截图过多");
    if old_mac {
        ensure!(
            p["intervalSeconds"]
                .as_u64()
                .is_some_and(|n| (5..=3600).contains(&n)),
            "不支持的截图间隔"
        );
    } else {
        ensure!(
            p["interval"].as_u64().is_some_and(|n| n < 4)
                && p["seconds"].is_u64()
                && p["counts"]
                    .as_array()
                    .is_some_and(|a| a.len() == 4 && a.iter().all(|v| v.is_i64()))
                && p["apps"]
                    .as_object()
                    .is_some_and(|m| m.values().all(|v| v.is_u64())),
            "Windows 项目数据格式错误"
        );
    }
    let id = identifier(&format!(
        "{}:{}",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    let stage = root.join(format!(".import-{id}"));
    fs::create_dir(&stage)?;
    let result = (|| -> Result<()> {
        let mut db = setup(&stage)?;
        let tx = db.transaction()?;
        if activity {
            tx.execute_batch("PRAGMA user_version=3;")?;
        }
        for name in index.keys().filter(|k| k.starts_with("objects/")) {
            let data = checked(&mut zip, &manifest, name)?;
            let key = objects::put(&tx, &data, "", false)?;
            ensure!(*name == format!("objects/{key}"), "对象名称与摘要不符");
        }
        let events = checked(&mut zip, &manifest, "history.jsonl")?;
        let mut prev = 0;
        for line in std::str::from_utf8(&events)?.lines() {
            let mut e: Entry = serde_json::from_str(line)?;
            ensure!(
                e.id > prev
                    && e.related >= 0
                    && e.related < e.id
                    && !e.kind.is_empty()
                    && e.kind.len() < 100
                    && e.name.len() < 32768
                    && e.detail.len() <= 512000
                    && chrono::DateTime::parse_from_rfc3339(&e.time).is_ok(),
                "事件序号、日期或内容无效"
            );
            ensure!(
                activity || !matches!(e.kind.as_str(), "ai.image" | "ai.note" | "ai.visit"),
                "归档活动格式不一致"
            );
            prev = e.id;
            if !modern {
                if matches!(e.kind.as_str(), "reference.link" | "reference.added") {
                    e.resource = format!("ref:{}", e.id);
                } else if e.kind == "reference.note" {
                    e.resource=tx.query_row("SELECT coalesce((SELECT resource FROM events WHERE name=? AND hash=? AND kind IN ('reference.added','reference.link') ORDER BY id DESC LIMIT 1),'')",params![e.name,e.hash],|r|r.get(0))?;
                } else if e.kind.starts_with("file.") || e.kind == "version.saved" {
                    e.resource = format!("legacy:{}", e.name);
                }
            }
            tx.execute("INSERT INTO events(id,time,kind,name,hash,parent,detail,resource,session,related,offset,digest) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",params![e.id,e.time,e.kind,e.name,e.hash,e.parent,e.detail,e.resource,e.session,e.related,e.offset,e.digest])?;
            if e.pinned {
                tx.execute("INSERT INTO pins VALUES(?)", [e.id])?;
            }
        }
        if modern {
            schema::set(&tx, "head", manifest["head"].as_str().unwrap_or(""))?;
            let pages = checked(&mut zip, &manifest, "pages.jsonl")?;
            for line in std::str::from_utf8(&pages)?.lines() {
                let (resource, page, source, text): (String, i64, String, String) =
                    serde_json::from_str(line)?;
                ensure!((1..=100000).contains(&page)&&matches!(source.as_str(),"text"|"ocr")&&tx.query_row("SELECT EXISTS(SELECT 1 FROM events WHERE resource=? AND kind='reference.added')",[&resource],|r|r.get::<_,bool>(0))?,"无效的资料文本");
                tx.execute(
                    "INSERT INTO pages VALUES(?,?,?,?)",
                    params![resource, page, source, text],
                )?;
            }
        } else {
            schema::reseal(&tx)?;
        }
        schema::validate(&tx)?;
        research::sources(&tx)?;
        let frames = if mac {
            stage.join("frames")
        } else {
            stage.clone()
        };
        fs::create_dir_all(&frames)?;
        // Normalize legacy platform-specific session IDs only after checking the original chain.
        let sessions = tx
            .prepare("SELECT DISTINCT session FROM events WHERE session!=''")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut changed = false;
        for old in sessions {
            let new = session_key(&old);
            if new != old {
                tx.execute(
                    "UPDATE events SET session=? WHERE session=?",
                    params![new, old],
                )?;
                changed = true;
            }
        }
        if changed {
            schema::reseal(&tx)?;
        }
        let mut unique = std::collections::HashMap::<String, StoredFrame>::new();
        for (i, frame) in p["frames"].as_array_mut().unwrap().iter_mut().enumerate() {
            let name = frame[if old_mac { "fileName" } else { "file" }]
                .as_str()
                .unwrap_or("");
            ensure!(valid_image_name(name), "截图名称无效");
            let saved = if let Some(already) = unique.get(name) {
                already.clone()
            } else {
                let item = restore_frame(&mut zip, &manifest, &frames, mac, name, i)?;
                unique.insert(name.to_owned(), item.clone());
                item
            };
            if let Some(hash) = frame["sha256"].as_str().filter(|s| !s.is_empty()) {
                ensure!(hash == saved.digest, "截图摘要不符");
            }
            let note = frame["note"].as_str().unwrap_or("");
            let time = utc_time(&frame[if old_mac { "capturedAt" } else { "time" }])?;
            let included = frame[if old_mac { "isIncluded" } else { "included" }]
                .as_bool()
                .unwrap_or(false);
            let mut out = json!({"session":session(&frame["session"]),"displayName":frame["displayName"].as_str(),"width":frame["width"].as_u64().unwrap_or(0).min(100000),"height":frame["height"].as_u64().unwrap_or(0).min(100000),"note":note,"sha256":saved.digest});
            if mac {
                out["id"] = json!(identifier(&format!("{id}-{i}")));
                out["fileName"] = json!(saved.name);
                out["capturedAt"] = json!(time);
                out["byteSize"] = json!(saved.size);
                out["isIncluded"] = json!(included);
            } else {
                out["file"] = json!(saved.name);
                out["preview"] = json!(saved.preview);
                out["time"] = json!(time);
                out["included"] = json!(included);
            }
            *frame = out;
        }
        for key in index.keys() {
            if let Some(leaf) = key.strip_prefix("frames/") {
                ensure!(unique.contains_key(leaf), "归档含未引用的截图");
            }
            if let Some(leaf) = key.strip_prefix("previews/") {
                ensure!(
                    leaf.strip_suffix(".jpg")
                        .is_some_and(|s| unique.contains_key(s)),
                    "归档含未引用的预览"
                );
            }
        }
        let p = rebuild_project(p, mac, old_mac, &id)?;
        write_copy(&stage.join("project.json"), &serde_json::to_vec_pretty(&p)?)?;
        tx.commit()?;
        drop(db);
        fs::rename(&stage, root.join(&id))?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&stage);
        return Err(e);
    }
    Ok(State {
        message: id,
        ..Default::default()
    })
}
