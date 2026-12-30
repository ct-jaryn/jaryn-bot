use anyhow::{Context, Result};
use bot_core::{format_local_datetime, now, TaskStatus};
use rusqlite::{params, Connection, Row};
use serde_json::{json, Value};

pub struct NewTaskRow<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub category: &'a str,
    pub goal: &'a str,
    pub schedule_json: &'a str,
    pub budget_json: &'a str,
    pub baizhi_project_id: &'a str,
    pub baizhi_project_name: &'a str,
    pub model: &'a str,
    pub next_due: Option<i64>,
}

const SELECT_COLS: &str = "id, name, category, goal, status, schedule_json, budget_json, \
    baizhi_project_id, baizhi_project_name, baizhi_session_id, model, \
    steps_used, failures, next_due, created_at, updated_at, note";

fn map_task_row(r: &Row<'_>) -> rusqlite::Result<Value> {
    let next_due: Option<i64> = r.get(13)?;
    let updated: i64 = r.get(15)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "name": r.get::<_, String>(1)?,
        "category": r.get::<_, String>(2)?,
        "goal": r.get::<_, String>(3)?,
        "status": r.get::<_, String>(4)?,
        "schedule": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or_default(),
        "budget": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).unwrap_or_default(),
        "baizhi_project_id": r.get::<_, String>(7)?,
        "baizhi_project_name": r.get::<_, String>(8)?,
        "baizhi_session_id": r.get::<_, String>(9)?,
        "model": r.get::<_, String>(10)?,
        "steps_used": r.get::<_, i64>(11)?,
        "failures": r.get::<_, i64>(12)?,
        "next_due": next_due,
        "next_due_text": next_due.map(format_local_datetime).unwrap_or_default(),
        "created_at": r.get::<_, i64>(14)?,
        "updated_at": updated,
        "updated_text": format_local_datetime(updated),
        "note": r.get::<_, String>(16)?,
    }))
}

pub fn insert(conn: &Connection, row: &NewTaskRow<'_>) -> Result<()> {
    let ts = now();
    conn.execute(
        "INSERT INTO tasks(
            id, name, category, goal, status, schedule_json, budget_json,
            baizhi_project_id, baizhi_project_name, model, next_due, created_at, updated_at
        ) VALUES(?1, ?2, ?3, ?4, 'queued', ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![
            row.id,
            row.name,
            row.category,
            row.goal,
            row.schedule_json,
            row.budget_json,
            row.baizhi_project_id,
            row.baizhi_project_name,
            row.model,
            row.next_due,
            ts
        ],
    )?;
    Ok(())
}

pub fn list(conn: &Connection) -> Result<Vec<Value>> {
    let sql = format!("SELECT {SELECT_COLS} FROM tasks ORDER BY updated_at DESC LIMIT 100");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([], map_task_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn list_stale_finished_ids(conn: &Connection, older_than_ts: i64) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT id FROM tasks WHERE status IN ('completed','cancelled','failed') AND updated_at < ?",
    ) else {
        return vec![];
    };
    let res = match stmt.query_map(params![older_than_ts], |r| r.get::<_, String>(0)) {
        Ok(it) => it.flatten().collect(),
        Err(_) => vec![],
    };
    res
}

pub fn count_running(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM tasks WHERE status = 'running'", [], |r| r.get(0))
        .unwrap_or(0)
}

pub fn get(conn: &Connection, task_id: &str) -> Result<Value> {
    let sql = format!("SELECT {SELECT_COLS} FROM tasks WHERE id = ?");
    conn.query_row(&sql, params![task_id], map_task_row)
        .with_context(|| format!("未找到任务：{task_id}"))
}

pub fn get_status(conn: &Connection, task_id: &str) -> Result<String> {
    conn.query_row("SELECT status FROM tasks WHERE id = ?", params![task_id], |r| r.get(0))
        .with_context(|| format!("未找到任务：{task_id}"))
}

