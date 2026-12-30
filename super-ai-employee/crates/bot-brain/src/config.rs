use anyhow::{Context, Result};
use bot_core::BrainMode;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainFileConfig {
    pub brain: BrainSection,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainSection {
    pub mode: String,
    pub fallback_to_baizhi_on_quota: bool,
    pub enable_baizhi_capability_tool: bool,
    pub max_cycle_steps: usize,
    pub heartbeat_lease_secs: i64,
    pub daily_budget_usd: f64,
    pub llm: LlmProfile,
    pub vision: VisionConfig,
    pub baizhi: BaizhiConfig,
}

impl Default for BrainSection {
    fn default() -> Self {
        Self {
            mode: "auto".into(),
            fallback_to_baizhi_on_quota: true,
            enable_baizhi_capability_tool: true,
            max_cycle_steps: 24,
            heartbeat_lease_secs: 60,
            daily_budget_usd: 5.0,
            llm: LlmProfile::default(),
            vision: VisionConfig::default(),
            baizhi: BaizhiConfig::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmProfile {
    pub provider: String,
    pub base_url: String,
    pub api_key_env: String,
    pub model: String,
    pub temperature: f32,
    pub max_tokens: u32,
    pub timeout_secs: u64,
    pub max_retries: u32,
}

impl Default for LlmProfile {
    fn default() -> Self {
        Self {
            provider: "openai_compat".into(),
            base_url: "https://api.openai.com/v1".into(),
            api_key_env: "BZ_EMP_LLM_API_KEY".into(),
            model: "gpt-4o-mini".into(),
            temperature: 0.3,
            max_tokens: 2048,
            timeout_secs: 90,
            max_retries: 3,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VisionConfig {
    pub enabled: bool,
    pub reuse_llm: bool,
    pub base_url: String,
    pub api_key_env: String,
    pub model: String,
    pub max_image_width: u32,
    pub image_format: String,
    pub image_quality: u8,
    pub frame_diff_threshold: f64,
    pub mcp_inline_image: bool,
}

impl Default for VisionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            reuse_llm: true,
            base_url: String::new(),
            api_key_env: "BZ_EMP_VISION_API_KEY".into(),
            model: String::new(),
            max_image_width: 1280,
            image_format: "png".into(),
            image_quality: 75,
            frame_diff_threshold: 0.03,
            mcp_inline_image: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BaizhiConfig {
    pub enabled: bool,
    pub bin_path: String,
    pub default_project_id: String,
    pub default_model: String,
}

impl Default for BaizhiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            bin_path: String::new(),
            default_project_id: String::new(),
            default_model: String::new(),
        }
    }
}

pub fn config_path(root: &Path) -> PathBuf {
    root.join("config").join("brain.toml")
}

/// 加载 `<data_dir>/config/brain.toml` 并按“环境变量 > 配置文件 > 默认值”叠加覆写（绝不落盘明文 Key）。
pub fn load_brain_config(root: &Path) -> BrainFileConfig {
    let path = config_path(root);
    let mut cfg = fs::read_to_string(&path)
        .ok()
        .and_then(|s| toml::from_str::<BrainFileConfig>(&s).ok())
        .unwrap_or_default();
    apply_env_overrides(&mut cfg);
    cfg
}

fn apply_env_overrides(cfg: &mut BrainFileConfig) {
    if let Some(v) = env::var("BZ_EMP_BRAIN_MODE").ok().filter(|s| !s.trim().is_empty()) {
        cfg.brain.mode = v.trim().to_string();
    }
    if let Some(v) = env::var("BZ_EMP_LLM_BASE_URL").ok().filter(|s| !s.trim().is_empty()) {
        cfg.brain.llm.base_url = v.trim().to_string();
    }
    if let Some(v) = env::var("BZ_EMP_LLM_MODEL").ok().filter(|s| !s.trim().is_empty()) {
        cfg.brain.llm.model = v.trim().to_string();
    }
    if let Some(v) = env::var("BZ_EMP_VISION_MODEL").ok().filter(|s| !s.trim().is_empty()) {
        cfg.brain.vision.model = v.trim().to_string();
        cfg.brain.vision.reuse_llm = false;
    }
    if let Ok(v) = env::var("BZ_EMP_MCP_INLINE_IMAGE") {
        cfg.brain.vision.mcp_inline_image = matches!(v.trim(), "1" | "true" | "TRUE");
    }
    if let Some(v) = env::var("BZ_EMP_MONKEYAI_MCP").ok().filter(|s| !s.trim().is_empty()) {
        cfg.brain.baizhi.bin_path = v.trim().to_string();
    }
}

pub fn save_brain_config(root: &Path, cfg: &BrainFileConfig) -> Result<()> {
    let path = config_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = toml::to_string_pretty(cfg).context("序列化 brain.toml 失败")?;
    fs::write(&path, text).with_context(|| format!("写入配置失败：{}", path.display()))?;
    Ok(())
}

impl BrainFileConfig {
    pub fn parsed_mode(&self) -> BrainMode {
        BrainMode::parse(&self.brain.mode).unwrap_or(BrainMode::Auto)
    }

    pub fn llm_api_key(&self) -> Option<String> {
        let key_env = self.brain.llm.api_key_env.trim();
        if key_env.is_empty() {
            return None;
        }
        env::var(key_env).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }

    pub fn has_llm_key(&self) -> bool {
        self.llm_api_key().is_some()
            || self.brain.llm.base_url.contains("127.0.0.1")
            || self.brain.llm.base_url.contains("localhost")
    }
}
