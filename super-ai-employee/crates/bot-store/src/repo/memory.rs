use anyhow::{bail, Result};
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

/// 记忆写入前敏感密文拦截：禁止明文密码、Bearer Token、API Key 或 Cookie 混入长期记忆。
pub fn contains_secret_pattern(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let markers = [
        "-----begin ",
        "bearer eyj",
        "sk-ant-",
        "sk-proj-",
        "password=",
        "passwd=",
        "cookie: ",
        "authorization: bearer ",
    ];
    if markers.iter().any(|m| lower.contains(m)) {
        return true;
    }
    // 识别 `sk-` 开头且紧跟 >= 20 位字母数字的密钥片段
    for tok in text.split_whitespace() {
        if let Some(rest) = tok.strip_prefix("sk-") {
            if rest.len() >= 20 && rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')) {
                return true;
            }
        }
    }
    false
}

fn map_mem_row(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?,
        "scope": r.get::<_, String>(1)?,
        "key": r.get::<_, String>(2)?,
        "content": r.get::<_, String>(3)?,
        "tags": r.get::<_, String>(4)?,
        "updated_at": r.get::<_, i64>(5)?,
        "use_count": r.get::<_, i64>(6)?,
        "last_used_at": r.get::<_, i64>(7)?,
        "pinned": r.get::<_, i64>(8)? != 0,
        "entity_key": r.get::<_, String>(9)?,
    }))
}

pub struct MemoryUpsert<'a> {
    pub scope: &'a str,
    pub mkey: &'a str,
    pub content: &'a str,
    pub tags: &'a str,
    pub entity_key: &'a str,
    pub pinned: bool,
}

pub fn save(
    conn: &Connection,
    scope: &str,
    mkey: &str,
    content: &str,
    tags: &str,
) -> Result<i64> {
    save_full(
        conn,
        &MemoryUpsert { scope, mkey, content, tags, entity_key: "", pinned: false },
    )
}

pub fn save_full(conn: &Connection, input: &MemoryUpsert<'_>) -> Result<i64> {
    if contains_secret_pattern(input.content) || contains_secret_pattern(input.mkey) {
        bail!("安全边界：检测到疑似明文密码/API Key/Cookie，禁止写入长期记忆（请存入加密 Vault）");
    }
    let ts = now();
    let bigrams = chinese_bigrams(&format!("{} {} {} {}", input.mkey, input.content, input.tags, input.entity_key));
    conn.execute_batch("SAVEPOINT mem_save;")?;
    match save_inner(conn, input, &bigrams, ts) {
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

fn save_inner(conn: &Connection, e: &MemoryUpsert<'_>, bigrams: &str, ts: i64) -> Result<i64> {
    let existing_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM memories WHERE scope = ? AND mkey = ?",
            params![e.scope, e.mkey],
            |r| r.get(0),
        )
        .ok();
    let pin_i = if e.pinned { 1i64 } else { 0i64 };
    let row_id = if let Some(id) = existing_id {
        conn.execute(
            "UPDATE memories SET content=?, tags=?, bigrams=?, updated_at=?, entity_key=?, pinned=MAX(pinned, ?) WHERE id=?",
            params![e.content, e.tags, bigrams, ts, e.entity_key, pin_i, id],
        )?;
        conn.execute("DELETE FROM memories_fts WHERE rowid = ?", params![id])?;
        id
    } else {
        conn.execute(
            "INSERT INTO memories(scope, mkey, content, tags, bigrams, updated_at, entity_key, pinned) VALUES(?, ?, ?, ?, ?, ?, ?, ?)",
            params![e.scope, e.mkey, e.content, e.tags, bigrams, ts, e.entity_key, pin_i],
        )?;
        conn.last_insert_rowid()
    };
    conn.execute(
        "INSERT INTO memories_fts(rowid, mkey, content, tags, bigrams) VALUES(?, ?, ?, ?, ?)",
        params![row_id, e.mkey, e.content, e.tags, bigrams],
    )?;
    Ok(row_id)
}

pub fn set_pinned(conn: &Connection, id: i64, pinned: bool) -> Result<bool> {
    let n = conn.execute(
        "UPDATE memories SET pinned = ?, updated_at = ? WHERE id = ?",
        params![if pinned { 1 } else { 0 }, now(), id],
    )?;
    Ok(n > 0)
}

pub fn delete(conn: &Connection, id: i64) -> Result<bool> {
    conn.execute_batch("SAVEPOINT mem_del;")?;
    let res = (|| -> Result<bool> {
        let n = conn.execute("DELETE FROM memories WHERE id = ?", params![id])?;
        conn.execute("DELETE FROM memories_fts WHERE rowid = ?", params![id])?;
        conn.execute(
            "DELETE FROM memory_vectors WHERE source_kind = 'memory' AND source_id = ?",
            params![id.to_string()],
        )?;
        Ok(n > 0)
    })();
    match res {
        Ok(v) => {
            conn.execute_batch("RELEASE SAVEPOINT mem_del;")?;
            Ok(v)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK TO SAVEPOINT mem_del; RELEASE SAVEPOINT mem_del;");
            Err(e)
        }
    }
}

/// 命中即强化（艾宾浩斯访问强化机制）。
pub fn touch_used(conn: &Connection, ids: &[i64]) {
    let ts = now();
    for &id in ids {
        let _ = conn.execute(
            "UPDATE memories SET use_count = use_count + 1, last_used_at = ? WHERE id = ?",
            params![ts, id],
        );
    }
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
        "SELECT m.id, m.scope, m.mkey, m.content, m.tags, m.updated_at, m.use_count, m.last_used_at, m.pinned, m.entity_key
         FROM memories_fts f JOIN memories m ON m.id = f.rowid
         WHERE memories_fts MATCH ?1 AND (?2 IS NULL OR m.scope = ?2)
         ORDER BY m.pinned DESC, bm25(memories_fts), m.updated_at DESC LIMIT ?3",
    ) else {
        return vec![];
    };
    let res = match stmt.query_map(params![fts_q, scope, lim], map_mem_row) {
        Ok(it) => it.flatten().collect(),
        Err(_) => vec![],
    };
    res
}

