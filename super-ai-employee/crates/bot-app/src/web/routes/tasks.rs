use super::extract_query_param;
use anyhow::{bail, Context, Result};
use bot_runtime::{
    orchestrator::{dispatch_svc, goal_svc, task_svc},
    Runtime,
};
use serde_json::{json, Value};

pub fn handle(rt: &Runtime, method: &str, route: &str, body: &Value) -> Result<Value> {
    if method == "GET" && route.starts_with("/api/tasks/detail") {
        let tid = extract_query_param(route, "id").context("缺少任务查询参数 id")?;
        return task_svc::get_task_detail(&rt.store, &tid);
    }
    if method == "GET" && route.starts_with("/api/tasks/goals") {
        let tid = extract_query_param(route, "id").context("缺少任务查询参数 id")?;
        return goal_svc::get_goal_graph(&rt.store, &tid);
    }
    match (method, route) {
        ("POST", "/api/tasks/goals/init") => {
            let tid = body["task_id"].as_str().context("缺少 task_id")?;
            let detail = task_svc::get_task_detail(&rt.store, tid)?;
            goal_svc::init_goal_graph(
                &rt.store,
                tid,
                detail["category"].as_str().unwrap_or("general"),
                detail["goal"].as_str().unwrap_or(""),
            )
        }
        ("POST", "/api/tasks/goals/advance") => {
            let tid = body["task_id"].as_str().context("缺少 task_id")?;
            let obs = body["observed"].as_str().unwrap_or("人工确认本阶段完成");
            let done = body["completed"].as_bool().unwrap_or(true);
            goal_svc::advance_active_node(&rt.store, tid, obs, done)
        }
        ("GET", "/api/tasks") => Ok(json!({"items": task_svc::list_tasks(&rt.store)?})),
        ("POST", "/api/tasks") => task_svc::create_task(&rt.store, body),
        ("POST", "/api/tasks/dispatch") => handle_dispatch(rt, body),
        ("POST", "/api/tasks/pause") => {
            let tid = body["task_id"].as_str().context("缺少 task_id")?;
            task_svc::pause_task(&rt.store, tid)
        }
        ("POST", "/api/tasks/resume") => {
            let tid = body["task_id"].as_str().context("缺少 task_id")?;
            let note = body["note"].as_str().unwrap_or("");
            task_svc::resume_task(&rt.store, tid, note)
        }
        _ => bail!("未知任务接口：{method} {route}"),
    }
}

fn handle_dispatch(rt: &Runtime, body: &Value) -> Result<Value> {
    let tid = body["task_id"].as_str().context("缺少 task_id")?;
    if body["async"].as_bool() == Some(true) {
        let detail = task_svc::get_task_detail(&rt.store, tid)?;
        let st = detail["status"].as_str().unwrap_or("");
        anyhow::ensure!(
            !matches!(st, "waiting_human" | "waiting_approval"),
            "任务 {tid} 当前状态为 {st}，请先处理人工接管或审批单"
        );
        let store = rt.store.clone();
        let task_id = tid.to_string();
        std::thread::spawn(move || {
            if let Err(e) = dispatch_svc::dispatch_task_to_baizhi(&store, &task_id) {
                eprintln!("异步派发任务 {task_id} 异常：{e}");
            }
        });
        Ok(json!({"ok": true, "dispatched_async": true, "task_id": tid}))
    } else {
        dispatch_svc::dispatch_task_to_baizhi(&rt.store, tid)
    }
}
