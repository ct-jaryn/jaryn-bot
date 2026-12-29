use crate::{
    context::Runtime,
    orchestrator::hitl_svc::{request_human_takeover, TakeoverInput},
    pipeline::{ToolHandler, ToolPipeline},
};
use anyhow::{Context, Result};
use bot_core::{RiskTier, ToolSpec};
use serde_json::{json, Value};

pub fn register(pipe: &mut ToolPipeline) {
    pipe.register(RequestHumanTakeoverTool);
}

struct RequestHumanTakeoverTool;
impl ToolHandler for RequestHumanTakeoverTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_request_human_takeover",
            description: "遇到人机验证(CAPTCHA/滑块/Turnstile)、扫码登录、短信2FA或资金支付时必须立即调用此工具：冻结键鼠并提醒真人在桌面完成。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "reason_kind": {
                        "type": "string",
                        "enum": ["captcha_verification", "qr_or_sms_login", "two_factor_auth", "payment_confirmation", "manual_review"]
                    },
                    "summary": {"type": "string"},
                    "window_title": {"type": "string"},
                    "url": {"type": "string"}
                },
                "required": ["reason_kind", "summary"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier0Read
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let reason_kind = args["reason_kind"].as_str().context("缺少 reason_kind")?;
        let summary = args["summary"].as_str().context("缺少 summary")?;
        request_human_takeover(
            rt,
            &TakeoverInput {
                task_id: args["task_id"].as_str().unwrap_or(""),
                reason_kind,
                summary,
                window_title: args["window_title"].as_str().unwrap_or(""),
                url: args["url"].as_str().unwrap_or(""),
            },
        )
    }
}
