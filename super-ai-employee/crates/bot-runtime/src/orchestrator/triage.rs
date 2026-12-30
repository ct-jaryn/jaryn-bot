use anyhow::Result;
use bot_core::{now, TaskStatus};
use bot_store::{
    repo::{self, goals::NewReflection},
    Store,
};
use serde_json::{json, Value};

/// Bot 2.1 四类故障自动分级处置矩阵：
/// 1) `TransientNetwork`: HTTP 429/5xx/网络超时 -> 指数退避 10s / 30s / 120s 自动重试；
/// 2) `UiDrift`: 控件缺失/页面漂移 -> 记录反思提示“先重新抓屏看 UIA+SoM”，重试 <= 3 次；
/// 3) `AuthOrCaptcha`: 人机验证/登录失效/2FA -> 立刻转 `waiting_human`，严禁自动绕过；
/// 4) `BudgetOrSafety`: 预算耗尽/Tier 3 安全拦截/额度不足 -> 安全暂停或休眠至次日。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultClass {
    TransientNetwork,
    UiDrift,
    AuthOrCaptcha,
    BudgetOrSafety,
}

impl FaultClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TransientNetwork => "transient_network",
            Self::UiDrift => "ui_drift",
            Self::AuthOrCaptcha => "auth_or_captcha",
            Self::BudgetOrSafety => "budget_or_safety",
        }
    }
}

pub fn classify_error(err_msg: &str) -> FaultClass {
    let lower = err_msg.to_ascii_lowercase();
    if lower.contains("captcha")
        || lower.contains("turnstile")
        || lower.contains("滑块")
        || lower.contains("人机验证")
        || lower.contains("扫码")
        || lower.contains("登录失效")
        || lower.contains("401")
        || lower.contains("unauthorized")
    {
        return FaultClass::AuthOrCaptcha;
    }
    if lower.contains("预算")
        || lower.contains("费用软上限")
        || lower.contains("tier 3")
        || lower.contains("安全红线")
        || lower.contains("quota")
        || lower.contains("insufficient")
    {
        return FaultClass::BudgetOrSafety;
    }
    if lower.contains("uia")
        || lower.contains("som")
        || lower.contains("selector")
        || lower.contains("未找到匹配窗口")
        || lower.contains("未在当前窗口")
        || lower.contains("element")
    {
        return FaultClass::UiDrift;
    }
    FaultClass::TransientNetwork
}

/// 针对一次派单/循环失败执行四类自动分级处置、退避唤醒调度并写入目标树反思。
pub fn apply_fault_triage(
    store: &Store,
    detail: &Value,
    task_id: &str,
    err_msg: &str,
) -> Result<Value> {
    let class = classify_error(err_msg);
    let conn = store.open()?;
    let max_fail = detail["budget"]["max_failures"].as_i64().unwrap_or(3).max(1);
    let failures = repo::tasks::record_failure(&conn, task_id, max_fail, &format!("[{}] {}", class.as_str(), err_msg))?;
    let (next_status, backoff_secs, adjustment) = decide_recovery(class, failures, max_fail);
    let next_due = backoff_secs.map(|s| now() + s);
    let _ = repo::tasks::finish_round(&conn, task_id, next_status, next_due, &adjustment);
    drop(conn);
    if let Some(nid) = record_fault_on_goal(store, task_id, class, failures, next_due, next_status) {
        append_fault_reflection(store, task_id, &nid, class, &adjustment, err_msg);
    }
    let payload = json!({
        "fault_class": class.as_str(), "failures": failures,
        "next_status": next_status.as_str(), "backoff_secs": backoff_secs,
        "adjustment": adjustment, "error": err_msg
    });
    if let Ok(c) = store.open() {
        let _ = repo::events::append(&c, task_id, "orchestrator", "task.fault_triaged", &payload);
    }
    Ok(payload)
}

fn decide_recovery(class: FaultClass, failures: i64, max_fail: i64) -> (TaskStatus, Option<i64>, String) {
    match class {
        FaultClass::TransientNetwork if failures < max_fail => {
            let secs = match failures { 1 => 10, 2 => 30, _ => 120 };
            (TaskStatus::Queued, Some(secs), format!("瞬时网络/限流故障，将在 {secs}s 后指数退避重试"))
        }
        FaultClass::UiDrift if failures < max_fail => {
            (TaskStatus::Queued, Some(15), "界面元素漂移：下一轮强制先调用 bzemp_screen_capture + UIA 重建定位".into())
        }
        FaultClass::AuthOrCaptcha => {
            (TaskStatus::WaitingHuman, None, "检测到登录失效/人机验证，已挂起等待真人在桌面处理（严禁自动绕过）".into())
        }
        FaultClass::BudgetOrSafety => {
            (TaskStatus::Paused, None, "触达费用/步数预算或安全拦截红线，已安全暂停待人工确认".into())
        }
        _ => (TaskStatus::Failed, None, "连续失败达到上限，停止重试等待人类诊断".into()),
    }
}

fn append_fault_reflection(
    store: &Store,
    task_id: &str,
    node_id: &str,
    class: FaultClass,
    adjustment: &str,
    err_msg: &str,
) {
    if let Ok(c) = store.open() {
        let _ = repo::goals::insert_reflection(
            &c,
            &NewReflection {
                task_id,
                node_id,
                observed_outcome: &err_msg.chars().take(200).collect::<String>(),
                gap_analysis: &format!("故障分类：{}", class.as_str()),
                next_adjustment: adjustment,
                metrics_json: "{}",
            },
        );
    }
}

fn record_fault_on_goal(
    store: &Store,
    task_id: &str,
    class: FaultClass,
    failures: i64,
    next_due: Option<i64>,
    next_status: TaskStatus,
) -> Option<String> {
    let conn = store.open().ok()?;
    let nodes = repo::goals::list_nodes_by_task(&conn, task_id).ok()?;
    let active = nodes.iter().find(|n| n["status"] == "active")?;
    let nid = active["id"].as_str()?.to_string();
    let node_st = if next_status == TaskStatus::WaitingHuman { "waiting_human" } else { "active" };
    let _ = repo::goals::update_node_state(
        &conn,
        &nid,
        node_st,
        failures,
        next_due.unwrap_or(0),
        &json!({"last_fault": class.as_str()}).to_string(),
    );
    Some(nid)
}
