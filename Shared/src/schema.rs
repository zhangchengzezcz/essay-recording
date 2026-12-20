use super::*;
use rusqlite::{OptionalExtension, TransactionBehavior};

pub(crate) fn get(db: &Connection, key: &str) -> Result<String> {
    Ok(db
        .query_row("SELECT v FROM settings WHERE k=?", [key], |r| r.get(0))
        .optional()?
        .unwrap_or_default())
}
pub(crate) fn set(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO settings(k,v) VALUES(?,?)",
        params![key, value],
    )?;
    Ok(())
}
pub(crate) fn uid(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?)
}

pub(super) fn setup(dir: &Path) -> Result<Connection> {
    ensure!(dir.is_dir(), "项目不存在");
    let mut db = Connection::open(dir.join("history.sqlite"))?;
    db.busy_timeout(std::time::Duration::from_secs(8))?;
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL; PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(version <= 3, "项目使用更新的版本库，请升级后打开");
    if version >= 2 {
        return Ok(db);
    }
    db.execute_batch("PRAGMA journal_mode=WAL;")?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 0 {
        tx.execute_batch("
        CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY,v TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS objects(hash TEXT PRIMARY KEY,base TEXT,prefix INTEGER,suffix INTEGER,depth INTEGER,data BLOB,encoded INTEGER,bytes INTEGER);
        CREATE TABLE IF NOT EXISTS events(id INTEGER PRIMARY KEY AUTOINCREMENT,time TEXT,kind TEXT,name TEXT,hash TEXT,parent TEXT,detail TEXT);
        CREATE INDEX IF NOT EXISTS events_name ON events(name,id);
        CREATE TABLE IF NOT EXISTS search(hash TEXT,name TEXT,content TEXT,PRIMARY KEY(hash,name));
        CREATE TABLE IF NOT EXISTS files(name TEXT PRIMARY KEY,hash TEXT,stamp TEXT,identity TEXT);
        ALTER TABLE events ADD COLUMN resource TEXT NOT NULL DEFAULT '';
        ALTER TABLE events ADD COLUMN session TEXT NOT NULL DEFAULT '';
        ALTER TABLE events ADD COLUMN related INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE events ADD COLUMN offset INTEGER;
        ALTER TABLE events ADD COLUMN digest TEXT NOT NULL DEFAULT '';
        ALTER TABLE files ADD COLUMN resource TEXT NOT NULL DEFAULT '';
        ALTER TABLE files ADD COLUMN bytes INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE files ADD COLUMN latest INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE files ADD COLUMN pending INTEGER NOT NULL DEFAULT 0;
        CREATE INDEX events_resource ON events(resource,id);
        CREATE INDEX events_session ON events(session,id);
        CREATE INDEX events_kind ON events(kind,id);
        CREATE INDEX events_hash ON events(hash);
        UPDATE events SET resource='legacy:' || name WHERE kind LIKE 'file.%' OR kind='version.saved';
        UPDATE events SET resource='ref:' || id WHERE kind IN ('reference.added','reference.link');
        UPDATE events AS n SET resource=coalesce((SELECT resource FROM events e WHERE e.id<n.id AND e.kind IN ('reference.added','reference.link') AND e.name=n.name AND e.hash=n.hash ORDER BY id DESC LIMIT 1),'') WHERE n.kind='reference.note';
        UPDATE files SET resource='legacy:' || name, latest=coalesce((SELECT max(e.id) FROM events e WHERE e.name=files.name AND e.hash=files.hash),0),
            bytes=coalesce((SELECT bytes FROM objects WHERE hash=files.hash),0);
        PRAGMA user_version=1;")?;
    }
    tx.execute_batch("
        CREATE TABLE IF NOT EXISTS pins(id INTEGER PRIMARY KEY REFERENCES events(id));
        CREATE TABLE IF NOT EXISTS pages(resource TEXT, page INTEGER, source TEXT, text TEXT, PRIMARY KEY(resource,page,source));
        CREATE TABLE IF NOT EXISTS diff_cache(old TEXT,new TEXT,suffix TEXT,version INTEGER,content BLOB,PRIMARY KEY(old,new,suffix));
        CREATE TABLE IF NOT EXISTS files_policy(resource TEXT PRIMARY KEY,policy TEXT NOT NULL);
        PRAGMA user_version=2;")?;
    reseal(&tx)?;
    tx.commit()?;
    Ok(db)
}

pub(super) fn append(db: &Connection, mut e: Entry) -> Result<i64> {
    if e.time.is_empty() {
        let now = chrono::Local::now();
        e.offset = Some(now.offset().local_minus_utc() / 60);
        e.time = now
            .with_timezone(&Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    }
    if e.session.is_empty() {
        e.session = get(db, "active")?;
    }
    db.execute("INSERT INTO events(time,kind,name,hash,parent,detail,resource,session,related,offset) VALUES(?,?,?,?,?,?,?,?,?,?)",
        params![e.time,e.kind,e.name,e.hash,e.parent,e.detail,e.resource,e.session,e.related,e.offset])?;
    e.id = db.last_insert_rowid();
    let last = get(db, "head")?;
    let digest = seal(&e, &last)?;
    db.execute(
        "UPDATE events SET digest=? WHERE id=?",
        params![digest, e.id],
    )?;
    set(db, "head", &digest)?;
    Ok(e.id)
}

fn seal(e: &Entry, last: &str) -> Result<String> {
    Ok(objects::hash(&serde_json::to_vec(&(
        last,
        e.id,
        &e.time,
        &e.kind,
        &e.name,
        &e.hash,
        &e.parent,
        &e.detail,
        &e.resource,
        &e.session,
        e.related,
        e.offset,
    ))?))
}

pub(super) fn reseal(db: &Connection) -> Result<()> {
    let mut head = String::new();
    let mut query = db.prepare(&format!("{SELECT} ORDER BY id"))?;
    let mut update = db.prepare("UPDATE events SET digest=? WHERE id=?")?;
    for item in query.query_map([], row)? {
        let e = item?;
        head = seal(&e, &head)?;
        update.execute(params![head, e.id])?;
    }
    set(db, "head", &head)
}

pub(super) fn validate(db: &Connection) -> Result<usize> {
    let check: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    ensure!(check == "ok", "数据库完整性校验失败");
    let mut query = db.prepare(&format!("{SELECT} ORDER BY id"))?;
    let mut head = String::new();
    let mut count = 0;
    for item in query.query_map([], row)? {
        let e = item?;
        head = seal(&e, &head)?;
        ensure!(e.digest == head, "事件 #{} 的内容或顺序已变化", e.id);
        count += 1;
    }
    ensure!(head == get(db, "head")?, "事件尾部不完整");
    ensure!(!db.query_row("SELECT EXISTS(SELECT 1 FROM events WHERE (hash!='' AND NOT EXISTS(SELECT 1 FROM objects WHERE objects.hash=events.hash)) OR (parent!='' AND NOT EXISTS(SELECT 1 FROM objects WHERE objects.hash=events.parent)) OR (related>0 AND NOT EXISTS(SELECT 1 FROM events e WHERE e.id=events.related)))",[],|r|r.get::<_,bool>(0))?,"历史引用缺失");
    ai::Activity::project(&list(db, "")?)?;
    Ok(count)
}

// Version 3 adds immutable activity event kinds. Leave untouched projects
// readable by old builds. A consistent copy precedes the first v3 write.
// SQLite refuses to VACUUM INTO an existing, non-empty destination.
pub(crate) fn backup_before_activity(db: &Connection, dir: &Path) -> Result<()> {
    if db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? >= 3
        || !db.query_row("SELECT EXISTS(SELECT 1 FROM events)", [], |r| {
            r.get::<_, bool>(0)
        })?
    {
        return Ok(());
    }
    validate(db)?;
    let path = dir.join(format!("history.sqlite.before-activity-{}", uid(db)?));
    let result = db.execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()]);
    if let Err(error) = result {
        anyhow::bail!("无法备份历史库，项目未升级。{error}");
    }
    let backup = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    validate(&backup)?;
    Ok(())
}

pub(crate) const SELECT:&str="SELECT id,time,kind,name,hash,detail,parent,resource,session,related,offset,digest, EXISTS(SELECT 1 FROM pins WHERE pins.id=events.id) FROM events";
pub(crate) fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        time: r.get(1)?,
        kind: r.get(2)?,
        name: r.get(3)?,
        hash: r.get(4)?,
        detail: r.get(5)?,
        parent: r.get(6)?,
        resource: r.get(7)?,
        session: r.get(8)?,
        related: r.get(9)?,
        offset: r.get(10)?,
        digest: r.get(11)?,
        pinned: r.get(12)?,
        ordinal: None,
    })
}
pub(crate) fn entry(db: &Connection, id: i64) -> Result<Entry> {
    Ok(db.query_row(&format!("{SELECT} WHERE id=?"), [id], row)?)
}
pub(crate) fn list(db: &Connection, filter: &str) -> Result<Vec<Entry>> {
    let mut query = db.prepare(&format!("{SELECT} {filter} ORDER BY id DESC"))?;
    let rows = query.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
