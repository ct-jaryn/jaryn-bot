pub mod config;
pub mod keyboard;
pub mod mouse;
pub mod player;
pub mod rhythm;
pub mod rng;

use self::{
    config::{load_input_config, save_input_config, HumanProfile, InputFileConfig},
    keyboard::{plan_typing, resolve_hotkey_vks},
    mouse::{plan_mouse_trajectory, plan_scroll_bursts, sample_point_in_rect},
    player::{
        check_lock_or_abort, play_click_button, play_hotkey, play_scroll, play_trajectory,
        play_typing, sleep_interruptible,
    },
    rhythm::SessionRhythmModulator,
    rng::Rng64,
};
use crate::input_backend::{InputBackend, MouseBtn};
use anyhow::{bail, Context, Result};
use bot_core::{KeyboardAction, MouseAction, Rect};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

/// Bot 2.1 拟人化生物力学输入总控引擎：
/// - 统一调度 OU 会话节律、鼠标轨迹、击键微时间与帧级可中断播放；
/// - 绝不用于人机验证绕过，且在 Human-Lock 激活时 ≤ 15ms 内急停并全键释放。
pub struct HumanizedInputEngine {
    root: PathBuf,
    backend: Arc<dyn InputBackend>,
    human_lock: Arc<AtomicBool>,
    state: Mutex<EngineState>,
}

struct EngineState {
    cfg: InputFileConfig,
    rhythm: SessionRhythmModulator,
    rng: Rng64,
    last_stats: Value,
}

struct MouseCtx {
    pace: f64,
    mcfg: config::MouseDynConfig,
    cur: (i32, i32),
    to_pt: (i32, i32),
    target_w: f64,
}

impl HumanizedInputEngine {
    pub fn new(root: &Path, backend: Arc<dyn InputBackend>) -> Self {
        let cfg = load_input_config(root);
        let rhythm = SessionRhythmModulator::new(&cfg.input.rhythm_ou);
        let rng = Rng64::from_seed(cfg.input.deterministic_seed);
        Self {
            root: root.to_path_buf(),
            backend,
            human_lock: Arc::new(AtomicBool::new(false)),
            state: Mutex::new(EngineState { cfg, rhythm, rng, last_stats: json!({}) }),
        }
    }

    pub fn new_with_profile(
        root: &Path,
        backend: Arc<dyn InputBackend>,
        profile: HumanProfile,
        seed: u64,
    ) -> Self {
        let mut cfg = InputFileConfig::default();
        cfg.input.apply_profile_preset(profile);
        cfg.input.deterministic_seed = seed;
        let rhythm = SessionRhythmModulator::new(&cfg.input.rhythm_ou);
        let rng = Rng64::from_seed(seed);
        Self {
            root: root.to_path_buf(),
            backend,
            human_lock: Arc::new(AtomicBool::new(false)),
            state: Mutex::new(EngineState { cfg, rhythm, rng, last_stats: json!({}) }),
        }
    }

