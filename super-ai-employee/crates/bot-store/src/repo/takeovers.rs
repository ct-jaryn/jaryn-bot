use anyhow::{Context, Result};
use bot_core::{format_local_datetime, gen_id, now};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct NewTakeover<'a> {
    pub task_id: &'a str,
    pub reason_kind: &'a str,
    pub summary: &'a str,
    pub window_title: &'a str,
    pub url: &'a str,
    pub screenshot_path: &'a str,
}

pub fn find_open_for_task(conn: &Connection, task_id: &str) -> Option<(String, String)> {
    conn.query_row(
        "SELECT id, screenshot_path FROM human_takeovers WHERE task_id = ?1 AND status = 'open' ORDER BY created_at DESC LIMIT 1",
        params![task_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .ok()
}

pub fn insert(conn: &Connection, req: &NewTakeover<'_>) -> Result<String> {
    let id = gen_id("hitl");
    conn.execute(
        "INSERT INTO human_takeovers(id, task_id, reason_kind, summary, window_title, url, screenshot_path, status, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 'open', ?8)",
        params![
            id,
            req.task_id,
            req.reason_kind,
            req.summary,
            req.window_title,
            req.url,
            req.screenshot_path,
            now()
        ],
    )?;
    Ok(id)
}

pub fn find_any_open(conn: &Connection) -> Result<Option<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, task_id, reason_kind, summary, window_title, url, screenshot_path, created_at
         FROM human_takeovers WHERE status = 'open' ORDER BY created_at DESC LIMIT 1",
    )?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        Ok(Some(json!({
            "id": row.get::<_, String>(0)?,
            "task_id": row.get::<_, String>(1)?,
            "reason_kind": row.get::<_, String>(2)?,
            "summary": row.get::<_, String>(3)?,
            "window_title": row.get::<_, String>(4)?,
            "url": row.get::<_, String>(5)?,
            "screenshot_path": row.get::<_, String>(6)?,
            "created_at": row.get::<_, i64>(7)?,
        })))
    } else {
        Ok(None)
    }
}

pub fn get_status(conn: &Connection, takeover_id: &str) -> Result<(String, String)> {
    conn.query_row(
        "SELECT task_id, status FROM human_takeovers WHERE id = ?",
        params![takeover_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .with_context(|| format!("未找到接管工单：{takeover_id}"))
}

pub fn mark_resolved(conn: &Connection, takeover_id: &str, human_note: &str) -> Result<()> {
    conn.execute(
        "UPDATE human_takeovers SET status = 'resolved', resolved_at = ?1, human_note = ?2 WHERE id = ?3",
        params![now(), human_note, takeover_id],
    )?;
    Ok(())
}

pub fn list_open_for_task(conn: &Connection, task_id: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, reason_kind, summary, window_title, url, screenshot_path, status, created_at
         FROM human_takeovers WHERE task_id = ? AND status = 'open' ORDER BY created_at DESC",
    )?;
    let rows = stmt
        .query_map(params![task_id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "reason_kind": r.get::<_, String>(1)?,
                "summary": r.get::<_, String>(2)?,
                "window_title": r.get::<_, String>(3)?,
                "url": r.get::<_, String>(4)?,
                "screenshot_path": r.get::<_, String>(5)?,
                "status": r.get::<_, String>(6)?,
                "created_at": r.get::<_, i64>(7)?,
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn list_protected_screenshots(conn: &Connection) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT screenshot_path FROM human_takeovers WHERE status = 'open' AND screenshot_path != ''",
    ) else {
        return vec![];
    };
    let res = match stmt.query_map([], |r| r.get::<_, String>(0)) {
        Ok(it) => it.flatten().collect(),
        Err(_) => vec![],
    };
    res
}

pub fn list_recent(conn: &Connection) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, task_id, reason_kind, summary, window_title, url, screenshot_path, status, created_at, human_note
         FROM human_takeovers ORDER BY created_at DESC LIMIT 50",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let ts: i64 = r.get(8)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "task_id": r.get::<_, String>(1)?,
                "reason_kind": r.get::<_, String>(2)?,
                "summary": r.get::<_, String>(3)?,
                "window_title": r.get::<_, String>(4)?,
                "url": r.get::<_, String>(5)?,
                "screenshot_path": r.get::<_, String>(6)?,
                "status": r.get::<_, String>(7)?,
                "created_at": ts,
                "created_text": format_local_datetime(ts),
                "human_note": r.get::<_, String>(9)?,
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}
