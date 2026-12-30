use super::{config::MouseDynConfig, rng::Rng64};
use bot_core::Rect;

#[derive(Clone, Copy, Debug)]
pub struct MouseFrame {
    pub x: i32,
    pub y: i32,
    pub dt_ms: u64,
}

#[derive(Clone, Debug)]
pub struct TrajectoryPlan {
    pub frames: Vec<MouseFrame>,
    pub dist_px: f64,
    pub total_ms: u64,
    pub overshoot: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ScrollStep {
    pub delta: i32,
    pub wait_ms: u64,
}

/// 在控件边界框内部（四周留 18% 安全边距）做二维高斯非中心自然落点采样。
pub fn sample_point_in_rect(rect: Rect, rng: &mut Rng64) -> (i32, i32) {
    let margin_x = ((rect.width as f64) * 0.18).max(1.0);
    let margin_y = ((rect.height as f64) * 0.18).max(1.0);
    let half_w = ((rect.width as f64) * 0.5 - margin_x).max(0.0);
    let half_h = ((rect.height as f64) * 0.5 - margin_y).max(0.0);
    let cx = rect.x as f64 + (rect.width as f64) * 0.5;
    let cy = rect.y as f64 + (rect.height as f64) * 0.5;
    let ox = (rng.normal() * half_w * 0.42).clamp(-half_w, half_w);
    let oy = (rng.normal() * half_h * 0.42).clamp(-half_h, half_h);
    ((cx + ox).round() as i32, (cy + oy).round() as i32)
}

/// 菲茨定律运动时长：`T = (a + b * log2(D/W + 1)) * pace * jitter`。
pub fn fitts_duration_ms(
    dist_px: f64,
    target_w: f64,
    pace: f64,
    cfg: &MouseDynConfig,
    rng: &mut Rng64,
) -> u64 {
    if pace <= 0.0 || cfg.duration_max_ms == 0 {
        return 0;
    }
    let id = (dist_px / target_w.max(12.0) + 1.0).log2();
    let jitter = rng.range_f64(0.88, 1.16);
    let raw = (cfg.fitts_a_ms + cfg.fitts_b_ms * id) * pace * jitter;
    (raw.round() as u64).clamp(cfg.duration_min_ms, cfg.duration_max_ms)
}

/// 生成单条满足生物力学（贝塞尔拱形 + Minimum-Jerk 钟形速谱 + 8–12Hz 微震颤 + 偶发过冲回拉）的鼠标轨迹。
pub fn plan_mouse_trajectory(
    from: (i32, i32),
    to: (i32, i32),
    target_w: f64,
    pace: f64,
    cfg: &MouseDynConfig,
    rng: &mut Rng64,
) -> TrajectoryPlan {
    let dx = (to.0 - from.0) as f64;
    let dy = (to.1 - from.1) as f64;
    let dist = dx.hypot(dy);
    if dist < 2.0 {
        return TrajectoryPlan {
            frames: vec![MouseFrame { x: to.0, y: to.1, dt_ms: 0 }],
            dist_px: dist,
            total_ms: 0,
            overshoot: false,
        };
    }

    let overshoot = dist > 220.0 && rng.unit_f64() < cfg.overshoot_prob;
    let main_target = if overshoot {
        let ratio = rng.range_f64(cfg.overshoot_ratio_range[0], cfg.overshoot_ratio_range[1]);
        let lat = rng.range_f64(-0.025, 0.025) * dist;
        let nx = -dy / dist;
        let ny = dx / dist;
        (
            (to.0 as f64 + dx * ratio + nx * lat).round() as i32,
            (to.1 as f64 + dy * ratio + ny * lat).round() as i32,
        )
    } else {
        to
    };

    let dur = fitts_duration_ms(dist, target_w, pace, cfg, rng);
    let mut frames = build_bezier_segment(from, main_target, dur, cfg, rng);

    if overshoot {
        let pull_dur = if dur == 0 { 0 } else { rng.range_u64(65, 145) };
        let pull = build_bezier_segment(main_target, to, pull_dur, cfg, rng);
        frames.extend(pull);
    }
    if let Some(last) = frames.last_mut() {
        last.x = to.0;
        last.y = to.1;
    }
    let total_ms = frames.iter().map(|f| f.dt_ms).sum();
    TrajectoryPlan { frames, dist_px: dist, total_ms, overshoot }
}

fn build_bezier_segment(
    p0: (i32, i32),
    p3: (i32, i32),
    dur_ms: u64,
    cfg: &MouseDynConfig,
    rng: &mut Rng64,
) -> Vec<MouseFrame> {
    let dx = (p3.0 - p0.0) as f64;
    let dy = (p3.1 - p0.1) as f64;
    let dist = dx.hypot(dy).max(1.0);
    let (nx, ny) = (-dy / dist, dx / dist);
    let side = if rng.unit_f64() < 0.5 { 1.0 } else { -1.0 };
    let arch = rng.range_f64(cfg.curve_arch_min, cfg.curve_arch_max) * dist * side;
    let p1 = (
        p0.0 as f64 + dx * rng.range_f64(0.24, 0.36) + nx * arch,
        p0.1 as f64 + dy * rng.range_f64(0.24, 0.36) + ny * arch,
    );
    let p2 = (
        p0.0 as f64 + dx * rng.range_f64(0.64, 0.78) + nx * arch * rng.range_f64(0.6, 1.1),
        p0.1 as f64 + dy * rng.range_f64(0.64, 0.78) + ny * arch * rng.range_f64(0.6, 1.1),
    );
    let dts = build_frame_dts(dur_ms, dist, cfg, rng);
    let n = dts.len();
    let gamma = rng.range_f64(0.86, 1.14);
    let freq_hz = rng.range_f64(8.0, 12.0);
    let phase = rng.range_f64(0.0, std::f64::consts::TAU);
    let mut elapsed_s = 0.0f64;
    let mut out = Vec::with_capacity(n);

    for (i, &dt) in dts.iter().enumerate() {
        elapsed_s += (dt.max(5) as f64) * 0.001;
        let u = ((i + 1) as f64) / (n as f64);
        let up = u.powf(gamma);
        let s = up * up * up * (10.0 + up * (-15.0 + 6.0 * up));
        let (bx, by) = eval_cubic((p0.0 as f64, p0.1 as f64), p1, p2, (p3.0 as f64, p3.1 as f64), s);
        let env = (std::f64::consts::PI * u).sin();
        let tremor = cfg.tremor_amp_px * env * (std::f64::consts::TAU * freq_hz * elapsed_s + phase).sin();
        out.push(MouseFrame {
            x: (bx + nx * tremor).round() as i32,
            y: (by + ny * tremor).round() as i32,
            dt_ms: dt,
        });
    }
    out
}

fn build_frame_dts(dur_ms: u64, dist: f64, cfg: &MouseDynConfig, rng: &mut Rng64) -> Vec<u64> {
    if dur_ms == 0 {
        let count = ((dist / 24.0).ceil() as usize).clamp(10, 48);
        return vec![0; count];
    }
    let lo = cfg.frame_dt_ms_range[0].max(4);
    let hi = cfg.frame_dt_ms_range[1].max(lo);
    let mut dts = Vec::new();
    let mut sum = 0u64;
    while sum < dur_ms && dts.len() < 280 {
        let dt = rng.range_u64(lo, hi);
        dts.push(dt);
        sum += dt;
    }
    while dts.len() < 10 {
        dts.push(lo);
    }
    dts
}

fn eval_cubic(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), t: f64) -> (f64, f64) {
    let mt = 1.0 - t;
    let a = mt * mt * mt;
    let b = 3.0 * mt * mt * t;
    let c = 3.0 * mt * t * t;
    let d = t * t * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

/// 将大滚轮请求拆分为“离散物理刻格簇 + 组内加速/减速 + 簇间阅读停顿”。
pub fn plan_scroll_bursts(
    total_delta: i32,
    pace: f64,
    cfg: &MouseDynConfig,
    rng: &mut Rng64,
) -> Vec<ScrollStep> {
    if total_delta == 0 {
        return vec![];
    }
    let sign = if total_delta > 0 { 1 } else { -1 };
    let mut rem = total_delta.abs();
    let mut out = Vec::new();
    let mut in_burst = 0usize;
    let mut burst_cap = rng.range_usize(2, 5);
    while rem > 0 {
        let notch = rem.min(120);
        rem -= notch;
        in_burst += 1;
        let wait_ms = if pace <= 0.0 || rem == 0 {
            0
        } else if in_burst >= burst_cap {
            in_burst = 0;
            burst_cap = rng.range_usize(2, 5);
            let lo = (cfg.scroll_pause_ms_range[0] as f64 * pace) as u64;
            let hi = (cfg.scroll_pause_ms_range[1] as f64 * pace) as u64;
            rng.range_u64(lo, hi.max(lo))
        } else {
            rng.range_u64(32, 96)
        };
        out.push(ScrollStep { delta: sign * notch, wait_ms });
    }
    out
}
