use super::{
    native_runner::run_native_cycle, prompt_builder::build_dispatch_prompt,
    scheduler::compute_next_due, task_svc::get_task_detail,
};
use anyhow::{bail, ensure, Result};
use bot_baizhi::{
    default_bin, dispatch_or_continue, status as baizhi_status, wait_desktop_session_idle,
    wait_project_sessions_free, DispatchRequest, TransportMode, WaitIdleOutcome,
};
use bot_brain::{load_brain_config, resolve_effective_brain, EffectiveBrain};
use bot_core::{gen_id, now, TaskStatus};
use bot_store::{repo, Store};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
};

static ACTIVE_TASKS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

struct TaskRunGuard(String);
impl Drop for TaskRunGuard {
    fn drop(&mut self) {
        if let Ok(mut g) = ACTIVE_TASKS.get_or_init(|| Mutex::new(HashSet::new())).lock() {
            g.remove(&self.0);
        }
    }
}

/// 兼容入口：前台手动派发指定任务（按双脑路由自动选择自有 LLM/VLM 或百智办公）。
pub fn dispatch_task_to_baizhi(store: &Store, task_id: &str) -> Result<Value> {
    dispatch_task(store, task_id, false)
}

/// 统一双脑派发入口：支持 `is_background` 透传、自有 LLM/VLM 自主闭环、百智回退与 60s 短心跳租约。
pub fn dispatch_task(store: &Store, task_id: &str, is_background: bool) -> Result<Value> {
    let _guard = acquire_task_guard(task_id)?;
    let detail = get_task_detail(store, task_id)?;
    let st = detail["status"].as_str().unwrap_or("");
    ensure!(
        !matches!(st, "waiting_human" | "waiting_approval"),
        "任务 {task_id} 当前状态为 {st}，请先处理人工接管或审批单"
    );

    let cfg = load_brain_config(store.root());
    let bin = if cfg.brain.baizhi.bin_path.trim().is_empty() {
        default_bin()
    } else {
        cfg.brain.baizhi.bin_path.clone()
    };
    let baizhi_ok = cfg.brain.baizhi.enabled && baizhi_status(&bin, None).is_ok();
    let eff = resolve_effective_brain(&cfg, baizhi_ok);

    if eff.uses_native_primary() {
        claim_task_lease(store, task_id, cfg.brain.heartbeat_lease_secs.clamp(30, 600))?;
        match run_native_cycle(store, &detail, &cfg, is_background) {
            Ok(v) => return Ok(v),
            Err(e) if cfg.brain.fallback_to_baizhi_on_quota && baizhi_ok => {
                let conn = store.open()?;
                let _ = repo::events::append(
                    &conn,
                    task_id,
                    "orchestrator",
                    "brain.fallback_to_baizhi",
                    &json!({"reason": e.to_string()}),
                );
            }
            Err(e) => {
                record_dispatch_error(store, &detail, task_id, &e)?;
                return Err(e);
            }
        }
    } else if eff == EffectiveBrain::Degraded {
        bail!("未配置可用大脑：请设置 BZ_EMP_LLM_API_KEY（或在 brain.toml 配置本地模型），或安装并启动百智办公");
    }

    dispatch_via_baizhi(store, &detail, task_id, &bin, cfg.brain.heartbeat_lease_secs.clamp(30, 600))
}

fn dispatch_via_baizhi(
    store: &Store,
    detail: &Value,
    task_id: &str,
    bin: &str,
    lease_ttl: i64,
) -> Result<Value> {
    let pid = detail["baizhi_project_id"].as_str().filter(|s| !s.is_empty());
    let pname = detail["baizhi_project_name"].as_str().filter(|s| !s.is_empty());
    let sid = detail["baizhi_session_id"].as_str().filter(|s| !s.is_empty());
    let model = detail["model"].as_str().filter(|s| !s.is_empty());
    let transport = if pid.is_some() || pname.is_some() { TransportMode::DesktopNative } else { TransportMode::Cli };
    let work_dir = store.root().join("workspaces").join(task_id);
    std::fs::create_dir_all(&work_dir)?;
    let cwd_str = work_dir.to_string_lossy().to_string();

    if transport == TransportMode::DesktopNative {
        guard_desktop_concurrency(store, task_id, bin, &cwd_str, pid, sid)?;
    }

    claim_task_lease(store, task_id, lease_ttl.max(300))?;
    let prompt = build_dispatch_prompt(store, task_id)?;
    let timeout_secs = detail["budget"]["max_wall_secs"].as_u64().unwrap_or(1800).clamp(60, 7200);

    match dispatch_or_continue(&DispatchRequest {
        bin,
        transport,
        project_id: pid,
        project_name: pname,
        reuse_session_id: sid,
        cwd: Some(&cwd_str),
        model,
        prompt: &prompt,
        context: "由 baizhi-employee Bot 2.1 Rust 引擎调度驱动的正式 Windows 桌面长任务",
        timeout_secs,
    }) {
        Ok(res) => finalize_success(store, detail, bin, &cwd_str, pid.unwrap_or(""), res),
        Err(e) => {
            record_dispatch_error(store, detail, task_id, &e)?;
            Err(e)
        }
    }
}

