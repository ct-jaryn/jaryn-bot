use anyhow::Result;
use bot_core::{gen_id, now};
use rusqlite::{params, Connection, Row};
use serde_json::{json, Value};

pub struct NewEpisode<'a> {
    pub task_id: &'a str,
    pub app_or_domain: &'a str,
    pub what_seen: &'a str,
    pub what_done: &'a str,
    pub outcome: &'a str,
    pub entities: &'a [String],
    pub screen_dhash: &'a str,
    pub thumb_path: &'a str,
}

fn map_ep(r: &Row<'_>) -> rusqlite::Result<Value> {
    let ent_str: String = r.get(7)?;
    let entities: Value = serde_json::from_str(&ent_str).unwrap_or_else(|_| json!([]));
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "task_id": r.get::<_, String>(1)?,
        "occurred_at": r.get::<_, i64>(2)?,
        "app_or_domain": r.get::<_, String>(3)?,
        "what_seen": r.get::<_, String>(4)?,
        "what_done": r.get::<_, String>(5)?,
        "outcome": r.get::<_, String>(6)?,
        "entities": entities,
        "screen_dhash": r.get::<_, String>(8)?,
        "thumb_path": r.get::<_, String>(9)?,
        "consolidated": r.get::<_, i64>(10)? != 0
    }))
}

pub fn insert(conn: &Connection, ep: &NewEpisode<'_>) -> Result<String> {
    let id = gen_id("ep");
    let ts = now();
    let entities_json = serde_json::to_string(ep.entities)?;
    conn.execute(
        "INSERT INTO episodes(id, task_id, occurred_at, app_or_domain, what_seen, what_done, outcome, entities_json, screen_dhash, thumb_path)
         VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            id,
            ep.task_id,
            ts,
            ep.app_or_domain,
            ep.what_seen,
            ep.what_done,
            ep.outcome,
            entities_json,
            ep.screen_dhash,
            ep.thumb_path
        ],
    )?;
    Ok(id)
}

pub fn list_recent(conn: &Connection, domain: Option<&str>, query: &str, limit: i64) -> Result<Vec<Value>> {
    let lim = limit.clamp(1, 100);
    let dom = domain.map(str::trim).filter(|s| !s.is_empty());
    let q = query.trim();
    if q.is_empty() {
        let mut stmt = conn.prepare(
            "SELECT id, task_id, occurred_at, app_or_domain, what_seen, what_done, outcome, entities_json, screen_dhash, thumb_path, consolidated
             FROM episodes WHERE (?1 IS NULL OR app_or_domain LIKE ?1)
             ORDER BY occurred_at DESC LIMIT ?2",
        )?;
        let dom_pat = dom.map(|d| format!("%{d}%"));
        let rows = stmt
            .query_map(params![dom_pat, lim], map_ep)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        return Ok(rows);
    }
    let like_q = format!("%{q}%");
    let dom_pat = dom.map(|d| format!("%{d}%"));
    let mut stmt = conn.prepare(
        "SELECT id, task_id, occurred_at, app_or_domain, what_seen, what_done, outcome, entities_json, screen_dhash, thumb_path, consolidated
         FROM episodes
         WHERE (?1 IS NULL OR app_or_domain LIKE ?1)
           AND (what_seen LIKE ?2 OR what_done LIKE ?2 OR app_or_domain LIKE ?2 OR entities_json LIKE ?2)
         ORDER BY occurred_at DESC LIMIT ?3",
    )?;
    let rows = stmt
        .query_map(params![dom_pat, like_q, lim], map_ep)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn list_unconsolidated(conn: &Connection, limit: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, task_id, occurred_at, app_or_domain, what_seen, what_done, outcome, entities_json, screen_dhash, thumb_path, consolidated
         FROM episodes WHERE consolidated = 0 ORDER BY occurred_at ASC LIMIT ?",
    )?;
    let rows = stmt
        .query_map(params![limit.clamp(1, 200)], map_ep)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn mark_consolidated(conn: &Connection, ids: &[String]) -> Result<usize> {
    let mut count = 0;
    for id in ids {
        count += conn.execute("UPDATE episodes SET consolidated = 1 WHERE id = ?", params![id])?;
    }
    Ok(count)
}

/// 保留最近 `max_retained` 条情景，超出上限按时间由旧到新滚动裁剪。
pub fn prune_excess(conn: &Connection, max_retained: i64) -> Result<usize> {
    let keep = max_retained.max(100);
    let deleted = conn.execute(
        "DELETE FROM episodes WHERE id NOT IN (SELECT id FROM episodes ORDER BY occurred_at DESC LIMIT ?)",
        params![keep],
    )?;
    Ok(deleted)
}

pub fn count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM episodes", [], |r| r.get(0))
        .unwrap_or(0)
}
