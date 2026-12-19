// Objects are immutable. Deltas refer to earlier objects and always reconstruct exact bytes.
use anyhow::{ensure, Result};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::io::Read;

pub const LIMIT: usize = 64 * 1024 * 1024;

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn read(db: &Connection, key: &str) -> Result<Vec<u8>> {
    decode(db, key, 0)
}

fn decode(db: &Connection, key: &str, level: usize) -> Result<Vec<u8>> {
    ensure!(level <= 8, "版本依赖过深");
    let (base, left, right, packed, encoded): (String, usize, usize, Vec<u8>, bool) = db
        .query_row(
            "SELECT base,prefix,suffix,data,encoded FROM objects WHERE hash=?",
            [key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
    let data = if encoded {
        let mut output = Vec::new();
        zstd::Decoder::new(&packed[..])?
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut output)?;
        output
    } else {
        packed
    };
    let bytes = if base.is_empty() {
        data
    } else {
        let prev = decode(db, &base, level + 1)?;
        ensure!(
            left <= prev.len() && right <= prev.len() - left,
            "差异数据损坏"
        );
        [&prev[..left], &data, &prev[prev.len() - right..]].concat()
    };
    ensure!(
        bytes.len() <= LIMIT && hash(&bytes) == key,
        "版本校验失败，无法恢复"
    );
    Ok(bytes)
}

pub fn put(db: &Connection, data: &[u8], parent: &str, text: bool) -> Result<String> {
    ensure!(data.len() <= LIMIT, "单个文件超过 64 MiB");
    let key = hash(data);
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM objects WHERE hash=?)",
        [&key],
        |r| r.get::<_, bool>(0),
    )? {
        return Ok(key);
    }
    let mut packed = zstd::encode_all(data, 3)?;
    let mut encoded = true;
    if packed.len() >= data.len() {
        packed = data.to_vec();
        encoded = false
    }
    let (mut base, mut left, mut right, mut depth) = ("", 0, 0, 0);
    if text && !parent.is_empty() {
        let d: usize = db.query_row("SELECT depth FROM objects WHERE hash=?", [parent], |r| {
            r.get(0)
        })?;
        if d < 8 {
            let old = read(db, parent)?;
            let start = old.iter().zip(data).take_while(|(a, b)| a == b).count();
            let end = old[start..]
                .iter()
                .rev()
                .zip(data[start..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            let delta = zstd::encode_all(&data[start..data.len() - end], 3)?;
            if (delta.len() + 64) * 10 < packed.len() * 7 {
                (base, left, right, depth) = (parent, start, end, d + 1);
                packed = delta;
                encoded = true;
            }
        }
    }
    db.execute(
        "INSERT INTO objects VALUES(?,?,?,?,?,?,?,?)",
        params![key, base, left, right, depth, packed, encoded, data.len()],
    )?;
    Ok(key)
}

pub fn bytes(db: &Connection) -> Result<i64> {
    Ok(db.query_row(
        "SELECT coalesce(sum(length(data)),0) FROM objects",
        [],
        |r| r.get(0),
    )?)
}
pub fn put_with_quota(
    db: &Connection,
    data: &[u8],
    parent: &str,
    used: &mut i64,
    quota: i64,
) -> Result<Option<String>> {
    db.execute_batch("SAVEPOINT incoming")?;
    let before = db.total_changes();
    let key = put(db, data, parent, true)?;
    let added = if db.total_changes() == before {
        0
    } else {
        db.query_row(
            "SELECT length(data) FROM objects WHERE hash=?",
            [&key],
            |r| r.get::<_, i64>(0),
        )?
    };
    if added > 0 && quota > 0 && *used + added > quota * 1024 * 1024 {
        db.execute_batch("ROLLBACK TO incoming; RELEASE incoming;")?;
        return Ok(None);
    }
    *used += added;
    db.execute_batch("RELEASE incoming;")?;
    Ok(Some(key))
}
