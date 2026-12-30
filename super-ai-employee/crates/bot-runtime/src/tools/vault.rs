use crate::{
    context::Runtime,
    pipeline::{ToolHandler, ToolPipeline},
    vault_svc,
};
use anyhow::{Context, Result};
use bot_browser::{execute_browser_action, pick_tab, DEFAULT_CDP_PORT};
use bot_core::{KeyboardAction, RiskTier, ToolSpec};
use serde_json::{json, Value};

pub fn register(pipe: &mut ToolPipeline) {
    pipe.register(VaultListTool);
    pipe.register(VaultUseTool);
}

struct VaultListTool;
impl ToolHandler for VaultListTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_vault_list",
            description: "列出本地加密 Vault 可用凭据的别名与域名/应用白名单（绝不返回明文密码）。",
            input_schema: json!({
                "type": "object",
                "properties": {"task_id": {"type": "string"}},
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier0Read
    }
    fn execute(&self, rt: &Runtime, _: &Value) -> Result<Value> {
        Ok(json!({"ok": true, "items": vault_svc::list_meta(&rt.store)?}))
    }
}

struct VaultUseTool;
impl ToolHandler for VaultUseTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_vault_use",
            description: "凭据盲填（Tier 2 需审批）：校验当前域名或应用在白名单内后，由 Rust 引擎直接写入目标输入框，明文绝不进入模型上下文。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "alias": {"type": "string"},
                    "channel": {"type": "string", "enum": ["desktop_keyboard", "browser_cdp"], "default": "desktop_keyboard"},
                    "current_url": {"type": "string"},
                    "current_app": {"type": "string"},
                    "selector": {"type": "string"},
                    "port": {"type": "integer", "default": 9222},
                    "tab_id": {"type": "string"}
                },
                "required": ["alias"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier2Sensitive
    }
    fn extract_target(&self, args: &Value) -> String {
        args["alias"].as_str().unwrap_or("").to_string()
    }
    fn is_mutating_desktop(&self, _: &Value) -> bool {
        true
    }
    fn audit_detail(&self, tool_name: &str, args: &Value) -> Value {
        // 严格脱敏：绝不记录任何明文
        json!({"tool": tool_name, "alias": self.extract_target(args), "blind_filled": true})
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let alias = args["alias"].as_str().context("缺少 alias")?;
        let channel = args["channel"].as_str().unwrap_or("desktop_keyboard");
        match channel {
            "browser_cdp" => {
                let port = args["port"].as_u64().unwrap_or(DEFAULT_CDP_PORT as u64) as u16;
                let selector = args["selector"].as_str().context("browser_cdp 盲填需要 selector")?;
                // 严禁轻信模型自报 URL：强制以 CDP 真实标签页 URL 核验域名白名单
                let tab = pick_tab(port, args["tab_id"].as_str())?;
                let secret = vault_svc::resolve_for_blind_fill(
                    &rt.store,
                    alias,
                    Some(tab.url.as_str()),
                    None,
                )?;
                let _ = execute_browser_action(
                    rt.store.root(),
                    port,
                    Some(tab.id.as_str()),
                    "type",
                    &json!({"selector": selector, "text": secret.as_str()?}),
                )?;
            }
            _ => {
                // 严禁轻信模型自报 current_app：若系统存在活动前台窗口则强制以真实前台进程名核验应用白名单
                let detected_app = rt
                    .driver
                    .list_windows()
                    .ok()
                    .and_then(|wins| wins.into_iter().find(|w| w.active))
                    .map(|w| w.process_name)
                    .filter(|s| !s.trim().is_empty());
                let trusted_app = detected_app.as_deref().or_else(|| args["current_app"].as_str());
                let secret = vault_svc::resolve_for_blind_fill(
                    &rt.store,
                    alias,
                    args["current_url"].as_str(),
                    trusted_app,
                )?;
                let mut ka = KeyboardAction {
                    action: "type_text".to_string(),
                    text: Some(secret.as_str()?.to_string()),
                    keys: vec![],
                    no_clipboard: true,
                };
                let res = rt.driver.keyboard_action(&ka);
                if let Some(ref mut s) = ka.text {
                    zeroize_string(s);
                }
                let _ = res?;
            }
        }
        Ok(json!({"ok": true, "alias": alias, "channel": channel, "blind_filled": true}))
    }
}

fn zeroize_string(s: &mut String) {
    // 安全清零瞬时明文缓冲，避免密码长期残留在堆内存
    unsafe {
        for b in s.as_bytes_mut() {
            std::ptr::write_volatile(b, 0);
        }
    }
    s.clear();
}
