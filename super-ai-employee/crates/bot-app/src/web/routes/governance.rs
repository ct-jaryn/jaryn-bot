use anyhow::{bail, Context, Result};
use bot_runtime::{
    orchestrator::{approval_svc, hitl_svc},
    Runtime,
};
use bot_store::repo::{self, policy_rules::NewPolicyRule};
use serde_json::{json, Value};

pub fn handle(rt: &Runtime, method: &str, route: &str, body: &Value) -> Result<Value> {
    match (method, route) {
        ("GET", "/api/approvals") => Ok(json!({"items": approval_svc::list_approvals(&rt.store)?})),
        ("POST", "/api/approvals/resolve") => {
            let aid = body["approval_id"].as_str().context("缺少 approval_id")?;
            let approve = body["approve"].as_bool().context("缺少 approve")?;
            let scope = body["scope"].as_str().unwrap_or("once");
            let note = body["note"].as_str().unwrap_or("");
            approval_svc::resolve_approval(&rt.store, aid, approve, scope, note)
        }
        ("GET", "/api/takeovers") => Ok(json!({"items": hitl_svc::list_takeovers(&rt.store)?})),
        ("POST", "/api/takeovers/resolve") => {
            let tid = body["takeover_id"].as_str().context("缺少 takeover_id")?;
            let note = body["human_note"].as_str().unwrap_or("人类已在桌面完成验证");
            let res = hitl_svc::resolve_human_takeover(&rt.store, tid, note)?;
            let still_locked = res["human_lock_active"].as_bool().unwrap_or(false);
            rt.driver.set_human_lock(still_locked);
            Ok(res)
        }
        ("GET", "/api/policies") => {
            let conn = rt.store.open()?;
            Ok(json!({"items": repo::policy_rules::list_recent_json(&conn)?}))
        }
        ("POST", "/api/policies") => {
            let conn = rt.store.open()?;
            let id = repo::policy_rules::add(
                &conn,
                &NewPolicyRule {
                    effect: body["effect"].as_str().unwrap_or("ask"),
                    tool_pattern: body["tool_pattern"].as_str().unwrap_or(""),
                    target_prefix: body["target_prefix"].as_str().unwrap_or(""),
                    risk_tier: body["risk_tier"].as_str().unwrap_or(""),
                    note: body["note"].as_str().unwrap_or(""),
                },
            )?;
            let _ = repo::events::append(&conn, "", "human", "policy.added", &json!({"rule_id": id}));
            Ok(json!({"ok": true, "rule_id": id}))
        }
        ("POST", "/api/policies/delete") => {
            let id = body["rule_id"].as_i64().context("缺少整数 rule_id")?;
            let conn = rt.store.open()?;
            let deleted = repo::policy_rules::delete(&conn, id)?;
            if deleted {
                let _ = repo::events::append(&conn, "", "human", "policy.deleted", &json!({"rule_id": id}));
            }
            Ok(json!({"ok": deleted, "rule_id": id}))
        }
        _ => bail!("未知治理接口：{method} {route}"),
    }
}