    pub fn human_lock_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.human_lock)
    }

    pub fn set_human_lock(&self, locked: bool) {
        self.human_lock.store(locked, Ordering::Release);
        if locked {
            let _ = self.backend.release_all();
        }
    }

    pub fn set_profile(&self, profile_raw: &str, backend_pref: Option<&str>) -> Result<Value> {
        let parsed = HumanProfile::parse(profile_raw)
            .ok_or_else(|| anyhow::anyhow!("非法拟人档位：{profile_raw}（可选 natural_default/careful_browse/fast_operator/instant_test）"))?;
        let mut st = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        st.cfg.input.apply_profile_preset(parsed);
        if let Some(b) = backend_pref.filter(|s| !s.trim().is_empty()) {
            st.cfg.input.backend = b.trim().to_string();
        }
        st.rhythm = SessionRhythmModulator::new(&st.cfg.input.rhythm_ou);
        save_input_config(&self.root, &st.cfg)?;
        drop(st);
        Ok(self.status_json())
    }

    pub fn status_json(&self) -> Value {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        json!({
            "configured_backend": st.cfg.input.backend,
            "active_backend": self.backend.health_json(),
            "profile": st.cfg.input.parsed_profile().as_str(),
            "current_pace": st.rhythm.current_pace(),
            "human_lock_active": self.human_lock.load(Ordering::Acquire),
            "emergency_stop_hotkey": st.cfg.input.emergency_stop_hotkey,
            "last_action_stats": st.last_stats
        })
    }

    pub fn execute_mouse(
        &self,
        action: &MouseAction,
        bounds: Rect,
        target_rect: Option<Rect>,
    ) -> Result<String> {
        check_lock_or_abort(self.backend.as_ref(), &self.human_lock)?;
        let MouseCtx { pace, mcfg, cur, to_pt, target_w } = self.prepare_mouse_ctx(action, bounds, target_rect)?;
        match action.action.as_str() {
            "scroll" => {
                let delta = action.delta_y.unwrap_or(-360);
                let steps = {
                    let mut st = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
                    plan_scroll_bursts(delta, pace, &mcfg, &mut st.rng)
                };
                play_scroll(self.backend.as_ref(), &steps, &self.human_lock)?;
                self.record_stats(json!({"op": "scroll", "delta": delta, "bursts": steps.len(), "pace": pace}));
                Ok(format!("已拟人惯性滚动 delta={delta} ({} 段)", steps.len()))
            }
            "drag" => self.execute_drag(cur, action, bounds, pace, &mcfg),
            "move" | "click" | "double_click" | "right_click" => {
                let _ = action.x.or(target_rect.map(|r| r.x)).context("缺少鼠标目标坐标")?;
                let plan = {
                    let mut st = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
                    plan_mouse_trajectory(cur, to_pt, target_w, pace, &mcfg, &mut st.rng)
                };
                play_trajectory(self.backend.as_ref(), &plan, bounds, &self.human_lock)?;
                self.finish_pointer_clicks(action.action.as_str(), pace, &mcfg)?;
                self.record_stats(json!({
                    "backend": self.backend.caps().name, "op": action.action,
                    "dist_px": plan.dist_px.round(), "frames": plan.frames.len(),
                    "duration_ms": plan.total_ms, "overshoot": plan.overshoot, "pace": pace
                }));
                Ok(format!(
                    "已通过 {} 拟人执行 {} -> ({}, {}) [frames={}, {}ms]",
                    self.backend.caps().name, action.action, to_pt.0, to_pt.1, plan.frames.len(), plan.total_ms
                ))
            }
            other => bail!("不支持的鼠标操作：{other}"),
        }
    }

    fn prepare_mouse_ctx(
        &self,
        action: &MouseAction,
        bounds: Rect,
        target_rect: Option<Rect>,
    ) -> Result<MouseCtx> {
        let mut guard = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        let st = &mut *guard;
        let pace = st.rhythm.next_pace(&st.cfg.input.rhythm_ou, &mut st.rng);
        let mcfg = st.cfg.input.mouse.clone();
        let cur = self.backend.cursor_pos().unwrap_or((bounds.x + 120, bounds.y + 120));
        let (to_pt, target_w) = if let Some(r) = target_rect {
            (sample_point_in_rect(r, &mut st.rng), r.width.min(r.height) as f64)
        } else {
            ((action.x.unwrap_or(cur.0), action.y.unwrap_or(cur.1)), 36.0)
        };
        Ok(MouseCtx { pace, mcfg, cur, to_pt, target_w })
    }

    fn finish_pointer_clicks(&self, op: &str, pace: f64, mcfg: &config::MouseDynConfig) -> Result<()> {
        let mut st = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        let mut local_rng = Rng64::from_seed(st.rng.next_u64());
        drop(st);
        match op {
            "click" => play_click_button(self.backend.as_ref(), MouseBtn::Left, pace, mcfg, &mut local_rng, &self.human_lock),
            "right_click" => play_click_button(self.backend.as_ref(), MouseBtn::Right, pace, mcfg, &mut local_rng, &self.human_lock),
            "double_click" => {
                play_click_button(self.backend.as_ref(), MouseBtn::Left, pace, mcfg, &mut local_rng, &self.human_lock)?;
                if pace > 0.0 {
                    sleep_interruptible(local_rng.range_u64(75, 165), self.backend.as_ref(), &self.human_lock)?;
                }
                play_click_button(self.backend.as_ref(), MouseBtn::Left, pace, mcfg, &mut local_rng, &self.human_lock)
            }
            _ => Ok(()),
        }
    }

    fn execute_drag(
        &self,
        cur: (i32, i32),
        action: &MouseAction,
        bounds: Rect,
        pace: f64,
        mcfg: &config::MouseDynConfig,
    ) -> Result<String> {
        let start = (action.x.context("缺少起点 x")?, action.y.context("缺少起点 y")?);
        let end = (action.to_x.context("缺少终点 to_x")?, action.to_y.context("缺少终点 to_y")?);
        let (p1, p2, grab_ms, release_ms) = {
            let mut st = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
            let p1 = plan_mouse_trajectory(cur, start, 28.0, pace, mcfg, &mut st.rng);
            let p2 = plan_mouse_trajectory(start, end, 28.0, (pace * 1.18).min(1.6), mcfg, &mut st.rng);
            let g = if pace > 0.0 { st.rng.range_u64(70, 150) } else { 0 };
            let r = if pace > 0.0 { st.rng.range_u64(60, 130) } else { 0 };
            (p1, p2, g, r)
        };
        play_trajectory(self.backend.as_ref(), &p1, bounds, &self.human_lock)?;
        self.backend.mouse_button(MouseBtn::Left, true)?;
        if let Err(e) = sleep_interruptible(grab_ms, self.backend.as_ref(), &self.human_lock)
            .and_then(|_| play_trajectory(self.backend.as_ref(), &p2, bounds, &self.human_lock))
            .and_then(|_| sleep_interruptible(release_ms, self.backend.as_ref(), &self.human_lock))
        {
            let _ = self.backend.release_all();
            return Err(e);
        }
        self.backend.mouse_button(MouseBtn::Left, false)?;
        self.record_stats(json!({"op": "drag", "frames": p1.frames.len() + p2.frames.len(), "pace": pace}));
        Ok(format!("已拟人拖拽 ({},{}) -> ({},{})", start.0, start.1, end.0, end.1))
    }

    pub fn execute_keyboard(&self, action: &KeyboardAction) -> Result<String> {
        check_lock_or_abort(self.backend.as_ref(), &self.human_lock)?;
        let (pace, kcfg, seed) = {
            let mut guard = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
            let st = &mut *guard;
            let pace = st.rhythm.next_pace(&st.cfg.input.rhythm_ou, &mut st.rng);
            (pace, st.cfg.input.keyboard.clone(), st.rng.next_u64())
        };
        let mut rng = Rng64::from_seed(seed);
        match action.action.as_str() {
            "type_text" => {
                let txt = action.text.as_deref().unwrap_or("");
                let plan = plan_typing(txt, action.no_clipboard, pace, &kcfg, &mut rng);
                play_typing(self.backend.as_ref(), &plan, &self.human_lock)?;
                self.record_stats(json!({
                    "backend": self.backend.caps().name,
                    "op": "type_text",
                    "chars": txt.chars().count(),
                    "used_clipboard": plan.used_clipboard,
                    "duration_ms": plan.total_ms,
                    "pace": pace
                }));
                Ok(format!("已通过 {} 拟人输入 {} 字符", self.backend.caps().name, txt.chars().count()))
            }
            "hotkey" | "key_press" => {
                let vks = resolve_hotkey_vks(&action.keys)?;
                play_hotkey(self.backend.as_ref(), &vks, pace, &kcfg, &mut rng, &self.human_lock)?;
                self.record_stats(json!({"backend": self.backend.caps().name, "op": action.action, "keys": action.keys.len()}));
                Ok(format!("已通过 {} 发送组合键 {:?}", self.backend.caps().name, action.keys))
            }
            other => bail!("不支持的键盘操作：{other}"),
        }
    }

    fn record_stats(&self, v: Value) {
        if let Ok(mut st) = self.state.lock() {
            st.last_stats = v;
        }
    }
}
