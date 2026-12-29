use anyhow::{bail, ensure, Result};
use bot_core::now;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PolicyRuleRow {
    pub id: i64,
    pub effect: String,
    pub tool_pattern: String,
    pub target_prefix: String,
    pub risk_tier: String,
    pub note: String,
    pub created_at: i64,
}

pub struct NewPolicyRule<'a> {
    pub effect: &'a str,
    pub tool_pattern: &'a str,
    pub target_prefix: &'a str,
    pub risk_tier: &'a str,
    pub note: &'a str,
}

pub fn add(conn: &Connection, req: &NewPolicyRule<'_>) -> Result<i64> {
    if !matches!(req.effect, "allow" | "ask" | "deny") {
        bail!("policy effect 必须为 allow、ask 或 deny");
    }
    ensure!(
        !req.tool_pattern.trim().is_empty() || !req.risk_tier.trim().is_empty(),
        "tool_pattern 与 risk_tier 至少需要指定一项"
    );
    conn.execute(
        "INSERT INTO policy_rules(effect, tool_pattern, target_prefix, risk_tier, note, created_at)
         VALUES(?, ?, ?, ?, ?, ?)",
        params![
            req.effect,
            req.tool_pattern.trim(),
            req.target_prefix.trim(),
            req.risk_tier.trim(),
            req.note.trim(),
            now()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_all(conn: &Connection) -> Result<Vec<PolicyRuleRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, effect, tool_pattern, target_prefix, risk_tier, note, created_at
         FROM policy_rules ORDER BY id ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(PolicyRuleRow {
                id: r.get(0)?,
                effect: r.get(1)?,
                tool_pattern: r.get(2)?,
                target_prefix: r.get(3)?,
                risk_tier: r.get(4)?,
                note: r.get(5)?,
                created_at: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn list_recent_json(conn: &Connection) -> Result<Vec<Value>> {
    let mut rows = list_all(conn)?;
    rows.reverse();
    rows.truncate(100);
    Ok(rows.into_iter().map(|r| json!(r)).collect())
}

pub fn delete(conn: &Connection, rule_id: i64) -> Result<bool> {
    let n = conn.execute("DELETE FROM policy_rules WHERE id = ?", params![rule_id])?;
    Ok(n > 0)
}
