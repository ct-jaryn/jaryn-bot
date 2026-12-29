use anyhow::{bail, ensure, Result};
use bot_core::TaskStatus;
use bot_store::{
    repo::{self, approvals::NewApproval},
    Store,
};
use serde_json::{json, Value};

pub struct CreateApprovalInput<'a> {
    pub task_id: &'a str,
    pub tool: &'a str,
    pub risk_tier: &'a str,
    pub target: &'a str,
    pub reason: &'a str,
    pub args_summary: &'a str,
}

pub fn create_approval(store: &Store, req: &CreateApprovalInput<'_>) -> Result<Value> {
    let conn = store.open()?;
    let (id, reused) = repo::approvals::create_or_reuse(
        &conn,
        &NewApproval {
            task_id: req.task_id,
            tool: req.tool,
            risk_tier: req.risk_tier,
            target: req.target,
            reason: req.reason,
            args_summary: req.args_summary,
        },
    )?;
    if reused {
        return Ok(json!({
            "approval_id": id,
            "status": "pending",
            "reused": true,
            "reason": req.reason
        }));
    }
    if !req.task_id.is_empty() {
        let _ = repo::tasks::set_status(
            &conn,
            req.task_id,
            TaskStatus::WaitingApproval,
            &format!("等待审批 {id}：{}", req.tool),
        );
    }
    let _ = repo::events::append(
        &conn,
        req.task_id,
        "policy",
        "approval.requested",
        &json!({"approval_id": id, "tool": req.tool, "target": req.target, "reason": req.reason}),
    );
    Ok(json!({
        "approval_id": id,
        "status": "pending",
        "tool": req.tool,
        "target": req.target,
        "reason": req.reason
    }))
}

pub fn resolve_approval(
    store: &Store,
    approval_id: &str,
    approve: bool,
    scope: &str,
    note: &str,
) -> Result<Value> {
    let scope = match scope {
        "once" | "session" | "always" => scope,
        "" => "once",
        other => bail!("审批 scope 必须为 once、session 或 always，收到：{other}"),
    };
    let conn = store.open()?;
    let (task_id, cur_status) = repo::approvals::get_status(&conn, approval_id)?;
    ensure!(
        cur_status == "pending",
        "审批单 {approval_id} 当前状态为 {cur_status}，无法重复决议"
    );
    let new_status = if approve { "approved" } else { "denied" };
    repo::approvals::mark_resolved(&conn, approval_id, new_status, scope, note)?;
    if !task_id.is_empty() {
        let next = if approve { TaskStatus::Queued } else { TaskStatus::Paused };
        let msg = if approve {
            format!("审批 {approval_id} 已批准({scope})：{note}")
        } else {
            format!("审批 {approval_id} 已拒绝：{note}")
        };
        let _ = repo::tasks::transition_if_matches(
            &conn,
            &task_id,
            TaskStatus::WaitingApproval,
            next,
            &msg,
        );
    }
    let _ = repo::events::append(
        &conn,
        &task_id,
        "human",
        "approval.resolved",
        &json!({"approval_id": approval_id, "status": new_status, "scope": scope, "note": note}),
    );
    Ok(json!({
        "approval_id": approval_id,
        "task_id": task_id,
        "status": new_status,
        "scope": scope
    }))
}

pub fn list_approvals(store: &Store) -> Result<Vec<Value>> {
    let conn = store.open()?;
    repo::approvals::list_recent(&conn)
}
