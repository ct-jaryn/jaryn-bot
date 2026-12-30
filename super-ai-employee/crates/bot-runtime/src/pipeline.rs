use crate::{
    context::{Runtime, StorePolicyAdapter},
    orchestrator::{approval_svc, hitl_svc, hitl_svc::TakeoverInput},
};
use anyhow::{bail, Result};
use bot_core::{PolicyDecision, RiskTier, ToolExecutor, ToolSpec};
use bot_policy::{evaluate, EvalInput};
use bot_store::repo;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Bot 2.0 统一工具扩展 Trait：每个桌面/浏览器/系统/治理工具独立实现，彻底消灭巨型 `match`。
pub trait ToolHandler: Send + Sync {
    fn spec(&self) -> ToolSpec;
    fn default_risk(&self, args: &Value) -> RiskTier;
    fn extract_target(&self, _args: &Value) -> String {
        String::new()
    }
    fn is_mutating_desktop(&self, _args: &Value) -> bool {
        false
    }
    fn audit_detail(&self, tool_name: &str, args: &Value) -> Value {
        json!({"tool": tool_name, "target": self.extract_target(args)})
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value>;
}

/// 插件化工具注册表与统一安全执行管线。
#[derive(Default)]
pub struct ToolPipeline {
    handlers: BTreeMap<&'static str, Box<dyn ToolHandler>>,
}

impl ToolPipeline {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, handler: impl ToolHandler + 'static) {
        let name = handler.spec().name;
        assert!(
            self.handlers.insert(name, Box::new(handler)).is_none(),
            "重复注册 MCP 工具：{name}"
        );
    }

    pub fn tool_definitions_json(&self) -> Value {
        Value::Array(
            self.handlers
                .values()
                .map(|h| h.spec().to_mcp_json())
                .collect(),
        )
    }

    pub fn tool_count(&self) -> usize {
        self.handlers.len()
    }

    /// 统一工具执行管线：白名单校验 → 策略引擎与 Human-Lock 评估 → 执行 → 脱敏审计落库。
    pub fn invoke(
        &self,
        rt: &Runtime,
        tool_name: &str,
        args: &Value,
        is_background: bool,
    ) -> Result<Value> {
        let Some(handler) = self.handlers.get(tool_name) else {
            bail!("安全边界：工具 '{tool_name}' 未在 MCP 白名单中，治理类操作仅允许人类通过本地 CLI 或控制台执行");
        };
        let task_id = args["task_id"].as_str().unwrap_or("").trim();
        let target = handler.extract_target(args);
        let policy_adapter = StorePolicyAdapter::new(&rt.store);
        let decision = evaluate(
            &policy_adapter,
            &EvalInput {
                task_id: (!task_id.is_empty()).then_some(task_id),
                tool: tool_name,
                target: &target,
                args,
                default_tier: handler.default_risk(args),
                is_mutating_desktop: handler.is_mutating_desktop(args),
                is_background,
            },
        )?;

        let call_ctx = GateCallCtx { task_id, tool: tool_name, target: &target, args };
        if let Some(early) = handle_gate_decision(rt, &call_ctx, decision)? {
            if early["human_lock_active"].as_bool() == Some(true) {
                rt.driver.set_human_lock(true);
            }
            return Ok(early);
        }
        if handler.is_mutating_desktop(args) {
            rt.driver.set_human_lock(false);
        }

        let result = handler.execute(rt, args)?;
        let conn = rt.store.open()?;
        let _ = repo::events::append(
            &conn,
            task_id,
            "mcp",
            "tool.executed",
            &handler.audit_detail(tool_name, args),
        );
        Ok(result)
    }
}

/// 将 `Runtime + ToolPipeline` 暴露为 `bot_core::ToolExecutor`，供 `bot-brain` 自主循环直调工具。
pub struct RuntimeToolExecutor<'a> {
    pub rt: &'a Runtime,
    pub pipe: &'a ToolPipeline,
}

impl ToolExecutor for RuntimeToolExecutor<'_> {
    fn list_tool_specs(&self) -> Value {
        self.pipe.tool_definitions_json()
    }

    fn invoke_tool(&self, name: &str, args: &Value, is_background: bool) -> Result<Value> {
        self.pipe.invoke(self.rt, name, args, is_background)
    }
}

struct GateCallCtx<'a> {
    task_id: &'a str,
    tool: &'a str,
    target: &'a str,
    args: &'a Value,
}

fn handle_gate_decision(
    rt: &Runtime,
    ctx: &GateCallCtx<'_>,
    decision: PolicyDecision,
) -> Result<Option<Value>> {
    match decision {
        PolicyDecision::Allow { .. } => Ok(None),
        PolicyDecision::RequireApproval { tier, reason } => {
            Ok(Some(suspend_for_approval(rt, ctx, tier.as_str(), &reason)?))
        }
        PolicyDecision::HumanLockBlocked { takeover_id, reason_kind, reason } => Ok(Some(json!({
            "ok": false,
            "human_takeover_required": true,
            "human_lock_active": true,
            "takeover_id": takeover_id,
            "reason_kind": reason_kind,
            "message": reason
        }))),
        PolicyDecision::RequireHumanTakeover { reason_kind, reason } => {
            let hitl = hitl_svc::request_human_takeover(
                rt,
                &TakeoverInput {
                    task_id: ctx.task_id,
                    reason_kind: &reason_kind,
                    summary: &reason,
                    window_title: "",
                    url: ctx.target,
                },
            )?;
            Ok(Some(json!({
                "ok": false,
                "human_takeover_required": true,
                "takeover": hitl,
                "message": reason
            })))
        }
        PolicyDecision::Deny { tier, reason } => {
            let conn = rt.store.open()?;
            let _ = repo::events::append(
                &conn,
                ctx.task_id,
                "policy",
                "tool.denied",
                &json!({"tool": ctx.tool, "tier": tier.as_str(), "target": ctx.target, "reason": reason}),
            );
            bail!("{reason}")
        }
    }
}

fn suspend_for_approval(
    rt: &Runtime,
    ctx: &GateCallCtx<'_>,
    risk_tier: &str,
    reason: &str,
) -> Result<Value> {
    let summary: String = ctx.args.to_string().chars().take(400).collect();
    let appr = approval_svc::create_approval(
        &rt.store,
        &approval_svc::CreateApprovalInput {
            task_id: ctx.task_id,
            tool: ctx.tool,
            risk_tier,
            target: ctx.target,
            reason,
            args_summary: &summary,
        },
    )?;
    Ok(json!({
        "ok": false,
        "approval_required": true,
        "approval": appr,
        "message": "已创建 Tier 2 审批单并暂停执行，请等待人类在本地控制台或 CLI 批准后再继续。"
    }))
}
