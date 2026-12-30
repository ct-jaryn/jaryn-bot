use crate::config::{load_brain_config, BrainFileConfig};
use bot_core::BrainMode;
use serde_json::{json, Value};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectiveBrain {
    NativeLlm,
    BaizhiFallback,
    Hybrid,
    Degraded,
}

impl EffectiveBrain {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NativeLlm => "native_llm",
            Self::BaizhiFallback => "baizhi_fallback",
            Self::Hybrid => "hybrid",
            Self::Degraded => "degraded",
        }
    }

    pub fn uses_native_primary(&self) -> bool {
        matches!(self, Self::NativeLlm | Self::Hybrid)
    }
}

/// 按 Bot 2.1 双脑规则确定当前实际生效的大脑模式（有自有 LLM 则优先自主，无则回退百智，双有则混合）。
pub fn resolve_effective_brain(cfg: &BrainFileConfig, baizhi_available: bool) -> EffectiveBrain {
    let has_llm = cfg.has_llm_key();
    let bz_ok = cfg.brain.baizhi.enabled && baizhi_available;
    match cfg.parsed_mode() {
        BrainMode::NativeLlm => {
            if has_llm {
                EffectiveBrain::NativeLlm
            } else {
                EffectiveBrain::Degraded
            }
        }
        BrainMode::BaizhiFallback => {
            if bz_ok {
                EffectiveBrain::BaizhiFallback
            } else {
                EffectiveBrain::Degraded
            }
        }
        BrainMode::Hybrid => match (has_llm, bz_ok) {
            (true, true) => EffectiveBrain::Hybrid,
            (true, false) => EffectiveBrain::NativeLlm,
            (false, true) => EffectiveBrain::BaizhiFallback,
            (false, false) => EffectiveBrain::Degraded,
        },
        BrainMode::Auto => match (has_llm, bz_ok) {
            (true, true) => EffectiveBrain::Hybrid,
            (true, false) => EffectiveBrain::NativeLlm,
            (false, true) => EffectiveBrain::BaizhiFallback,
            (false, false) => EffectiveBrain::Degraded,
        },
    }
}

pub fn brain_status_json(root: &Path, baizhi_available: bool) -> Value {
    let cfg = load_brain_config(root);
    let eff = resolve_effective_brain(&cfg, baizhi_available);
    json!({
        "configured_mode": cfg.parsed_mode().as_str(),
        "effective_mode": eff.as_str(),
        "llm_ready": cfg.has_llm_key(),
        "llm_model": cfg.brain.llm.model,
        "llm_base_url": cfg.brain.llm.base_url,
        "llm_api_key_env": cfg.brain.llm.api_key_env,
        "vision_enabled": cfg.brain.vision.enabled,
        "mcp_inline_image": cfg.brain.vision.mcp_inline_image,
        "baizhi_enabled": cfg.brain.baizhi.enabled,
        "baizhi_available": baizhi_available,
        "baizhi_optional": eff.uses_native_primary(),
        "heartbeat_lease_secs": cfg.brain.heartbeat_lease_secs,
        "daily_budget_usd": cfg.brain.daily_budget_usd
    })
}
