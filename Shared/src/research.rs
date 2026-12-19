use super::*;
use schema::{append, entry, uid};

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Citation {
    pub title: String,
    pub author: String,
    pub date: String,
    pub location: String,
    pub publisher: String,
    pub url: String,
}
impl Citation {
    pub fn format(&self, original: &str) -> String {
        let mut parts = Vec::new();
        for v in [
            &self.author,
            &self.date,
            &self.title,
            &self.publisher,
            &self.location,
            &self.url,
        ] {
            if !v.trim().is_empty() {
                parts.push(v.trim());
            }
        }
        if self.title.trim().is_empty() && !original.is_empty() && !parts.contains(&original) {
            parts.push(original);
        }
        parts.join(" · ")
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub id: i64,
    pub resource: String,
    pub citation: Citation,
    pub formatted: String,
    pub notes: i64,
    pub pages: i64,
    pub related: Vec<i64>,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Annotation {
    pub id: i64,
    pub page: i64,
    pub source: String,
    pub text: String,
    pub selected: String,
}

pub(crate) fn sources(db: &Connection) -> Result<Vec<Source>> {
    let mut output = Vec::new();
    let mut activity=db.prepare("SELECT id,resource,name FROM events WHERE kind IN ('reference.added','reference.link') ORDER BY id DESC")?;
    let mut details=db.prepare("SELECT kind,detail,related FROM events WHERE resource=? AND kind IN ('reference.citation','reference.associated','reference.detached','reference.note','reference.annotation') ORDER BY id")?;
    for item in activity.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (id, resource, name) = item?;
        let mut source = Source {
            id,
            resource,
            ..Default::default()
        };
        if name.starts_with("https://") || name.starts_with("http://") {
            source.citation.url = name.clone();
        } else {
            source.citation.title = name.clone();
        }
        for change in details.query_map([&source.resource], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })? {
            let (kind, data, target) = change?;
            match kind.as_str() {
                "reference.citation" => source.citation = serde_json::from_str(&data)?,
                "reference.associated" => {
                    if !source.related.contains(&target) {
                        source.related.push(target);
                    }
                }
                "reference.detached" => source.related.retain(|i| *i != target),
                _ => source.notes += 1,
            }
        }
        source.formatted = source.citation.format(&name);
        source.pages = db.query_row(
            "SELECT count(DISTINCT page) FROM pages WHERE resource=?",
            [&source.resource],
            |r| r.get(0),
        )?;
        output.push(source);
    }
    Ok(output)
}
fn valid_url(url: &str) -> bool {
    let Some(host) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    !host
        .split(['/', '#', '?'])
        .next()
        .unwrap_or_default()
        .is_empty()
        && !url.contains(['\\', '\0'])
        && !url.contains(char::is_whitespace)
        && url.len() < 8192
}

