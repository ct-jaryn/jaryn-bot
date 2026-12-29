use anyhow::Result;
use bot_core::now;
use rusqlite::{params, Connection, Row};
use serde_json::{json, Value};

/// 生成中文 CJK 连续字 bigram，配合 SQLite FTS5 `unicode61` 实现零外部分词器的高召回中文检索。
pub fn chinese_bigrams(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for pair in chars.windows(2) {
        if is_cjk(pair[0]) && is_cjk(pair[1]) {
            let mut s = String::with_capacity(8);
            s.push(pair[0]);
            s.push(pair[1]);
            out.push(s);
        }
    }
    out.join(" ")
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF)
}

fn map_mem_row(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?,
        "scope": r.get::<_, String>(1)?,
        "key": r.get::<_, String>(2)?,
        "content": r.get::<_, String>(3)?,
        "tags": r.get::<_, String>(4)?,
        "updated_at": r.get::<_, i64>(5)?,
    }))
}

struct MemEntry<'a> {
    scope: &'a str,
    mkey: &'a str,
    content: &'a str,
    tags: &'a str,
    bigrams: &'a str,
}

pub fn save(
    conn: &Connection,
    scope: &str,
    mkey: &str,
    content: &str,
    tags: &str,
) -> Result<i64> {
    let ts = now();
    let bigrams = chinese_bigrams(&format!("{mkey} {content} {tags}"));
    let entry = MemEntry { scope, mkey, content, tags, bigrams: &bigrams };
    conn.execute_batch("SAVEPOINT mem_save;")?;
    match save_inner(conn, &entry, ts) {
        Ok(id) => {
            conn.execute_batch("RELEASE SAVEPOINT mem_save;")?;
            Ok(id)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK TO SAVEPOINT mem_save; RELEASE SAVEPOINT mem_save;");
            Err(e)
        }
    }
}

fn save_inner(conn: &Connection, e: &MemEntry<'_>, ts: i64) -> Result<i64> {
    let existing_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM memories WHERE scope = ? AND mkey = ?",
            params![e.scope, e.mkey],
            |r| r.get(0),
        )
        .ok();
    let row_id = if let Some(id) = existing_id {
        conn.execute(
            "UPDATE memories SET content = ?, tags = ?, bigrams = ?, updated_at = ? WHERE id = ?",
            params![e.content, e.tags, e.bigrams, ts, id],
        )?;
        conn.execute("DELETE FROM memories_fts WHERE rowid = ?", params![id])?;
        id
    } else {
        conn.execute(
            "INSERT INTO memories(scope, mkey, content, tags, bigrams, updated_at) VALUES(?, ?, ?, ?, ?, ?)",
            params![e.scope, e.mkey, e.content, e.tags, e.bigrams, ts],
        )?;
        conn.last_insert_rowid()
    };
    conn.execute(
        "INSERT INTO memories_fts(rowid, mkey, content, tags, bigrams) VALUES(?, ?, ?, ?, ?)",
        params![row_id, e.mkey, e.content, e.tags, e.bigrams],
    )?;
    Ok(row_id)
}

pub fn count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM memories", [], |r| r.get(0))
        .unwrap_or(0)
}

fn build_fts_query(trimmed: &str) -> String {
    let mut terms = Vec::new();
    for tok in trimmed.split(|c: char| !c.is_alphanumeric()) {
        if tok.chars().count() >= 2 && tok.is_ascii() {
            terms.push(format!("\"{tok}\""));
        }
    }
    for bg in chinese_bigrams(trimmed).split_whitespace() {
        terms.push(format!("\"{bg}\""));
    }
    if terms.is_empty() {
        let escaped = trimmed.replace('"', "");
        if !escaped.is_empty() {
            terms.push(format!("\"{escaped}\""));
        }
    }
    terms.join(" OR ")
}

fn search_fts(conn: &Connection, fts_q: &str, scope: Option<&str>, lim: i64) -> Vec<Value> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT m.id, m.scope, m.mkey, m.content, m.tags, m.updated_at
         FROM memories_fts f JOIN memories m ON m.id = f.rowid
         WHERE memories_fts MATCH ?1 AND (?2 IS NULL OR m.scope = ?2)
         ORDER BY bm25(memories_fts), m.updated_at DESC LIMIT ?3",
    ) else {
        return vec![];
    };
    let rows = match stmt.query_map(params![fts_q, scope, lim], map_mem_row) {
        Ok(it) => it.flatten().collect(),
        Err(_) => vec![],
    };
    rows
}

pub fn search(conn: &Connection, query: &str, scope: Option<&str>, limit: i64) -> Result<Vec<Value>> {
    let lim = limit.clamp(1, 50);
    let trimmed = query.trim();
    if trimmed.is_empty() {
        let mut stmt = conn.prepare(
            "SELECT id, scope, mkey, content, tags, updated_at FROM memories
             WHERE (?1 IS NULL OR scope = ?1) ORDER BY updated_at DESC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![scope, lim], map_mem_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        return Ok(rows);
    }

    let fts_q = build_fts_query(trimmed);
    if !fts_q.is_empty() {
        let hits = search_fts(conn, &fts_q, scope, lim);
        if !hits.is_empty() {
            return Ok(hits);
        }
    }

    let like_pat = format!("%{trimmed}%");
    let mut stmt = conn.prepare(
        "SELECT id, scope, mkey, content, tags, updated_at FROM memories
         WHERE (?1 IS NULL OR scope = ?1) AND (mkey LIKE ?2 OR content LIKE ?2 OR tags LIKE ?2)
         ORDER BY updated_at DESC LIMIT ?3",
    )?;
    let rows = stmt
        .query_map(params![scope, like_pat, lim], map_mem_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}
