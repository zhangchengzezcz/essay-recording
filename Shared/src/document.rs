use anyhow::{ensure, Result};
use quick_xml::{events::Event, Reader};
use std::io::{Cursor, Read};

pub fn extract(name: &str, bytes: &[u8]) -> Result<String> {
    let name = name.to_ascii_lowercase();
    if name.ends_with(".txt")
        || name.ends_with(".md")
        || name.ends_with(".markdown")
        || name.ends_with(".tex")
        || name.ends_with(".csv")
    {
        ensure!(bytes.len() <= 2_000_000, "文本过大，仅保留快照");
        return Ok(std::str::from_utf8(bytes)?.replace("\r\n", "\n"));
    }
    ensure!(name.ends_with(".docx"), "该格式仅提供原件快照");
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    ensure!(archive.len() < 4096, "DOCX 条目过多");
    let part = archive.by_name("word/document.xml")?;
    ensure!(part.size() <= 8_000_000, "DOCX 正文过大");
    let mut xml = String::new();
    part.take(8_000_001).read_to_string(&mut xml)?;
    ensure!(xml.len() <= 8_000_000, "DOCX 正文过大");
    let mut reader = Reader::from_str(&xml);
    let mut result = String::new();
    let mut text = false;
    let mut level = 0u32;
    let mut deleted = 0u32;
    let mut in_cell = false;
    loop {
        match reader.read_event()? {
            Event::Start(e) => {
                level += 1;
                ensure!(level <= 128, "DOCX 结构过深");
                match e.local_name().as_ref() {
                    b"del" | b"moveFrom" => deleted += 1,
                    b"t" => text = deleted == 0,
                    b"tc" => in_cell = true,
                    _ => {}
                }
            }
            Event::End(e) => {
                level = level.saturating_sub(1);
                match e.local_name().as_ref() {
                    b"del" | b"moveFrom" => deleted = deleted.saturating_sub(1),
                    b"t" => text = false,
                    b"p" if deleted == 0 => result.push(if in_cell { ' ' } else { '\n' }),
                    b"tc" => {
                        if result.ends_with(' ') {
                            result.pop();
                        }
                        result.push('\t');
                        in_cell = false;
                    }
                    b"tr" => {
                        if result.ends_with('\t') {
                            result.pop();
                        }
                        result.push('\n');
                    }
                    _ => {}
                }
            }
            Event::Text(t) if text => result.push_str(&t.unescape()?),
            Event::Empty(e) if deleted == 0 && e.local_name().as_ref() == b"tab" => {
                result.push('\t')
            }
            Event::Empty(e) if deleted == 0 && matches!(e.local_name().as_ref(), b"br" | b"cr") => {
                result.push('\n')
            }
            Event::DocType(_) => anyhow::bail!("不支持文档类型声明"),
            Event::Eof => break,
            _ => {}
        }
    }
    ensure!(!result.trim().is_empty(), "未提取到可靠正文");
    Ok(result)
}

// Search text is derived lazily, never copied into the portable manifest.
pub fn matching(db: &rusqlite::Connection, query: &str) -> Result<Vec<i64>> {
    use crate::objects;
    use rusqlite::params;
    let mut hits = Vec::new();
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(hits);
    }
    let mut rows =
        db.prepare("SELECT id,name,hash,detail,resource FROM events WHERE kind LIKE 'reference.%' AND kind!='reference.removed'")?;
    for row in rows.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
        ))
    })? {
        let (id, name, hash, detail, resource) = row?;
        let mut matches =
            name.to_lowercase().contains(&needle) || detail.to_lowercase().contains(&needle);
        let suffix = name.to_lowercase();
        if !matches
            && !hash.is_empty()
            && [".txt", ".md", ".markdown", ".tex", ".csv", ".docx"]
                .iter()
                .any(|s| suffix.ends_with(s))
        {
            let known = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM search WHERE hash=? AND name=?)",
                params![hash, name],
                |r| r.get::<_, bool>(0),
            )?;
            if !known {
                let text = extract(&name, &objects::read(db, &hash)?)
                    .unwrap_or_default()
                    .to_lowercase();
                db.execute(
                    "INSERT OR REPLACE INTO search VALUES(?,?,?)",
                    params![hash, name, text],
                )?;
            }
            matches = db.query_row(
                "SELECT instr(content,?)>0 FROM search WHERE hash=? AND name=?",
                params![needle, hash, name],
                |r| r.get(0),
            )?;
        }
        if !matches && !resource.is_empty() {
            let mut pages = db.prepare("SELECT text FROM pages WHERE resource=?")?;
            for line in pages.query_map([&resource], |r| r.get::<_, String>(0))? {
                if line?.to_lowercase().contains(&needle) {
                    matches = true;
                    break;
                }
            }
        }
        if matches {
            let root=db.query_row("SELECT coalesce((SELECT id FROM events WHERE resource=? AND kind IN ('reference.link','reference.added') LIMIT 1),?)",params![resource,id],|r|r.get(0))?;
            hits.push(root);
        }
    }
    hits.sort_unstable();
    hits.dedup();
    Ok(hits)
}

use crate::objects;
use crate::Change;
use rusqlite::{params, Connection, OptionalExtension};

const CACHE_VERSION: i32 = 3;

fn compare(
    name: &str,
    old: &[u8],
    new: &[u8],
    plain: bool,
    redactions: &str,
) -> Result<(String, Vec<Change>)> {
    let before = if plain {
        String::new()
    } else {
        extract(name, old)?
    };
    let after = extract(name, new)?;
    let (mut result, changes) = crate::comparison::compare(&before, &after, plain, redactions);
    if name.to_lowercase().ends_with(".docx") {
        result.push_str("\n按当前正文和表格比较，忽略已删除修订、批注、页眉和样式。");
    }
    Ok((result, changes))
}

pub fn diff(
    db: &Connection,
    name: &str,
    parent: &str,
    key: &str,
    redactions: &str,
) -> Result<(String, Vec<Change>)> {
    let suffix = std::path::Path::new(name)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let bytes = objects::read(db, key)?;
    let old = if parent.is_empty() {
        Vec::new()
    } else {
        objects::read(db, parent)?
    };
    if redactions.is_empty() {
        if let Some(data) = db
            .query_row(
                "SELECT content FROM diff_cache WHERE old=? AND new=? AND suffix=? AND version=?",
                params![parent, key, suffix, CACHE_VERSION],
                |r| r.get::<_, Vec<u8>>(0),
            )
            .optional()?
        {
            let mut raw = Vec::new();
            if zstd::Decoder::new(&data[..])
                .and_then(|d| d.take(2_000_000).read_to_end(&mut raw))
                .is_ok()
            {
                if let Ok(value) = serde_json::from_slice(&raw) {
                    return Ok(value);
                }
            }
        }
    }
    let output = compare(name, &old, &bytes, parent.is_empty(), redactions).unwrap_or_else(|_| {
        (
            format!(
                "原件快照 · {} 字节\nSHA-256  {}\n无法可靠比较正文，可恢复为副本。",
                bytes.len(),
                key
            ),
            Vec::new(),
        )
    });
    if !redactions.is_empty() {
        return Ok(output);
    }
    let packed = zstd::encode_all(serde_json::to_vec(&output)?.as_slice(), 3)?;
    db.execute(
        "INSERT OR REPLACE INTO diff_cache VALUES(?,?,?,?,?)",
        params![parent, key, suffix, CACHE_VERSION, packed],
    )?;
    Ok(output)
}
