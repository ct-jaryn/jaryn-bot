use anyhow::{Context, Result};
use bot_core::{format_local_datetime, gen_id, now};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct NewApproval<'a> {
    pub task_id: &'a str,
    pub tool: &'a str,
    pub risk_tier: &'a str,
    pub target: &'a str,
    pub reason: &'a str,
    pub args_summary: &'a str,
}

pub fn create_or_reuse(conn: &Connection, req: &NewApproval<'_>) -> Result<(String, bool)> {
    if let Ok(existing) = conn.query_row(
        "SELECT id FROM approvals WHERE task_id = ?1 AND tool = ?2 AND target = ?3 AND status = 'pending' LIMIT 1",
        params![req.task_id, req.tool, req.target],
        |r| r.get::<_, String>(0),
    ) {
        return Ok((existing, true));
    }
    let id = gen_id("appr");
    conn.execute(
        "INSERT INTO approvals(id, task_id, tool, risk_tier, target, reason, args_summary, status, scope, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', 'once', ?8)",
        params![
            id,
            req.task_id,
            req.tool,
            req.risk_tier,
            req.target,
            req.reason,
            req.args_summary,
            now()
        ],
    )?;
    Ok((id, false))
}

pub fn get_status(conn: &Connection, approval_id: &str) -> Result<(String, String)> {
    conn.query_row(
        "SELECT task_id, status FROM approvals WHERE id = ?",
        params![approval_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .with_context(|| format!("未找到审批单：{approval_id}"))
}

pub fn mark_resolved(
    conn: &Connection,
    approval_id: &str,
    status: &str,
    scope: &str,
    note: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE approvals SET status = ?1, scope = ?2, resolved_at = ?3, resolved_by = 'human', resolution_note = ?4 WHERE id = ?5",
        params![status, scope, now(), note, approval_id],
    )?;
    Ok(())
}

pub fn consume_matching_grant(
    conn: &Connection,
    task_id: &str,
    tool: &str,
    target: &str,
) -> Result<Option<(String, String)>> {
    let granted: Option<(String, String)> = conn
        .query_row(
            "SELECT id, scope FROM approvals
             WHERE status = 'approved'
               AND tool = ?1
               AND (target = ?2 OR target = '*')
               AND (
                   scope = 'always'
                   OR (scope = 'session' AND task_id = ?3)
                   OR (scope = 'once' AND (task_id = ?3 OR ?3 = ''))
               )
             ORDER BY resolved_at DESC LIMIT 1",
            params![tool, target, task_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    if let Some((ref aid, ref scope)) = granted {
        if scope == "once" {
            let changed = conn.execute(
                "UPDATE approvals SET status = 'consumed' WHERE id = ?1 AND status = 'approved'",
                params![aid],
            )?;
            if changed == 0 {
                return Ok(None);
            }
        }
    }
    Ok(granted)
}

pub fn count_pending(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM approvals WHERE status = 'pending'",
        [],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

pub fn list_pending_for_task(conn: &Connection, task_id: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, tool, risk_tier, target, reason, status, scope, created_at
         FROM approvals WHERE task_id = ? AND status = 'pending' ORDER BY created_at DESC",
    )?;
    let rows = stmt
        .query_map(params![task_id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "tool": r.get::<_, String>(1)?,
                "risk_tier": r.get::<_, String>(2)?,
                "target": r.get::<_, String>(3)?,
                "reason": r.get::<_, String>(4)?,
                "status": r.get::<_, String>(5)?,
                "scope": r.get::<_, String>(6)?,
                "created_at": r.get::<_, i64>(7)?,
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn list_recent(conn: &Connection) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, task_id, tool, risk_tier, target, reason, args_summary, status, scope, created_at, resolution_note
         FROM approvals ORDER BY created_at DESC LIMIT 80",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let ts: i64 = r.get(9)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "task_id": r.get::<_, String>(1)?,
                "tool": r.get::<_, String>(2)?,
                "risk_tier": r.get::<_, String>(3)?,
                "target": r.get::<_, String>(4)?,
                "reason": r.get::<_, String>(5)?,
                "args_summary": r.get::<_, String>(6)?,
                "status": r.get::<_, String>(7)?,
                "scope": r.get::<_, String>(8)?,
                "created_at": ts,
                "created_text": format_local_datetime(ts),
                "resolution_note": r.get::<_, String>(10)?,
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}
