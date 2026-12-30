use crate::{
    context::Runtime,
    pipeline::{ToolHandler, ToolPipeline},
};
use anyhow::{ensure, Context, Result};
use bot_baizhi::{default_bin, dispatch_or_continue, DispatchRequest, TransportMode};
use bot_brain::load_brain_config;
use bot_core::{RiskTier, ToolSpec};
use serde_json::{json, Value};

pub fn register(pipe: &mut ToolPipeline) {
    pipe.register(BaizhiDelegateTool);
}

struct BaizhiDelegateTool;
impl ToolHandler for BaizhiDelegateTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_baizhi_delegate",
            description: "（Hybrid 双脑可选插件）将指定子任务委派给本机百智办公（MonkeyAI）执行并取回结果；未安装或禁用百智时自动提示不可用。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "prompt": {"type": "string"},
                    "project_id": {"type": "string"},
                    "model": {"type": "string"},
                    "timeout_secs": {"type": "integer", "default": 600}
                },
                "required": ["prompt"],
                "additionalProperties": false
            }),
        }
    }

    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier1Act
    }

    fn extract_target(&self, args: &Value) -> String {
        args["project_id"].as_str().unwrap_or("baizhi").to_string()
    }

    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let cfg = load_brain_config(rt.store.root());
        ensure!(
            cfg.brain.baizhi.enabled && cfg.brain.enable_baizhi_capability_tool,
            "百智办公可选能力插件已在 brain.toml 中禁用"
        );
        let prompt = args["prompt"].as_str().context("缺少 prompt")?;
        let bin = if cfg.brain.baizhi.bin_path.trim().is_empty() {
            default_bin()
        } else {
            cfg.brain.baizhi.bin_path.clone()
        };
        let pid = args["project_id"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                let d = cfg.brain.baizhi.default_project_id.trim();
                (!d.is_empty()).then_some(d)
            });
        let model = args["model"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                let d = cfg.brain.baizhi.default_model.trim();
                (!d.is_empty()).then_some(d)
            });
        let transport = if pid.is_some() {
            TransportMode::DesktopNative
        } else {
            TransportMode::Cli
        };
        let res = dispatch_or_continue(&DispatchRequest {
            bin: &bin,
            transport,
            project_id: pid,
            project_name: None,
            reuse_session_id: None,
            cwd: None,
            model,
            prompt,
            context: "由自有 LLM 大脑通过 bzemp_baizhi_delegate 委派的子任务",
            timeout_secs: args["timeout_secs"].as_u64().unwrap_or(600).clamp(30, 3600),
        })?;
        Ok(json!({
            "ok": true,
            "session_id": res.session_id,
            "queue_id": res.queue_id,
            "receipt_fallback": res.receipt_fallback,
            "reply": res.text
        }))
    }
}
