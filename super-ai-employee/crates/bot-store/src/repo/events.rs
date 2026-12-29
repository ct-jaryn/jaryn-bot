use anyhow::Result;
use bot_core::{format_local_datetime, now};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub fn append(
    conn: &Connection,
    task_id: &str,
    actor: &str,
    kind: &str,
    detail: &Value,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO events(task_id, at, actor, kind, detail_json) VALUES(?, ?, ?, ?, ?)",
        params![task_id, now(), actor, kind, detail.to_string()],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_recent(conn: &Connection, limit: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT seq, task_id, at, actor, kind, detail_json FROM events ORDER BY seq DESC LIMIT ?",
    )?;
    let rows = stmt
        .query_map(params![limit.clamp(1, 200)], |r| {
            let at: i64 = r.get(2)?;
            Ok(json!({
                "seq": r.get::<_, i64>(0)?,
                "task_id": r.get::<_, String>(1)?,
                "at": at,
                "at_text": format_local_datetime(at),
                "actor": r.get::<_, String>(3)?,
                "kind": r.get::<_, String>(4)?,
                "detail": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or_default(),
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn all_details_concat(conn: &Connection) -> String {
    conn.query_row(
        "SELECT COALESCE(group_concat(detail_json, ' '), '') FROM events",
        [],
        |r| r.get(0),
    )
    .unwrap_or_default()
}
