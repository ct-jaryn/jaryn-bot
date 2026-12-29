use anyhow::{ensure, Result};
use bot_core::{format_local_datetime, now};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub fn upsert_active(conn: &Connection, session_id: &str, project_id: &str, task_id: &str) -> Result<()> {
    let ts = now();
    conn.execute(
        "INSERT INTO baizhi_sessions(session_id, project_id, task_id, status, created_at, updated_at, archived)
         VALUES(?1, ?2, ?3, 'active', ?4, ?4, 0)
         ON CONFLICT(session_id) DO UPDATE SET
           project_id = excluded.project_id,
           task_id = excluded.task_id,
           status = 'active',
           updated_at = excluded.updated_at,
           archived = 0",
        params![session_id, project_id, task_id, ts],
    )?;
    Ok(())
}

pub fn list_sessions(conn: &Connection, include_archived: bool) -> Result<Vec<Value>> {
    let sql = if include_archived {
        "SELECT session_id, project_id, task_id, status, created_at, updated_at, archived FROM baizhi_sessions ORDER BY updated_at DESC LIMIT 80"
    } else {
        "SELECT session_id, project_id, task_id, status, created_at, updated_at, archived FROM baizhi_sessions WHERE archived = 0 ORDER BY updated_at DESC LIMIT 80"
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([], |r| {
            let upd: i64 = r.get(5)?;
            Ok(json!({
                "session_id": r.get::<_, String>(0)?,
                "project_id": r.get::<_, String>(1)?,
                "task_id": r.get::<_, String>(2)?,
                "status": r.get::<_, String>(3)?,
                "created_at": r.get::<_, i64>(4)?,
                "updated_at": upd,
                "updated_text": format_local_datetime(upd),
                "archived": r.get::<_, i64>(6)? != 0
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn archive_session(conn: &Connection, session_id: &str) -> Result<bool> {
    let n = conn.execute(
        "UPDATE baizhi_sessions SET archived = 1, status = 'archived', updated_at = ?1 WHERE session_id = ?2",
        params![now(), session_id],
    )?;
    Ok(n > 0)
}

pub fn list_skills_by_category(conn: &Connection, category: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT slug, name, category, steps_json, updated_at FROM skills WHERE category = ?1 OR ?1 = '' ORDER BY slug ASC",
    )?;
    let rows = stmt
        .query_map(params![category], |r| {
            let upd: i64 = r.get(4)?;
            Ok(json!({
                "slug": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "category": r.get::<_, String>(2)?,
                "steps": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or_default(),
                "updated_at": upd,
                "updated_text": format_local_datetime(upd)
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn upsert_skill(
    conn: &Connection,
    slug: &str,
    name: &str,
    category: &str,
    steps: &[String],
) -> Result<()> {
    let slug = slug.trim();
    ensure!(!slug.is_empty() && slug.len() <= 80, "技能 slug 不能为空且 ≤ 80 字符");
    ensure!(
        slug.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')),
        "技能 slug 仅允许字母、数字、横杠与下划线"
    );
    ensure!(!name.trim().is_empty(), "技能名称不能为空");
    ensure!(!steps.is_empty(), "技能 SOP 步骤不能为空");
    conn.execute(
        "INSERT OR REPLACE INTO skills(slug, name, category, steps_json, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)",
        params![slug, name.trim(), category.trim(), serde_json::to_string(steps)?, now()],
    )?;
    Ok(())
}

pub fn delete_skill(conn: &Connection, slug: &str) -> Result<bool> {
    let n = conn.execute("DELETE FROM skills WHERE slug = ?", params![slug])?;
    Ok(n > 0)
}
