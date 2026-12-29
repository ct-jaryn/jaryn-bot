pub mod evaluator;
pub mod glob;
pub mod shell_classify;
pub mod tier3_guard;

pub use evaluator::{
    evaluate, EvalInput, GrantedApproval, OpenTakeoverSummary, PolicyRule, PolicyStore,
};
pub use glob::glob_match;
pub use shell_classify::{is_readonly_shell_command, validate_winget_package_id};

#[cfg(test)]
mod tests {
    use super::*;
    use bot_core::{PolicyDecision, RiskTier};
    use serde_json::json;

    #[derive(Default)]
    struct FakeStore {
        open: Option<OpenTakeoverSummary>,
        rules: Vec<PolicyRule>,
        grant: Option<GrantedApproval>,
    }

    impl PolicyStore for FakeStore {
        fn open_takeover(&self) -> anyhow::Result<Option<OpenTakeoverSummary>> {
            Ok(self.open.clone())
        }
        fn list_rules(&self) -> anyhow::Result<Vec<PolicyRule>> {
            Ok(self.rules.clone())
        }
        fn consume_matching_approval(
            &self,
            _task_id: Option<&str>,
            _tool: &str,
            _target: &str,
        ) -> anyhow::Result<Option<GrantedApproval>> {
            Ok(self.grant.clone())
        }
    }

    #[test]
    fn tier3_blocks_destructive_shell_captcha_bypass_and_payment() {
        let store = FakeStore::default();
        let d1 = evaluate(
            &store,
            &EvalInput {
                task_id: None,
                tool: "bzemp_shell_exec",
                target: "format c:",
                args: &json!({"command": "format c: /q"}),
                default_tier: RiskTier::Tier2Sensitive,
                is_mutating_desktop: false,
                is_background: false,
            },
        )
        .unwrap();
        assert!(matches!(d1, PolicyDecision::Deny { tier: RiskTier::Tier3Forbidden, .. }));

        let d2 = evaluate(
            &store,
            &EvalInput {
                task_id: Some("t1"),
                tool: "bzemp_shell_exec",
                target: "solve_captcha.py",
                args: &json!({"command": "python solve_captcha.py --2captcha"}),
                default_tier: RiskTier::Tier2Sensitive,
                is_mutating_desktop: false,
                is_background: false,
            },
        )
        .unwrap();
        assert!(matches!(
            d2,
            PolicyDecision::RequireHumanTakeover { ref reason_kind, .. } if reason_kind == "captcha_verification"
        ));

        let d3 = evaluate(
            &store,
            &EvalInput {
                task_id: Some("t1"),
                tool: "bzemp_browser_action",
                target: "https://checkout.stripe.com/pay",
                args: &json!({"action": "click", "selector": "#pay-now"}),
                default_tier: RiskTier::Tier1Act,
                is_mutating_desktop: true,
                is_background: false,
            },
        )
        .unwrap();
        assert!(matches!(
            d3,
            PolicyDecision::RequireHumanTakeover { ref reason_kind, .. } if reason_kind == "payment_confirmation"
        ));
    }

    #[test]
    fn human_lock_and_rule_precedence_deny_over_ask_over_allow() {
        let locked = FakeStore {
            open: Some(OpenTakeoverSummary {
                id: "hitl_1".into(),
                reason_kind: "captcha_verification".into(),
                summary: "等待滑块验证".into(),
            }),
            ..Default::default()
        };
        let dec = evaluate(
            &locked,
            &EvalInput {
                task_id: Some("t1"),
                tool: "bzemp_mouse_action",
                target: "",
                args: &json!({"action": "click"}),
                default_tier: RiskTier::Tier1Act,
                is_mutating_desktop: true,
                is_background: false,
            },
        )
        .unwrap();
        assert!(matches!(dec, PolicyDecision::HumanLockBlocked { ref takeover_id, .. } if takeover_id == "hitl_1"));

        let rule_store = FakeStore {
            rules: vec![
                PolicyRule {
                    id: 1,
                    effect: "allow".into(),
                    tool_pattern: "bzemp_software_*".into(),
                    target_prefix: "Microsoft.".into(),
                    risk_tier: "".into(),
                    note: "允许微软".into(),
                },
                PolicyRule {
                    id: 2,
                    effect: "deny".into(),
                    tool_pattern: "bzemp_software_*".into(),
                    target_prefix: "Microsoft.Blocked".into(),
                    risk_tier: "".into(),
                    note: "禁止特定包".into(),
                },
            ],
            ..Default::default()
        };
        let blocked = evaluate(
            &rule_store,
            &EvalInput {
                task_id: None,
                tool: "bzemp_software_manage",
                target: "Microsoft.BlockedApp",
                args: &json!({"action": "install"}),
                default_tier: RiskTier::Tier2Sensitive,
                is_mutating_desktop: false,
                is_background: false,
            },
        )
        .unwrap();
        assert!(matches!(blocked, PolicyDecision::Deny { .. }));
        assert!(validate_winget_package_id("Microsoft.VisualStudioCode").is_ok());
        assert!(validate_winget_package_id("bad;cmd").is_err());

        // 1) 超长中文参数不 panic；2) 合法接管请求不被自身红线误拦；3) 管道/换行命令不被判为只读
        let long_cn = "中文长文本测试".repeat(600);
        let d_cn = evaluate(
            &FakeStore::default(),
            &EvalInput {
                task_id: None,
                tool: "bzemp_keyboard_action",
                target: "",
                args: &json!({"action": "type_text", "text": long_cn}),
                default_tier: RiskTier::Tier1Act,
                is_mutating_desktop: true,
                is_background: false,
            },
        )
        .unwrap();
        assert!(matches!(d_cn, PolicyDecision::Allow { .. }));

        let d_hitl_self = evaluate(
            &FakeStore::default(),
            &EvalInput {
                task_id: Some("t1"),
                tool: "bzemp_request_human_takeover",
                target: "",
                args: &json!({"reason_kind": "captcha_verification", "summary": "严禁使用打码平台，请求真人接管"}),
                default_tier: RiskTier::Tier0Read,
                is_mutating_desktop: false,
                is_background: false,
            },
        )
        .unwrap();
        assert!(matches!(d_hitl_self, PolicyDecision::Allow { .. }));

        assert!(is_readonly_shell_command("winget list"));
        assert!(!is_readonly_shell_command("Get-Process | Stop-Process -Force"));
        assert!(!is_readonly_shell_command("ls\nrm -rf /"));
        assert!(!is_readonly_shell_command("echo $(whoami)"));

        // 4) 自定义 ask 规则命中已批准授权时应放行而非死循环审批
        let ask_with_grant = FakeStore {
            rules: vec![PolicyRule {
                id: 9,
                effect: "ask".into(),
                tool_pattern: "bzemp_browser_action".into(),
                target_prefix: "".into(),
                risk_tier: "".into(),
                note: "发布前复核".into(),
            }],
            grant: Some(GrantedApproval { id: "appr_9".into(), scope: "once".into() }),
            ..Default::default()
        };
        let d_ask = evaluate(
            &ask_with_grant,
            &EvalInput {
                task_id: Some("t1"),
                tool: "bzemp_browser_action",
                target: "https://example.com",
                args: &json!({"action": "click"}),
                default_tier: RiskTier::Tier1Act,
                is_mutating_desktop: true,
                is_background: false,
            },
        )
        .unwrap();
        assert!(matches!(d_ask, PolicyDecision::Allow { .. }));
    }
}
