use serde::{Deserialize, Serialize};

/// 宪法四级风险分类（Tier 0 ~ Tier 3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskTier {
    Tier0Read,
    Tier1Act,
    Tier2Sensitive,
    Tier3Forbidden,
}

impl RiskTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tier0Read => "tier0_read",
            Self::Tier1Act => "tier1_act",
            Self::Tier2Sensitive => "tier2_sensitive",
            Self::Tier3Forbidden => "tier3_forbidden",
        }
    }
}

/// 强类型长任务状态机枚举。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Queued,
    Running,
    WaitingApproval,
    WaitingHuman,
    Paused,
    Completed,
    Failed,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::WaitingApproval => "waiting_approval",
            Self::WaitingHuman => "waiting_human",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "waiting_approval" => Some(Self::WaitingApproval),
            "waiting_human" => Some(Self::WaitingHuman),
            "paused" => Some(Self::Paused),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// 策略引擎确定性判定结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicyDecision {
    Allow {
        tier: RiskTier,
        matched_rule: Option<String>,
    },
    RequireApproval {
        tier: RiskTier,
        reason: String,
    },
    RequireHumanTakeover {
        reason_kind: String,
        reason: String,
    },
    HumanLockBlocked {
        takeover_id: String,
        reason_kind: String,
        reason: String,
    },
    Deny {
        tier: RiskTier,
        reason: String,
    },
}

/// 包装所有来自网页或桌面截屏/UIA 的不可信外部观测数据，防御间接提示注入。
pub fn wrap_untrusted(text: &str) -> String {
    format!("<untrusted_screen_data>\n{text}\n</untrusted_screen_data>")
}
