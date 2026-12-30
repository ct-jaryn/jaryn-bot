use super::{config::RhythmOuSection, rng::Rng64};
use std::time::Instant;

/// 会话级节律调制器：基于 Ornstein-Uhlenbeck (OU) 均值回归随机过程，
/// 让连续桌面交互在数分钟内自然呈现“专注偏快 <-> 略顿偏慢”的连续呼吸感。
pub struct SessionRhythmModulator {
    pace: f64,
    last_tick: Instant,
}

impl SessionRhythmModulator {
    pub fn new(cfg: &RhythmOuSection) -> Self {
        let init = cfg.mu.clamp(cfg.min_pace.min(cfg.max_pace), cfg.max_pace.max(cfg.min_pace));
        Self { pace: init, last_tick: Instant::now() }
    }

    pub fn current_pace(&self) -> f64 {
        self.pace
    }

    /// 按逝去时间步进 OU 过程，返回当前动作应乘以的全局节律因子。
    pub fn next_pace(&mut self, cfg: &RhythmOuSection, rng: &mut Rng64) -> f64 {
        if cfg.max_pace <= 0.0 {
            self.pace = 0.0;
            return 0.0;
        }
        let dt = self.last_tick.elapsed().as_secs_f64().clamp(0.02, 30.0);
        self.last_tick = Instant::now();
        let drift = cfg.theta * (cfg.mu - self.pace) * dt;
        let diffusion = cfg.sigma * dt.sqrt() * rng.normal();
        self.pace = (self.pace + drift + diffusion).clamp(cfg.min_pace, cfg.max_pace);
        self.pace
    }
}
