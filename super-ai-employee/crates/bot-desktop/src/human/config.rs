use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HumanProfile {
    CarefulBrowse,
    NaturalDefault,
    FastOperator,
    InstantTest,
}

impl HumanProfile {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "careful_browse" | "careful" => Some(Self::CarefulBrowse),
            "natural_default" | "natural" | "default" => Some(Self::NaturalDefault),
            "fast_operator" | "fast" => Some(Self::FastOperator),
            "instant_test" | "instant" => Some(Self::InstantTest),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CarefulBrowse => "careful_browse",
            Self::NaturalDefault => "natural_default",
            Self::FastOperator => "fast_operator",
            Self::InstantTest => "instant_test",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InputFileConfig {
    pub input: InputSection,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct InputSection {
    pub backend: String,
    pub fallback_to_win32: bool,
    pub profile: String,
    pub emergency_stop_hotkey: String,
    pub deterministic_seed: u64,
    pub vhid: VhidSection,
    pub rhythm_ou: RhythmOuSection,
    pub mouse: MouseDynConfig,
    pub keyboard: KeyboardDynConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VhidSection {
    pub device_interface_guid: String,
    pub watchdog_timeout_ms: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RhythmOuSection {
    pub mu: f64,
    pub theta: f64,
    pub sigma: f64,
    pub min_pace: f64,
    pub max_pace: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseDynConfig {
    pub fitts_a_ms: f64,
    pub fitts_b_ms: f64,
    pub duration_min_ms: u64,
    pub duration_max_ms: u64,
    pub curve_arch_min: f64,
    pub curve_arch_max: f64,
    pub tremor_amp_px: f64,
    pub overshoot_prob: f64,
    pub overshoot_ratio_range: [f64; 2],
    pub frame_dt_ms_range: [u64; 2],
    pub hover_ms_range: [u64; 2],
    pub click_dwell_ms_range: [u64; 2],
    pub scroll_pause_ms_range: [u64; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardDynConfig {
    pub dwell_median_ms: f64,
    pub dwell_sigma: f64,
    pub flight_median_ms: f64,
    pub flight_sigma: f64,
    pub punctuation_pause_ms_range: [u64; 2],
    pub sentence_pause_ms_range: [u64; 2],
    pub thinking_pause_every_chars: [usize; 2],
    pub thinking_pause_ms_range: [u64; 2],
    pub cjk_chunk_chars_range: [usize; 2],
    pub allow_long_paste_above_chars: usize,
}

impl Default for InputSection {
    fn default() -> Self {
        Self::for_profile(HumanProfile::NaturalDefault)
    }
}

impl Default for VhidSection {
    fn default() -> Self {
        Self {
            device_interface_guid: crate::vhid_protocol::BZVHID_DEVICE_INTERFACE_GUID.into(),
            watchdog_timeout_ms: 500,
        }
    }
}

impl Default for RhythmOuSection {
    fn default() -> Self {
        Self { mu: 1.0, theta: 0.08, sigma: 0.14, min_pace: 0.76, max_pace: 1.38 }
    }
}

impl Default for MouseDynConfig {
    fn default() -> Self {
        Self {
            fitts_a_ms: 95.0,
            fitts_b_ms: 115.0,
            duration_min_ms: 75,
            duration_max_ms: 1450,
            curve_arch_min: 0.04,
            curve_arch_max: 0.18,
            tremor_amp_px: 1.1,
            overshoot_prob: 0.14,
            overshoot_ratio_range: [0.03, 0.09],
            frame_dt_ms_range: [5, 11],
            hover_ms_range: [55, 210],
            click_dwell_ms_range: [48, 132],
            scroll_pause_ms_range: [450, 1800],
        }
    }
}

impl Default for KeyboardDynConfig {
    fn default() -> Self {
        Self {
            dwell_median_ms: 72.0,
            dwell_sigma: 0.28,
            flight_median_ms: 108.0,
            flight_sigma: 0.36,
            punctuation_pause_ms_range: [160, 420],
            sentence_pause_ms_range: [320, 1050],
            thinking_pause_every_chars: [25, 55],
            thinking_pause_ms_range: [400, 1200],
            cjk_chunk_chars_range: [2, 5],
            allow_long_paste_above_chars: 180,
        }
    }
}

impl InputSection {
    pub fn for_profile(profile: HumanProfile) -> Self {
        let mut s = Self {
            backend: "auto".into(),
            fallback_to_win32: true,
            profile: profile.as_str().into(),
            emergency_stop_hotkey: "ctrl+alt+pause".into(),
            deterministic_seed: 0,
            vhid: VhidSection::default(),
            rhythm_ou: RhythmOuSection::default(),
            mouse: MouseDynConfig::default(),
            keyboard: KeyboardDynConfig::default(),
        };
        s.apply_profile_preset(profile);
        s
    }

    pub fn apply_profile_preset(&mut self, profile: HumanProfile) {
        self.profile = profile.as_str().into();
        match profile {
            HumanProfile::CarefulBrowse => {
                self.rhythm_ou.min_pace = 0.95;
                self.rhythm_ou.max_pace = 1.48;
                self.mouse.fitts_a_ms = 125.0;
                self.mouse.fitts_b_ms = 145.0;
                self.mouse.curve_arch_min = 0.06;
                self.mouse.curve_arch_max = 0.22;
                self.mouse.tremor_amp_px = 1.3;
                self.mouse.overshoot_prob = 0.16;
                self.mouse.hover_ms_range = [90, 280];
                self.mouse.click_dwell_ms_range = [60, 145];
                self.mouse.scroll_pause_ms_range = [800, 2600];
                self.keyboard.flight_median_ms = 140.0;
                self.keyboard.sentence_pause_ms_range = [450, 1400];
            }
            HumanProfile::NaturalDefault => {
                self.rhythm_ou = RhythmOuSection::default();
                self.mouse = MouseDynConfig::default();
                self.keyboard = KeyboardDynConfig::default();
            }
            HumanProfile::FastOperator => {
                self.rhythm_ou.min_pace = 0.65;
                self.rhythm_ou.max_pace = 1.15;
                self.mouse.fitts_a_ms = 70.0;
                self.mouse.fitts_b_ms = 90.0;
                self.mouse.curve_arch_min = 0.03;
                self.mouse.curve_arch_max = 0.14;
                self.mouse.tremor_amp_px = 0.8;
                self.mouse.overshoot_prob = 0.10;
                self.mouse.hover_ms_range = [35, 140];
                self.mouse.click_dwell_ms_range = [40, 105];
                self.mouse.scroll_pause_ms_range = [250, 900];
                self.keyboard.flight_median_ms = 78.0;
                self.keyboard.sentence_pause_ms_range = [200, 650];
            }
            HumanProfile::InstantTest => {
                self.rhythm_ou.min_pace = 0.0;
                self.rhythm_ou.max_pace = 0.0;
                self.mouse.fitts_a_ms = 0.0;
                self.mouse.fitts_b_ms = 0.0;
                self.mouse.duration_min_ms = 0;
                self.mouse.duration_max_ms = 0;
                self.mouse.hover_ms_range = [0, 0];
                self.mouse.click_dwell_ms_range = [0, 0];
                self.mouse.scroll_pause_ms_range = [0, 0];
                self.keyboard.dwell_median_ms = 0.0;
                self.keyboard.flight_median_ms = 0.0;
                self.keyboard.punctuation_pause_ms_range = [0, 0];
                self.keyboard.sentence_pause_ms_range = [0, 0];
                self.keyboard.thinking_pause_ms_range = [0, 0];
            }
        }
    }

    pub fn parsed_profile(&self) -> HumanProfile {
        HumanProfile::parse(&self.profile).unwrap_or(HumanProfile::NaturalDefault)
    }
}

pub fn input_config_path(root: &Path) -> PathBuf {
    root.join("config").join("input.toml")
}

pub fn load_input_config(root: &Path) -> InputFileConfig {
    let path = input_config_path(root);
    let mut cfg = fs::read_to_string(&path)
        .ok()
        .and_then(|s| toml::from_str::<InputFileConfig>(&s).ok())
        .unwrap_or_default();
    if let Some(b) = env::var("BZ_EMP_INPUT_BACKEND").ok().filter(|s| !s.trim().is_empty()) {
        cfg.input.backend = b.trim().to_string();
    }
    if let Some(p) = env::var("BZ_EMP_INPUT_PROFILE").ok().filter(|s| !s.trim().is_empty()) {
        if let Some(parsed) = HumanProfile::parse(&p) {
            cfg.input.apply_profile_preset(parsed);
        }
    }
    cfg
}

pub fn save_input_config(root: &Path, cfg: &InputFileConfig) -> Result<()> {
    let path = input_config_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let txt = toml::to_string_pretty(cfg).context("序列化 input.toml 失败")?;
    fs::write(&path, txt).with_context(|| format!("写入配置失败：{}", path.display()))?;
    Ok(())
}
