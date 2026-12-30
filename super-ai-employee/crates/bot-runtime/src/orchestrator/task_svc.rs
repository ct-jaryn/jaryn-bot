use super::scheduler::compute_next_due;
use anyhow::{Context, Result};
use bot_core::{gen_id, now, TaskStatus};
use bot_store::{
    repo::{self, tasks::NewTaskRow},
    Store,
};
use serde_json::{json, Value};

pub fn create_task(store: &Store, arg: &Value) -> Result<Value> {
    let name = arg["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("必须提供任务名称 name")?;
    let goal = arg["goal"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("必须提供任务目标 goal")?;
    let category = arg["category"].as_str().unwrap_or("general").trim();
    let schedule = arg
        .get("schedule")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| json!({"mode": "manual", "enabled": false}));
    let budget = arg
        .get("budget")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| json!({"max_steps": 40, "max_wall_secs": 3600, "max_failures": 3}));
    let id = arg["id"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| gen_id("task"));
    let project_id = arg["baizhi_project_id"].as_str().unwrap_or("").trim();
    let project_name = arg["baizhi_project_name"].as_str().unwrap_or("").trim();
    let model = arg["model"].as_str().unwrap_or("").trim();
    let next_due = compute_next_due(&schedule, now());

    let conn = store.open()?;
    repo::tasks::insert(
        &conn,
        &NewTaskRow {
            id: &id,
            name,
            category,
            goal,
            schedule_json: &schedule.to_string(),
            budget_json: &budget.to_string(),
            baizhi_project_id: project_id,
            baizhi_project_name: project_name,
            model,
            next_due,
        },
    )?;
    let _ = repo::events::append(
        &conn,
        &id,
        "human",
        "task.created",
        &json!({"name": name, "category": category, "project_id": project_id}),
    );
    drop(conn);
    let _ = super::goal_svc::init_goal_graph(store, &id, category, goal);
    get_task_detail(store, &id)
}

pub fn list_tasks(store: &Store) -> Result<Vec<Value>> {
    let conn = store.open()?;
    repo::tasks::list(&conn)
}

pub fn get_task_detail(store: &Store, task_id: &str) -> Result<Value> {
    let conn = store.open()?;
    let mut task = repo::tasks::get(&conn, task_id)?;
    task["checkpoints"] = json!(repo::checkpoints::list_recent(&conn, task_id, 5)?);
    task["pending_approvals"] = json!(repo::approvals::list_pending_for_task(&conn, task_id)?);
    task["open_takeovers"] = json!(repo::takeovers::list_open_for_task(&conn, task_id)?);
    Ok(task)
}

pub fn pause_task(store: &Store, task_id: &str) -> Result<Value> {
    let conn = store.open()?;
    repo::tasks::set_status(&conn, task_id, TaskStatus::Paused, "人类手动暂停")?;
    let _ = repo::events::append(&conn, task_id, "human", "task.paused", &json!({}));
    Ok(json!({"ok": true, "task_id": task_id, "status": "paused"}))
}

/// 将处于 `paused` 或 `failed` 状态的长任务恢复为 `queued`，以便继续从检查点续跑。
pub fn resume_task(store: &Store, task_id: &str, note: &str) -> Result<Value> {
    let conn = store.open()?;
    let cur = repo::tasks::get_status(&conn, task_id)?;
    anyhow::ensure!(
        matches!(cur.as_str(), "paused" | "failed" | "queued"),
        "任务 {task_id} 当前状态为 {cur}，请先完成审批或解除接管锁后再恢复"
    );
    let reason = if note.trim().is_empty() { "人类手动恢复续跑" } else { note.trim() };
    repo::tasks::set_status(&conn, task_id, TaskStatus::Queued, reason)?;
    let _ = repo::events::append(&conn, task_id, "human", "task.resumed", &json!({"note": reason}));
    get_task_detail(store, task_id)
}

/// 从标准 JSON 预设文件（如 `presets/*.json`）一键创建长任务并同步沉淀 SOP 技能。
pub fn create_task_from_preset(
    store: &Store,
    preset_path: &std::path::Path,
    project_id: &str,
) -> Result<Value> {
    let text = std::fs::read_to_string(preset_path)
        .with_context(|| format!("读取预设文件失败：{}", preset_path.display()))?;
    let mut preset: Value = serde_json::from_str(&text).context("解析预设 JSON 失败")?;
    if !project_id.trim().is_empty() {
        preset["baizhi_project_id"] = json!(project_id.trim());
    }
    // 若预设包含 sop_steps，自动写入 skills 表供 prompt_builder 复用
    if let Some(steps_arr) = preset["sop_steps"].as_array() {
        let steps: Vec<String> = steps_arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
            .collect();
        if !steps.is_empty() {
            let slug = preset["id"].as_str().unwrap_or("custom-preset");
            let name = preset["name"].as_str().unwrap_or(slug);
            let cat = preset["category"].as_str().unwrap_or("general");
            let _ = super::skill_svc::save_skill(store, slug, name, cat, &steps);
        }
    }
    // 清空预设模板中的固定 id，避免重复导入同一模板时主键冲突
    if let Some(obj) = preset.as_object_mut() {
        obj.remove("id");
    }
    create_task(store, &preset)
}
