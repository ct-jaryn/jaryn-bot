use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 双大脑运行模式（对应 Bot 2.1 `07-dual-brain-and-autonomy-design.md`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainMode {
    NativeLlm,
    BaizhiFallback,
    Hybrid,
    Auto,
}

impl BrainMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NativeLlm => "native_llm",
            Self::BaizhiFallback => "baizhi_fallback",
            Self::Hybrid => "hybrid",
            Self::Auto => "auto",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "native_llm" | "native" | "llm" => Some(Self::NativeLlm),
            "baizhi_fallback" | "baizhi" => Some(Self::BaizhiFallback),
            "hybrid" => Some(Self::Hybrid),
            "auto" | "" => Some(Self::Auto),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BrainCapabilities {
    pub supports_vision: bool,
    pub supports_tool_calling: bool,
    pub supports_streaming: bool,
    pub max_context_tokens: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BrainHealth {
    pub id: String,
    pub ok: bool,
    pub model: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BrainUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub estimated_cost_usd: f64,
    pub llm_calls: u32,
    pub vision_frames_sent: u32,
    pub vision_frames_skipped: u32,
}

#[derive(Clone, Debug)]
pub struct BrainCycleRequest {
    pub task_id: String,
    pub system_prompt: String,
    pub user_prompt: String,
    pub max_steps: usize,
    pub max_wall_secs: u64,
    pub is_background: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BrainCycleOutcome {
    pub completed: bool,
    pub suspended_reason: Option<String>,
    pub final_reply: String,
    pub steps_executed: usize,
    pub usage: BrainUsage,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CycleStepEvent {
    pub step_no: usize,
    pub kind: String,
    pub tool_name: Option<String>,
    pub summary: String,
}

pub trait CycleEventSink: Send + Sync {
    fn on_step(&self, event: &CycleStepEvent);
    fn should_stop(&self) -> bool {
        false
    }
}

/// 依赖倒置端口：由 `bot-runtime::ToolPipeline` 实现，使 L3 `bot-brain` 可直接调度工具而不产生反向依赖。
pub trait ToolExecutor: Send + Sync {
    fn list_tool_specs(&self) -> Value;
    fn invoke_tool(&self, name: &str, args: &Value, is_background: bool) -> Result<Value>;
}

/// 统一大脑抽象：自有 LLM/VLM 与可选百智办公均实现此契约。
pub trait BrainProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn capabilities(&self) -> BrainCapabilities;
    fn health_check(&self) -> Result<BrainHealth>;
    fn run_cycle(
        &self,
        req: &BrainCycleRequest,
        tools: &dyn ToolExecutor,
        sink: &dyn CycleEventSink,
    ) -> Result<BrainCycleOutcome>;
}