/// 艾宾浩斯遗忘衰减 + 访问强化 + 置顶权重综合打分。
pub fn cognitive_score(item: &Value, now_ts: i64) -> f64 {
    let pinned = item["pinned"].as_bool().unwrap_or(false);
    let use_cnt = item["use_count"].as_i64().unwrap_or(0).max(0) as f64;
    let last_ts = item["last_used_at"]
        .as_i64()
        .filter(|t| *t > 0)
        .unwrap_or_else(|| item["updated_at"].as_i64().unwrap_or(now_ts));
    let age_days = ((now_ts - last_ts).max(0) as f64) / 86_400.0;
    let decay = (-std::f64::consts::LN_2 * age_days / 30.0).exp();
    let reinforce = 1.0 + (1.0 + use_cnt).ln() * 0.35;
    let pin_bonus = if pinned { 1.8 } else { 1.0 };
    decay * reinforce * pin_bonus
}

pub fn search(conn: &Connection, query: &str, scope: Option<&str>, limit: i64) -> Result<Vec<Value>> {
    let lim = limit.clamp(1, 50);
    let trimmed = query.trim();
    let mut rows = if trimmed.is_empty() {
        let mut stmt = conn.prepare(
            "SELECT id, scope, mkey, content, tags, updated_at, use_count, last_used_at, pinned, entity_key
             FROM memories WHERE (?1 IS NULL OR scope = ?1)
             ORDER BY pinned DESC, updated_at DESC LIMIT ?2",
        )?;
        let res = stmt
            .query_map(params![scope, lim], map_mem_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        res
    } else {
        let fts_q = build_fts_query(trimmed);
        let hits = if !fts_q.is_empty() {
            search_fts(conn, &fts_q, scope, (lim * 2).min(60))
        } else {
            vec![]
        };
        if !hits.is_empty() {
            hits
        } else {
            let like_pat = format!("%{trimmed}%");
            let mut stmt = conn.prepare(
                "SELECT id, scope, mkey, content, tags, updated_at, use_count, last_used_at, pinned, entity_key
                 FROM memories WHERE (?1 IS NULL OR scope = ?1)
                   AND (mkey LIKE ?2 OR content LIKE ?2 OR tags LIKE ?2 OR entity_key LIKE ?2)
                 ORDER BY pinned DESC, updated_at DESC LIMIT ?3",
            )?;
            let res = stmt
                .query_map(params![scope, like_pat, lim], map_mem_row)?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            res
        }
    };

    let ts = now();
    rows.sort_by(|a, b| {
        cognitive_score(b, ts)
            .partial_cmp(&cognitive_score(a, ts))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    rows.truncate(lim as usize);
    Ok(rows)
}
