use anyhow::Result;
use bot_core::{now, TaskStatus};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct NewCheckpoint<'a> {
    pub task_id: &'a str,
    pub stage_no: i64,
    pub summary: &'a str,
    pub window_title: &'a str,
    pub url: &'a str,
    pub screenshot_path: &'a str,
    pub payload_json: &'a str,
}

pub fn insert(conn: &Connection, cp: &NewCheckpoint<'_>) -> Result<i64> {
    conn.execute(
        "INSERT INTO task_checkpoints(task_id, stage_no, summary, window_title, url, screenshot_path, payload_json, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            cp.task_id,
            cp.stage_no,
            cp.summary,
            cp.window_title,
            cp.url,
            cp.screenshot_path,
            cp.payload_json,
            now()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn advance_task_progress(
    conn: &Connection,
    task_id: &str,
    next_steps: i64,
    status: TaskStatus,
    note: &str,
) -> Result<()> {
    let ts = now();
    conn.execute(
        "UPDATE tasks SET steps_used = ?1, lease_expires = ?2, status = ?3, updated_at = ?4, note = ?5 WHERE id = ?6",
        params![next_steps, ts + 1800, status.as_str(), ts, note, task_id],
    )?;
    Ok(())
}

pub fn list_recent_screenshots(conn: &Connection, limit: i64) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT screenshot_path FROM task_checkpoints WHERE screenshot_path != '' ORDER BY id DESC LIMIT ?",
    ) else {
        return vec![];
    };
    let res = match stmt.query_map(params![limit.clamp(1, 200)], |r| r.get::<_, String>(0)) {
        Ok(it) => it.flatten().collect(),
        Err(_) => vec![],
    };
    res
}

pub fn list_recent(conn: &Connection, task_id: &str, limit: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, stage_no, summary, window_title, url, screenshot_path, payload_json, created_at
         FROM task_checkpoints WHERE task_id = ?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![task_id, limit.clamp(1, 50)], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "stage_no": r.get::<_, i64>(1)?,
                "summary": r.get::<_, String>(2)?,
                "window_title": r.get::<_, String>(3)?,
                "url": r.get::<_, String>(4)?,
                "screenshot_path": r.get::<_, String>(5)?,
                "payload": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).unwrap_or_default(),
                "created_at": r.get::<_, i64>(7)?,
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}