pub fn get_budget_progress(conn: &Connection, task_id: &str) -> Result<(i64, Value)> {
    let (steps, b_json): (i64, String) = conn
        .query_row(
            "SELECT steps_used, budget_json FROM tasks WHERE id = ?",
            params![task_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .with_context(|| format!("未找到任务：{task_id}"))?;
    Ok((steps, serde_json::from_str(&b_json).unwrap_or_default()))
}

pub fn set_status(conn: &Connection, task_id: &str, status: TaskStatus, note: &str) -> Result<()> {
    conn.execute(
        "UPDATE tasks SET status = ?1, updated_at = ?2, note = ?3 WHERE id = ?4",
        params![status.as_str(), now(), note, task_id],
    )?;
    Ok(())
}

pub fn transition_if_matches(
    conn: &Connection,
    task_id: &str,
    from: TaskStatus,
    to: TaskStatus,
    note: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE tasks SET status = ?1, updated_at = ?2, note = ?3 WHERE id = ?4 AND status = ?5",
        params![to.as_str(), now(), note, task_id, from.as_str()],
    )?;
    Ok(())
}

pub fn claim_lease(conn: &Connection, task_id: &str, lease_id: &str, ttl_secs: i64) -> Result<()> {
    let ts = now();
    let changed = conn.execute(
        "UPDATE tasks SET status = 'running', lease_id = ?1, lease_expires = ?2, updated_at = ?3
         WHERE id = ?4 AND status NOT IN ('waiting_human', 'waiting_approval')",
        params![lease_id, ts + ttl_secs, ts, task_id],
    )?;
    anyhow::ensure!(changed == 1, "无法为任务 {task_id} 申领执行租约（不存在或正等待人工处理）");
    Ok(())
}

pub fn renew_lease(conn: &Connection, task_id: &str, ttl_secs: i64) -> Result<()> {
    let ts = now();
    conn.execute(
        "UPDATE tasks SET lease_expires = ?1, updated_at = ?2 WHERE id = ?3 AND status = 'running'",
        params![ts + ttl_secs, ts, task_id],
    )?;
    Ok(())
}

pub fn set_session_id(conn: &Connection, task_id: &str, session_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE tasks SET baizhi_session_id = ?1, updated_at = ?2 WHERE id = ?3",
        params![session_id, now(), task_id],
    )?;
    Ok(())
}

pub fn finish_round(
    conn: &Connection,
    task_id: &str,
    status: TaskStatus,
    next_due: Option<i64>,
    note: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE tasks SET status = ?1, next_due = ?2, updated_at = ?3, note = ?4 WHERE id = ?5",
        params![status.as_str(), next_due, now(), note, task_id],
    )?;
    Ok(())
}

pub fn record_failure(conn: &Connection, task_id: &str, max_failures: i64, err_msg: &str) -> Result<i64> {
    let prev: i64 = conn
        .query_row("SELECT failures FROM tasks WHERE id = ?", params![task_id], |r| r.get(0))
        .unwrap_or(0);
    let next = prev + 1;
    let status = if next >= max_failures.max(1) {
        TaskStatus::Failed
    } else {
        TaskStatus::Paused
    };
    conn.execute(
        "UPDATE tasks SET status = ?1, failures = ?2, updated_at = ?3, note = ?4 WHERE id = ?5",
        params![status.as_str(), next, now(), err_msg, task_id],
    )?;
    Ok(next)
}

pub fn find_due_task(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT id FROM tasks WHERE status = 'queued' AND next_due IS NOT NULL AND next_due <= ?1 ORDER BY next_due ASC LIMIT 1",
        params![now()],
        |r| r.get(0),
    )
    .ok()
}

pub fn find_expired_running(conn: &Connection, ts: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM tasks WHERE status = 'running' AND (lease_expires = 0 OR lease_expires < ?)",
    )?;
    let ids = stmt
        .query_map(params![ts], |r| r.get(0))?
        .collect::<std::result::Result<Vec<String>, _>>()?;
    Ok(ids)
}
