use super::{prompt_builder::build_dispatch_prompt, scheduler::compute_next_due};
use crate::{
    context::Runtime,
    pipeline::RuntimeToolExecutor,
    tools::build_default_pipeline,
};
use anyhow::Result;
use bot_brain::{BrainFileConfig, NativeLlmBrain};
use bot_core::{now, BrainCycleRequest, BrainProvider, CycleEventSink, CycleStepEvent, TaskStatus};
use bot_store::{repo, Store};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

struct DbCycleSink {
    store: Store,
    task_id: String,
    stop_flag: Arc<AtomicBool>,
}

impl CycleEventSink for DbCycleSink {
    fn on_step(&self, ev: &CycleStepEvent) {
        if let Ok(conn) = self.store.open() {
            let _ = repo::events::append(
                &conn,
                &self.task_id,
                "native-llm",
                "brain.step",
                &json!({
                    "step": ev.step_no,
                    "kind": ev.kind,
                    "tool": ev.tool_name,
                    "summary": ev.summary
                }),
            );
        }
    }

    fn should_stop(&self) -> bool {
        if self.stop_flag.load(Ordering::Acquire) {
            return true;
        }
        self.store
            .open()
            .ok()
            .and_then(|c| repo::takeovers::find_any_open(&c).ok().flatten())
            .is_some()
    }
}

struct HeartbeatGuard {
    done: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for HeartbeatGuard {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn spawn_lease_heartbeat(store: Store, task_id: String, ttl_secs: i64) -> HeartbeatGuard {
    let done = Arc::new(AtomicBool::new(false));
    let flag = done.clone();
    let beat_secs = (ttl_secs / 3).clamp(5, 25) as u64;
    let handle = thread::spawn(move || {
        let mut slept = 0u64;
        while !flag.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(250));
            slept += 250;
            if slept >= beat_secs * 1000 {
                slept = 0;
                if let Ok(c) = store.open() {
                    let _ = repo::tasks::renew_lease(&c, &task_id, ttl_secs);
                }
            }
        }
    });
    HeartbeatGuard { done, handle: Some(handle) }
}

/// 通过自有 LLM/VLM 多模态大脑执行一轮自主 OODA 推进（带 60s 短心跳续租与墙钟/预算守卫）。
pub fn run_native_cycle(
    store: &Store,
    detail: &Value,
    cfg: &BrainFileConfig,
    is_background: bool,
) -> Result<Value> {
    let task_id = detail["id"].as_str().unwrap_or("");
    let ttl = cfg.brain.heartbeat_lease_secs.clamp(30, 600);
    let _hb = spawn_lease_heartbeat(store.clone(), task_id.to_string(), ttl);

    let rt = Runtime::open(store.root())?;
    let pipe = build_default_pipeline();
    let executor = RuntimeToolExecutor { rt: &rt, pipe: &pipe };
    let prompt = build_dispatch_prompt(store, task_id)?;
    let max_steps = detail["budget"]["max_steps"].as_u64().unwrap_or(24) as usize;
    let max_wall = detail["budget"]["max_wall_secs"].as_u64().unwrap_or(1800);

    let req = BrainCycleRequest {
        task_id: task_id.to_string(),
        system_prompt: "你是运行在正式 Windows 桌面上的百智超级 AI 员工。严格遵守结构化优先（winget/CDP/UIA+SoM）与宪法 Tier 3 合规红线：遇人机验证/扫码登录/2FA/支付严禁绕过，必须立即调用 bzemp_request_human_takeover。".into(),
        user_prompt: prompt,
        max_steps: max_steps.min(cfg.brain.max_cycle_steps.max(1)),
        max_wall_secs: max_wall,
        is_background,
    };
    let sink = DbCycleSink {
        store: store.clone(),
        task_id: task_id.to_string(),
        stop_flag: Arc::new(AtomicBool::new(false)),
    };
    let brain = NativeLlmBrain::new(cfg.clone());
    let outcome = brain.run_cycle(&req, &executor, &sink)?;
    finalize_native_outcome(store, detail, task_id, &outcome)
}

fn finalize_native_outcome(
    store: &Store,
    detail: &Value,
    task_id: &str,
    outcome: &bot_core::BrainCycleOutcome,
) -> Result<Value> {
    let conn = store.open()?;
    let latest = repo::tasks::get_status(&conn, task_id).unwrap_or_else(|_| "running".into());
    let next_due = compute_next_due(&detail["schedule"], now());
    if latest == "running" {
        let (st, note) = if outcome.completed {
            let s = if next_due.is_some() { TaskStatus::Queued } else { TaskStatus::Completed };
            let preview: String = outcome.final_reply.chars().take(200).collect();
            (s, preview)
        } else {
            (
                TaskStatus::Paused,
                outcome.suspended_reason.clone().unwrap_or_else(|| "自主循环挂起保留断点".into()),
            )
        };
        let _ = repo::tasks::finish_round(&conn, task_id, st, next_due, &note);
    }
    let _ = repo::events::append(
        &conn,
        task_id,
        "native-llm",
        "task.round_finished",
        &json!({
            "brain": "native_llm",
            "completed": outcome.completed,
            "steps": outcome.steps_executed,
            "usage": outcome.usage
        }),
    );
    Ok(json!({
        "ok": outcome.completed,
        "brain": "native_llm",
        "task_id": task_id,
        "steps_executed": outcome.steps_executed,
        "suspended_reason": outcome.suspended_reason,
        "usage": outcome.usage,
        "reply_preview": outcome.final_reply.chars().take(400).collect::<String>()
    }))
}