pub fn apply(db: &Connection, action: &str, arg: &str) -> Result<String> {
    if action == "reference" || action == "link" || action == "collect" {
        let mut e = Entry {
            resource: uid(db)?,
            ..Default::default()
        };
        if action == "reference" {
            let path = Path::new(arg);
            let bytes = workspace::stable_read(path)?;
            e.hash = objects::put_with_quota(
                db,
                &bytes,
                "",
                &mut objects::bytes(db)?,
                workspace::Policy::load(db)?.quota,
            )?
            .ok_or_else(|| anyhow::anyhow!("已达到版本库容量上限"))?;
            e.name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            e.kind = "reference.added".into();
        } else if action == "collect" {
            let v = entry(db, arg.parse()?)?;
            ensure!(
                !v.hash.is_empty() && (v.kind.starts_with("file.") || v.kind == "version.saved"),
                "只能收藏已保存的版本"
            );
            e.kind = "reference.added".into();
            e.related = v.id;
            e.name = Path::new(&v.name)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            e.hash = v.hash;
        } else {
            ensure!(valid_url(arg.trim()), "请输入有效的 HTTP 或 HTTPS 网址");
            e.kind = "reference.link".into();
            e.name = arg.trim().into();
        }
        append(db, e)?;
        return Ok("已添加到资料库".into());
    }
    let (id, body) = args(arg)?;
    let item = entry(db, id.parse()?)?;
    ensure!(
        matches!(item.kind.as_str(), "reference.link" | "reference.added"),
        "请选择一条资料"
    );
    let mut e = Entry {
        resource: item.resource.clone(),
        name: item.name.clone(),
        related: item.id,
        ..Default::default()
    };
    match action {
        "note" => {
            ensure!(
                !body.trim().is_empty() && body.len() <= 250_000,
                "请输入笔记，最多 250 KB"
            );
            e.kind = "reference.note".into();
            e.detail = body.trim().into();
        }
        "citation" => {
            let info: Citation = serde_json::from_str(body)?;
            ensure!(
                body.len() < 32768 && (info.url.is_empty() || valid_url(&info.url)),
                "请检查引用与来源网址"
            );
            e.kind = "reference.citation".into();
            e.detail = serde_json::to_string(&info)?;
        }
        "associate" | "detach" => {
            let target = entry(db, body.parse()?)?;
            ensure!(
                !target.hash.is_empty()
                    && matches!(target.kind.as_str(), "file.added" | "version.saved"),
                "请选择文件版本"
            );
            e.kind = if action == "associate" {
                "reference.associated"
            } else {
                "reference.detached"
            }
            .into();
            e.related = target.id;
            e.detail = target.name;
        }
        "annotation" => {
            let info: Annotation = serde_json::from_str(body)?;
            ensure!(
                (1..=100000).contains(&info.page)
                    && body.len() <= 250_000
                    && !info.text.trim().is_empty(),
                "批注页码或内容无效"
            );
            e.kind = "reference.annotation".into();
            e.detail = serde_json::to_string(&info)?;
        }
        "pages" => {
            let pages: Vec<Annotation> = serde_json::from_str(body)?;
            ensure!(
                body.len() <= 8_000_000 && pages.len() <= 10000,
                "单次文字索引超过限制"
            );
            for page in pages {
                ensure!(
                    (1..=100000).contains(&page.page)
                        && matches!(page.source.as_str(), "text" | "ocr"),
                    "页码或来源无效"
                );
                db.execute(
                    "INSERT OR REPLACE INTO pages VALUES(?,?,?,?)",
                    params![item.resource, page.page, page.source, page.text],
                )?;
            }
            return Ok("页面文字已加入本地搜索".into());
        }
        "remove-reference" => {
            schema::validate(db)?;
            db.execute("DELETE FROM pages WHERE resource=?", [&item.resource])?;
            db.execute("DELETE FROM search WHERE hash=?", [&item.hash])?;
            db.execute(
                "DELETE FROM diff_cache WHERE old=? OR new=?",
                [&item.hash, &item.hash],
            )?;
            db.execute("UPDATE events SET kind='reference.removed',name='',hash='',parent='',detail='',related=0 WHERE resource=?",[&item.resource])?;
            db.execute("DELETE FROM objects WHERE hash=? AND NOT EXISTS(SELECT 1 FROM events WHERE hash=?1 OR parent=?1) AND NOT EXISTS(SELECT 1 FROM objects WHERE base=?1) AND NOT EXISTS(SELECT 1 FROM files WHERE hash=?1)",[&item.hash])?;
            schema::reseal(db)?;
            return Ok("资料与批注已移除，其他版本引用的内容会保留".into());
        }
        _ => anyhow::bail!("未知资料操作"),
    }
    append(db, e)?;
    Ok("已保存".into())
}

pub(crate) fn pages(db: &Connection, id: i64) -> Result<Vec<Annotation>> {
    let resource = entry(db, id)?.resource;
    let mut stmt =
        db.prepare("SELECT page,source,text FROM pages WHERE resource=? ORDER BY page,source")?;
    let rows = stmt
        .query_map([resource], |r| {
            Ok(Annotation {
                id,
                page: r.get(0)?,
                source: r.get(1)?,
                text: r.get(2)?,
                ..Default::default()
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
