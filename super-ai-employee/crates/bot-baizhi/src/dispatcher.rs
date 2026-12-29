use crate::{
    codec::{extract_dispatch_result, DispatchResult},
    transport::{call_tool, call_tools_batch},
};
use anyhow::{bail, ensure, Result};
use bot_core::gen_uuid_v4;
use serde_json::{json, Value as V};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportMode {
    DesktopNative,
    Cli,
}

impl TransportMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DesktopNative => "desktop-native",
            Self::Cli => "cli",
        }
    }
}

/// 具名派单请求体（彻底消除 10 参数长函数签名）。
pub struct DispatchRequest<'a> {
    pub bin: &'a str,
    pub transport: TransportMode,
    pub project_id: Option<&'a str>,
    pub project_name: Option<&'a str>,
    pub reuse_session_id: Option<&'a str>,
    pub cwd: Option<&'a str>,
    pub model: Option<&'a str>,
    pub prompt: &'a str,
    pub context: &'a str,
    pub timeout_secs: u64,
}

pub fn list_projects_and_models(bin: &str) -> Result<(V, V)> {
    let mut res = call_tools_batch(
        bin,
        &[
            ("monkeyai_list_projects", json!({})),
            ("monkeyai_list_models", json!({})),
        ],
        25,
    )?;
    ensure!(res.len() == 2, "批量读取百智办公项目与模型失败");
    let models = res.pop().unwrap();
    let projects = res.pop().unwrap();
    Ok((projects, models))
}

pub fn status(bin: &str, cwd: Option<&str>) -> Result<V> {
    let mut arg = json!({});
    if let Some(c) = cwd.filter(|s| !s.trim().is_empty()) {
        arg["cwd"] = json!(c);
    }
    call_tool(bin, "monkeyai_status", arg, 25)
}

/// 派发或原生续接百智办公任务：传入 `reuse_session_id` 时走 `monkeyai_continue_task` 复用原桌面窗口。
pub fn dispatch_or_continue(req: &DispatchRequest<'_>) -> Result<DispatchResult> {
    let qid = gen_uuid_v4();
    let is_continue = req.reuse_session_id.is_some_and(|s| !s.trim().is_empty());
    let tool = if is_continue { "monkeyai_continue_task" } else { "monkeyai_run_task" };
    let arg = build_args(req, &qid, is_continue);

    let raw = call_tool(req.bin, tool, arg, req.timeout_secs + 120)?;
    let parsed = extract_dispatch_result(&raw, &qid);
    if !parsed.receipt_fallback {
        ensure!(raw["error"].is_null(), "百智办公任务错误：{}", raw["error"]);
        if raw["ok"].as_bool() == Some(false) {
            bail!(
                "百智办公执行未成功（session={}）：{}",
                parsed.session_id,
                parsed.text.chars().take(400).collect::<String>()
            );
        }
    }
    Ok(parsed)
}

fn build_args(req: &DispatchRequest<'_>, qid: &str, is_continue: bool) -> V {
    let mut arg = json!({
        "prompt": req.prompt,
        "context": req.context,
        "transport": req.transport.as_str(),
        "permission_mode": "auto",
        "timeout_seconds": req.timeout_secs.clamp(30, 7200),
        "write_handoff": false
    });
    if is_continue {
        arg["session_id"] = json!(req.reuse_session_id.unwrap().trim());
        arg["wait_for_result"] = json!(true);
    }
    if req.transport == TransportMode::DesktopNative {
        arg["queue_id"] = json!(qid);
        if let Some(pid) = req.project_id.filter(|s| !s.trim().is_empty()) {
            arg["project_id"] = json!(pid);
        } else if let Some(pn) = req.project_name.filter(|s| !s.trim().is_empty()) {
            arg["project_name"] = json!(pn);
        } else if let Some(c) = req.cwd.filter(|s| !s.trim().is_empty()) {
            arg["cwd"] = json!(c);
        }
    } else if let Some(c) = req.cwd.filter(|s| !s.trim().is_empty()) {
        arg["cwd"] = json!(c);
    }
    if let Some(m) = req.model.filter(|s| !s.trim().is_empty()) {
        arg["model"] = json!(m);
    }
    arg
}
