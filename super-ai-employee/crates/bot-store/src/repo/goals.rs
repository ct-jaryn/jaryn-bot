use anyhow::Result;
use bot_core::{format_local_datetime, gen_id, now};
use rusqlite::{params, Connection, Row};
use serde_json::{json, Value};

pub struct NewGoalNode<'a> {
    pub task_id: &'a str,
    pub parent_id: &'a str,
    pub phase_kind: &'a str,
    pub objective: &'a str,
    pub acceptance: &'a str,
    pub status: &'a str,
    pub cadence_json: &'a str,
    pub next_wake_at: i64,
}

pub struct NewReflection<'a> {
    pub task_id: &'a str,
    pub node_id: &'a str,
    pub observed_outcome: &'a str,
    pub gap_analysis: &'a str,
    pub next_adjustment: &'a str,
    pub metrics_json: &'a str,
}

fn map_node(r: &Row<'_>) -> rusqlite::Result<Value> {
    let wake: i64 = r.get(9)?;
    let upd: i64 = r.get(11)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "task_id": r.get::<_, String>(1)?,
        "parent_id": r.get::<_, String>(2)?,
        "phase_kind": r.get::<_, String>(3)?,
        "objective": r.get::<_, String>(4)?,
        "acceptance": r.get::<_, String>(5)?,
        "status": r.get::<_, String>(6)?,
        "cadence": serde_json::from_str::<Value>(&r.get::<_, String>(7)?).unwrap_or_default(),
        "retry_count": r.get::<_, i64>(8)?,
        "next_wake_at": wake,
        "next_wake_text": if wake > 0 { format_local_datetime(wake) } else { String::new() },
        "summary": serde_json::from_str::<Value>(&r.get::<_, String>(10)?).unwrap_or_default(),
        "updated_at": upd,
    }))
}

pub fn insert_node(conn: &Connection, node: &NewGoalNode<'_>) -> Result<String> {
    let id = gen_id("gn");
    conn.execute(
        "INSERT INTO goal_nodes(id, task_id, parent_id, phase_kind, objective, acceptance, status, cadence_json, retry_count, next_wake_at, summary_json, updated_at)
         VALUES(?, ?, ?, ?, ?, ?, ?, ?, 0, ?, '{}', ?)",
        params![
            id,
            node.task_id,
            node.parent_id,
            node.phase_kind,
            node.objective,
            node.acceptance,
            node.status,
            node.cadence_json,
            node.next_wake_at,
            now()
        ],
    )?;
    Ok(id)
}

pub fn list_nodes_by_task(conn: &Connection, task_id: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, task_id, parent_id, phase_kind, objective, acceptance, status, cadence_json, retry_count, next_wake_at, summary_json, updated_at
         FROM goal_nodes WHERE task_id = ? ORDER BY rowid ASC",
    )?;
    let res = stmt
        .query_map(params![task_id], map_node)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(res)
}

pub fn update_node_state(
    conn: &Connection,
    node_id: &str,
    status: &str,
    retry_count: i64,
    next_wake_at: i64,
    summary_json: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE goal_nodes SET status=?, retry_count=?, next_wake_at=?, summary_json=?, updated_at=? WHERE id=?",
        params![status, retry_count, next_wake_at, summary_json, now(), node_id],
    )?;
    Ok(())
}

pub fn find_due_goal_task(conn: &Connection, now_ts: i64) -> Option<String> {
    conn.query_row(
        "SELECT g.task_id FROM goal_nodes g
         JOIN tasks t ON t.id = g.task_id
         WHERE g.status IN ('active', 'pending')
           AND g.next_wake_at > 0 AND g.next_wake_at <= ?1
           AND t.status IN ('queued', 'paused')
         ORDER BY g.next_wake_at ASC LIMIT 1",
        params![now_ts],
        |r| r.get(0),
    )
    .ok()
}

pub fn insert_reflection(conn: &Connection, r: &NewReflection<'_>) -> Result<String> {
    let id = gen_id("ref");
    conn.execute(
        "INSERT INTO goal_reflections(id, task_id, node_id, created_at, observed_outcome, gap_analysis, next_adjustment, metrics_json)
         VALUES(?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            id,
            r.task_id,
            r.node_id,
            now(),
            r.observed_outcome,
            r.gap_analysis,
            r.next_adjustment,
            r.metrics_json
        ],
    )?;
    Ok(id)
}

pub fn list_reflections(conn: &Connection, task_id: &str, limit: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, task_id, node_id, created_at, observed_outcome, gap_analysis, next_adjustment, metrics_json
         FROM goal_reflections WHERE task_id = ? ORDER BY created_at DESC LIMIT ?",
    )?;
    let res = stmt
        .query_map(params![task_id, limit.clamp(1, 50)], |r| {
            let ts: i64 = r.get(3)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "task_id": r.get::<_, String>(1)?,
                "node_id": r.get::<_, String>(2)?,
                "created_at": ts,
                "created_text": format_local_datetime(ts),
                "observed_outcome": r.get::<_, String>(4)?,
                "gap_analysis": r.get::<_, String>(5)?,
                "next_adjustment": r.get::<_, String>(6)?,
                "metrics": serde_json::from_str::<Value>(&r.get::<_, String>(7)?).unwrap_or_default(),
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(res)
}