fn acquire_task_guard(task_id: &str) -> Result<TaskRunGuard> {
    let mut g = ACTIVE_TASKS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map_err(|_| anyhow::anyhow!("任务活跃锁损坏"))?;
    ensure!(g.insert(task_id.to_string()), "任务 {task_id} 正在派发执行中");
    Ok(TaskRunGuard(task_id.to_string()))
}

fn claim_task_lease(store: &Store, task_id: &str, ttl_secs: i64) -> Result<()> {
    let lease_id = gen_id("lease");
    let conn = store.open()?;
    repo::tasks::claim_lease(&conn, task_id, &lease_id, ttl_secs)?;
    let _ = repo::events::append(
        &conn,
        task_id,
        "orchestrator",
        "task.dispatched",
        &json!({"lease_id": lease_id, "ttl_secs": ttl_secs}),
    );
    Ok(())
}

fn guard_desktop_concurrency(
    store: &Store,
    task_id: &str,
    bin: &str,
    cwd: &str,
    pid: Option<&str>,
    sid: Option<&str>,
) -> Result<()> {
    let waited = wait_project_sessions_free(bin, Some(cwd), pid, sid, 45)?;
    if waited > 0 {
        let conn = store.open()?;
        let _ = repo::events::append(
            &conn,
            task_id,
            "orchestrator",
            "baizhi.concurrency_guard_wait",
            &json!({"waited_rounds": waited, "project_id": pid.unwrap_or("")}),
        );
    }
    Ok(())
}

fn record_dispatch_error(store: &Store, detail: &Value, task_id: &str, err: &anyhow::Error) -> Result<()> {
    let _ = super::triage::apply_fault_triage(store, detail, task_id, &err.to_string())?;
    Ok(())
}

fn poll_receipt_if_needed(
    conn: &bot_store::Store,
    task_id: &str,
    bin: &str,
    cwd: &str,
    res: &bot_baizhi::DispatchResult,
) -> Option<String> {
    if !(res.receipt_fallback && !res.session_id.is_empty()) {
        return None;
    }
    if let Ok(c) = conn.open() {
        let _ = repo::events::append(
            &c,
            task_id,
            "orchestrator",
            "baizhi.receipt_fallback_poll",
            &json!({"session_id": res.session_id, "hit_512k": res.hit_512k_limit}),
        );
    }
    match wait_desktop_session_idle(bin, Some(cwd), &res.session_id, 1800, 600) {
        Ok(WaitIdleOutcome::Idle) => None,
        Ok(WaitIdleOutcome::Stalled { elapsed_secs, last_updated_at }) => {
            if let Ok(c) = conn.open() {
                let _ = repo::events::append(
                    &c,
                    task_id,
                    "orchestrator",
                    "baizhi.session_stalled",
                    &json!({"session_id": res.session_id, "elapsed_secs": elapsed_secs}),
                );
            }
            Some(format!("百智桌面会话疑似僵死（{elapsed_secs}s 无更新，最后刷新 {last_updated_at}），已安全暂停待核查"))
        }
        Err(e) => {
            if let Ok(c) = conn.open() {
                let _ = repo::events::append(
                    &c,
                    task_id,
                    "orchestrator",
                    "baizhi.poll_timeout",
                    &json!({"session_id": res.session_id, "error": e.to_string()}),
                );
            }
            Some(format!("回执轮询超时或异常：{e}，已暂停保留断点"))
        }
    }
}

fn finalize_success(
    store: &Store,
    detail: &Value,
    bin: &str,
    cwd: &str,
    project_id: &str,
    res: bot_baizhi::DispatchResult,
) -> Result<Value> {
    let task_id = detail["id"].as_str().unwrap_or("");
    {
        let conn = store.open()?;
        if !res.session_id.is_empty() {
            let _ = repo::tasks::set_session_id(&conn, task_id, &res.session_id);
            let _ = repo::sessions::upsert_active(&conn, &res.session_id, project_id, task_id);
        }
    }
    let stalled_note = poll_receipt_if_needed(store, task_id, bin, cwd, &res);
    let conn = store.open()?;
    let latest = repo::tasks::get_status(&conn, task_id).unwrap_or_else(|_| "running".to_string());
    let next_due = compute_next_due(&detail["schedule"], now());
    if latest == "running" {
        if let Some(ref note) = stalled_note {
            let _ = repo::tasks::finish_round(&conn, task_id, TaskStatus::Paused, next_due, note);
        } else {
            let st = if next_due.is_some() { TaskStatus::Queued } else { TaskStatus::Completed };
            let preview: String = res.text.chars().take(200).collect();
            let _ = repo::tasks::finish_round(&conn, task_id, st, next_due, &preview);
        }
    }
    let _ = repo::events::append(
        &conn,
        task_id,
        "orchestrator",
        "task.round_finished",
        &json!({"session_id": res.session_id, "receipt_fallback": res.receipt_fallback, "stalled": stalled_note.is_some()}),
    );
    drop(conn);
    let preview_obs: String = res.text.chars().take(200).collect();
    let _ = super::goal_svc::advance_active_node(store, task_id, &preview_obs, stalled_note.is_none());
    Ok(json!({
        "ok": stalled_note.is_none(),
        "task_id": task_id,
        "session_id": res.session_id,
        "queue_id": res.queue_id,
        "stalled_note": stalled_note,
        "reply_preview": res.text.chars().take(400).collect::<String>()
    }))
}
