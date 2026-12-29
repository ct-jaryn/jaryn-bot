use crate::{
    context::Runtime,
    pipeline::{ToolHandler, ToolPipeline},
};
use anyhow::{Context, Result};
use bot_browser::{
    close_tab, ensure_browser_session, execute_browser_action, list_tabs, new_tab,
    probe_cdp_version, DEFAULT_CDP_PORT,
};
use bot_core::{RiskTier, ToolSpec};
use serde_json::{json, Value};

pub fn register(pipe: &mut ToolPipeline) {
    pipe.register(BrowserSessionTool);
    pipe.register(BrowserActionTool);
}

struct BrowserSessionTool;
impl ToolHandler for BrowserSessionTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_browser_session",
            description: "启动或探测正式桌面 Chrome/Edge 的 CDP 会话并管理页面标签页。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "action": {"type": "string", "enum": ["ensure", "list_tabs", "probe", "new_tab", "close_tab"], "default": "ensure"},
                    "port": {"type": "integer", "default": 9222},
                    "url": {"type": "string"},
                    "tab_id": {"type": "string"}
                },
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, args: &Value) -> RiskTier {
        if matches!(args["action"].as_str().unwrap_or("ensure"), "probe" | "list_tabs") {
            RiskTier::Tier0Read
        } else {
            RiskTier::Tier1Act
        }
    }
    fn is_mutating_desktop(&self, args: &Value) -> bool {
        !matches!(args["action"].as_str().unwrap_or("ensure"), "probe" | "list_tabs")
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let port = args["port"].as_u64().unwrap_or(DEFAULT_CDP_PORT as u64) as u16;
        match args["action"].as_str().unwrap_or("ensure") {
            "probe" => Ok(json!({"ok": true, "port": port, "version": probe_cdp_version(port)?})),
            "list_tabs" => Ok(json!({"ok": true, "port": port, "tabs": list_tabs(port)?})),
            "new_tab" => Ok(json!({"ok": true, "port": port, "tab": new_tab(port, args["url"].as_str())?})),
            "close_tab" => {
                let tid = args["tab_id"].as_str().context("close_tab 需要 tab_id")?;
                Ok(json!({"ok": true, "result": close_tab(port, tid)?}))
            }
            _ => ensure_browser_session(rt.store.root(), port),
        }
    }
}

struct BrowserActionTool;
impl ToolHandler for BrowserActionTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_browser_action",
            description: "通过真实 Chrome/Edge CDP 执行导航、读 DOM/无障碍树、点击、输入、截图；外部敏感发布操作受 Tier 2 审批约束，严禁绕过人机验证。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "port": {"type": "integer", "default": 9222},
                    "tab_id": {"type": "string"},
                    "action": {"type": "string", "enum": ["navigate", "read_dom", "ax_tree", "click", "type", "scroll", "wait_for", "screenshot", "extract"]},
                    "url": {"type": "string"},
                    "selector": {"type": "string"},
                    "text": {"type": "string"},
                    "delta_y": {"type": "integer"},
                    "timeout_ms": {"type": "integer"},
                    "sensitive_publish": {"type": "boolean"}
                },
                "required": ["action"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, args: &Value) -> RiskTier {
        let act = args["action"].as_str().unwrap_or("");
        if matches!(act, "read_dom" | "ax_tree" | "screenshot" | "extract" | "wait_for") {
            RiskTier::Tier0Read
        } else if args["sensitive_publish"].as_bool() == Some(true)
            || matches!(act, "publish" | "submit_external")
        {
            RiskTier::Tier2Sensitive
        } else {
            RiskTier::Tier1Act
        }
    }
    fn extract_target(&self, args: &Value) -> String {
        args["url"]
            .as_str()
            .or_else(|| args["selector"].as_str())
            .unwrap_or("")
            .to_string()
    }
    fn is_mutating_desktop(&self, args: &Value) -> bool {
        !matches!(
            args["action"].as_str().unwrap_or(""),
            "read_dom" | "ax_tree" | "screenshot" | "extract" | "wait_for"
        )
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let port = args["port"].as_u64().unwrap_or(DEFAULT_CDP_PORT as u64) as u16;
        let act = args["action"].as_str().context("缺少 action")?;
        execute_browser_action(rt.store.root(), port, args["tab_id"].as_str(), act, args)
    }
}
