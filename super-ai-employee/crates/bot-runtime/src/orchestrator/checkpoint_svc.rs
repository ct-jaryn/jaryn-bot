use anyhow::Result;
use bot_core::TaskStatus;
use bot_store::{
    repo::{self, checkpoints::NewCheckpoint},
    Store,
};
use serde_json::{json, Value};

pub struct CheckpointInput<'a> {
    pub task_id: &'a str,
    pub stage_no: i64,
    pub summary: &'a str,
    pub window_title: &'a str,
    pub url: &'a str,
    pub screenshot_path: &'a str,
    pub payload: &'a Value,
    pub mark_completed: bool,
}

/// 写入长任务阶段检查点、续延租约心跳并强制校验步数预算。
pub fn record_checkpoint(store: &Store, req: &CheckpointInput<'_>) -> Result<Value> {
    let conn = store.open()?;
    let (steps_used, budget) = repo::tasks::get_budget_progress(&conn, req.task_id)?;
    let max_steps = budget["max_steps"].as_i64().unwrap_or(40).max(1);
    let next_steps = steps_used + 1;

    let cp_id = repo::checkpoints::insert(
        &conn,
        &NewCheckpoint {
            task_id: req.task_id,
            stage_no: req.stage_no,
            summary: req.summary,
            window_title: req.window_title,
            url: req.url,
            screenshot_path: req.screenshot_path,
            payload_json: &req.payload.to_string(),
        },
    )?;

    let (new_status, budget_exhausted) = if req.mark_completed {
        (TaskStatus::Completed, false)
    } else if next_steps >= max_steps {
        (TaskStatus::Paused, true)
    } else {
        (TaskStatus::Running, false)
    };
    let note = if budget_exhausted {
        format!("已达步数预算上限 ({next_steps}/{max_steps})，自动暂停保护")
    } else {
        req.summary.chars().take(160).collect()
    };

    repo::checkpoints::advance_task_progress(&conn, req.task_id, next_steps, new_status, &note)?;
    drop(conn);
    record_episode_and_event(store, req, cp_id, next_steps, max_steps, new_status);
    Ok(json!({
        "checkpoint_id": cp_id,
        "task_id": req.task_id,
        "stage_no": req.stage_no,
        "steps_used": next_steps,
        "max_steps": max_steps,
        "status": new_status.as_str(),
        "budget_exhausted": budget_exhausted
    }))
}

fn record_episode_and_event(
    store: &Store,
    req: &CheckpointInput<'_>,
    cp_id: i64,
    next_steps: i64,
    max_steps: i64,
    new_status: TaskStatus,
) {
    let Ok(conn) = store.open() else {
        return;
    };
    let dom = if !req.url.trim().is_empty() { req.url } else { req.window_title };
    let _ = repo::episodes::insert(
        &conn,
        &repo::episodes::NewEpisode {
            task_id: req.task_id,
            app_or_domain: dom,
            what_seen: if req.window_title.is_empty() { "任务阶段推进" } else { req.window_title },
            what_done: req.summary,
            outcome: if req.mark_completed { "ok" } else { "checkpoint" },
            entities: &[],
            screen_dhash: "",
            thumb_path: req.screenshot_path,
        },
    );
    let _ = repo::events::append(
        &conn,
        req.task_id,
        "agent",
        "task.checkpoint",
        &json!({
            "checkpoint_id": cp_id,
            "stage_no": req.stage_no,
            "summary": req.summary,
            "steps_used": next_steps,
            "max_steps": max_steps,
            "status": new_status.as_str()
        }),
    );
}
