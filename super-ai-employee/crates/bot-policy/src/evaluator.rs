use crate::{
    glob::glob_match,
    tier3_guard::{
        detect_captcha_bypass_attempt, detect_destructive_shell, detect_payment_action,
    },
};
use anyhow::Result;
use bot_core::{PolicyDecision, RiskTier};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct OpenTakeoverSummary {
    pub id: String,
    pub reason_kind: String,
    pub summary: String,
}

#[derive(Clone, Debug)]
pub struct PolicyRule {
    pub id: i64,
    pub effect: String,
    pub tool_pattern: String,
    pub target_prefix: String,
    pub risk_tier: String,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct GrantedApproval {
    pub id: String,
    pub scope: String,
}

/// 策略求值所需的只读/授权消费端口，使 `bot-policy` 与 SQLite 彻底解耦。
pub trait PolicyStore {
    fn open_takeover(&self) -> Result<Option<OpenTakeoverSummary>>;
    fn list_rules(&self) -> Result<Vec<PolicyRule>>;
    fn consume_matching_approval(
        &self,
        task_id: Option<&str>,
        tool: &str,
        target: &str,
    ) -> Result<Option<GrantedApproval>>;
}

pub struct EvalInput<'a> {
    pub task_id: Option<&'a str>,
    pub tool: &'a str,
    pub target: &'a str,
    pub args: &'a Value,
    pub default_tier: RiskTier,
    pub is_mutating_desktop: bool,
    pub is_background: bool,
}

/// 执行 4 关确定性策略评估（Human-Lock → Tier 3 红线 → 自定义规则 deny>ask>allow → 授权与默认分级）。
pub fn evaluate(store: &dyn PolicyStore, input: &EvalInput<'_>) -> Result<PolicyDecision> {
    if let Some(d) = check_hard_guards(store, input)? {
        return Ok(d);
    }
    if let Some(d) = check_custom_rules(store, input)? {
        return Ok(d);
    }
    if input.default_tier == RiskTier::Tier2Sensitive {
        if let Some(g) = store.consume_matching_approval(input.task_id, input.tool, input.target)? {
            return Ok(PolicyDecision::Allow {
                tier: input.default_tier,
                matched_rule: Some(format!("approval:{}({})", g.id, g.scope)),
            });
        }
    }
    Ok(apply_default_tier(input))
}

fn check_hard_guards(store: &dyn PolicyStore, input: &EvalInput<'_>) -> Result<Option<PolicyDecision>> {
    if input.is_mutating_desktop {
        if let Some(open) = store.open_takeover()? {
            return Ok(Some(PolicyDecision::HumanLockBlocked {
                takeover_id: open.id.clone(),
                reason_kind: open.reason_kind,
                reason: format!(
                    "桌面处于人工接管锁定态（工单 {}：{}），已暂停自动化输入直至人类确认恢复",
                    open.id, open.summary
                ),
            }));
        }
    }
    if input.tool == "bzemp_shell_exec" {
        let cmd = input.args["command"].as_str().unwrap_or("");
        if let Some(reason) = detect_destructive_shell(cmd) {
            return Ok(Some(PolicyDecision::Deny {
                tier: RiskTier::Tier3Forbidden,
                reason: format!("宪法 Tier 3 系统破坏红线拦截：{reason}"),
            }));
        }
    }
    if let Some(reason) = detect_captcha_bypass_attempt(input.tool, input.target, input.args) {
        return Ok(Some(PolicyDecision::RequireHumanTakeover {
            reason_kind: "captcha_verification".to_string(),
            reason: reason.to_string(),
        }));
    }
    if let Some(reason) = detect_payment_action(input.tool, input.target, input.args) {
        return Ok(Some(PolicyDecision::RequireHumanTakeover {
            reason_kind: "payment_confirmation".to_string(),
            reason: reason.to_string(),
        }));
    }
    Ok(None)
}

fn check_custom_rules(store: &dyn PolicyStore, input: &EvalInput<'_>) -> Result<Option<PolicyDecision>> {
    let mut matched_ask: Option<String> = None;
    let mut matched_allow: Option<String> = None;
    for r in store.list_rules()? {
        let tool_ok = r.tool_pattern.is_empty() || glob_match(&r.tool_pattern, input.tool);
        let target_ok = r.target_prefix.is_empty() || input.target.starts_with(&r.target_prefix);
        let tier_ok = r.risk_tier.is_empty() || r.risk_tier == input.default_tier.as_str();
        if !(tool_ok && target_ok && tier_ok) {
            continue;
        }
        let desc = format!("rule#{}({})", r.id, r.note);
        match r.effect.as_str() {
            "deny" => {
                return Ok(Some(PolicyDecision::Deny {
                    tier: input.default_tier,
                    reason: format!("命中策略拒绝规则 {desc}"),
                }));
            }
            "ask" if matched_ask.is_none() => matched_ask = Some(desc),
            "allow" if matched_allow.is_none() => matched_allow = Some(desc),
            _ => {}
        }
    }
    if let Some(ask_rule) = matched_ask {
        if input.is_background {
            return Ok(Some(PolicyDecision::Deny {
                tier: input.default_tier,
                reason: format!("后台任务 fail-closed 拒绝：命中审批规则 {ask_rule}"),
            }));
        }
        if let Some(g) = store.consume_matching_approval(input.task_id, input.tool, input.target)? {
            return Ok(Some(PolicyDecision::Allow {
                tier: input.default_tier,
                matched_rule: Some(format!("approval:{}({})", g.id, g.scope)),
            }));
        }
        return Ok(Some(PolicyDecision::RequireApproval {
            tier: input.default_tier,
            reason: format!("命中人工审批规则 {ask_rule}"),
        }));
    }
    Ok(matched_allow.map(|rule| PolicyDecision::Allow {
        tier: input.default_tier,
        matched_rule: Some(rule),
    }))
}

fn apply_default_tier(input: &EvalInput<'_>) -> PolicyDecision {
    match input.default_tier {
        RiskTier::Tier0Read | RiskTier::Tier1Act => PolicyDecision::Allow {
            tier: input.default_tier,
            matched_rule: None,
        },
        RiskTier::Tier2Sensitive if input.is_background => PolicyDecision::Deny {
            tier: RiskTier::Tier2Sensitive,
            reason: format!(
                "后台无人值守模式 fail-closed 拒绝敏感工具 {}（可预先在控制台配置 allow 规则）",
                input.tool
            ),
        },
        RiskTier::Tier2Sensitive => PolicyDecision::RequireApproval {
            tier: RiskTier::Tier2Sensitive,
            reason: format!("工具 {} 属于 Tier 2 高影响敏感操作，需人类审批放行", input.tool),
        },
        RiskTier::Tier3Forbidden => PolicyDecision::Deny {
            tier: RiskTier::Tier3Forbidden,
            reason: "命中 Tier 3 禁止级策略".to_string(),
        },
    }
}
