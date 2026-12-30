use super::{
    config::{KeyboardDynConfig, MouseDynConfig},
    keyboard::{KeyAtom, TypingPlan},
    mouse::{ScrollStep, TrajectoryPlan},
    rng::Rng64,
};
use crate::input_backend::{InputBackend, MouseBtn};
use anyhow::{bail, Result};
use bot_core::Rect;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const VK_SHIFT: u16 = 0x10;

/// 检查 Human-Lock 并在激活时立即执行 `release_all()` 防卡键。
pub fn check_lock_or_abort(backend: &dyn InputBackend, lock: &AtomicBool) -> Result<()> {
    if lock.load(Ordering::Acquire) {
        let _ = backend.release_all();
        bail!("Human-Lock 已触发，输入帧播放已在 15ms 内紧急中止并释放全部键鼠")
    }
    Ok(())
}

/// 按 ≤ 4ms 微片可中断休眠，确保任意长停顿都在 < 15ms 内响应 Human-Lock 急停。
pub fn sleep_interruptible(
    ms: u64,
    backend: &dyn InputBackend,
    lock: &AtomicBool,
) -> Result<()> {
    if ms == 0 {
        return check_lock_or_abort(backend, lock);
    }
    let deadline = Instant::now() + Duration::from_millis(ms);
    loop {
        check_lock_or_abort(backend, lock)?;
        let now = Instant::now();
        if now >= deadline {
            return Ok(());
        }
        let rem = deadline.saturating_duration_since(now);
        thread::sleep(rem.min(Duration::from_millis(4)));
    }
}

pub fn play_trajectory(
    backend: &dyn InputBackend,
    plan: &TrajectoryPlan,
    bounds: Rect,
    lock: &AtomicBool,
) -> Result<()> {
    for frame in &plan.frames {
        check_lock_or_abort(backend, lock)?;
        backend.move_abs(frame.x, frame.y, bounds)?;
        sleep_interruptible(frame.dt_ms, backend, lock)?;
    }
    Ok(())
}

pub fn play_click_button(
    backend: &dyn InputBackend,
    btn: MouseBtn,
    pace: f64,
    cfg: &MouseDynConfig,
    rng: &mut Rng64,
    lock: &AtomicBool,
) -> Result<()> {
    if pace > 0.0 {
        let hover = rng.range_u64(cfg.hover_ms_range[0], cfg.hover_ms_range[1]);
        sleep_interruptible(hover, backend, lock)?;
    }
    check_lock_or_abort(backend, lock)?;
    backend.mouse_button(btn, true)?;
    let dwell = if pace > 0.0 {
        rng.range_u64(cfg.click_dwell_ms_range[0], cfg.click_dwell_ms_range[1])
    } else {
        0
    };
    if let Err(e) = sleep_interruptible(dwell, backend, lock) {
        let _ = backend.release_all();
        return Err(e);
    }
    backend.mouse_button(btn, false)?;
    Ok(())
}

pub fn play_scroll(
    backend: &dyn InputBackend,
    steps: &[ScrollStep],
    lock: &AtomicBool,
) -> Result<()> {
    for st in steps {
        check_lock_or_abort(backend, lock)?;
        backend.scroll_wheel(st.delta)?;
        sleep_interruptible(st.wait_ms, backend, lock)?;
    }
    Ok(())
}

pub fn play_typing(
    backend: &dyn InputBackend,
    plan: &TypingPlan,
    lock: &AtomicBool,
) -> Result<()> {
    for step in &plan.steps {
        check_lock_or_abort(backend, lock)?;
        match &step.atom {
            KeyAtom::PasteChunk(txt) => backend.paste_clipboard_text(txt)?,
            KeyAtom::UnicodeChar(ch) => {
                backend.key_unicode(*ch)?;
                sleep_interruptible(step.dwell_ms, backend, lock)?;
            }
            KeyAtom::VkChar { vk, shift } => {
                if *shift {
                    backend.key_vk(VK_SHIFT, true)?;
                    sleep_interruptible(step.pre_shift_ms, backend, lock)?;
                }
                backend.key_vk(*vk, true)?;
                if let Err(e) = sleep_interruptible(step.dwell_ms, backend, lock) {
                    let _ = backend.release_all();
                    return Err(e);
                }
                backend.key_vk(*vk, false)?;
                if *shift {
                    sleep_interruptible(step.post_shift_ms, backend, lock)?;
                    backend.key_vk(VK_SHIFT, false)?;
                }
            }
        }
        sleep_interruptible(step.flight_after_ms, backend, lock)?;
    }
    Ok(())
}

pub fn play_hotkey(
    backend: &dyn InputBackend,
    vks: &[u16],
    pace: f64,
    cfg: &KeyboardDynConfig,
    rng: &mut Rng64,
    lock: &AtomicBool,
) -> Result<()> {
    for &vk in vks {
        check_lock_or_abort(backend, lock)?;
        backend.key_vk(vk, true)?;
        if pace > 0.0 {
            sleep_interruptible(rng.range_u64(18, 52), backend, lock)?;
        }
    }
    let hold = if pace > 0.0 && cfg.dwell_median_ms > 0.0 {
        rng.range_u64(40, 105)
    } else {
        0
    };
    if let Err(e) = sleep_interruptible(hold, backend, lock) {
        let _ = backend.release_all();
        return Err(e);
    }
    for &vk in vks.iter().rev() {
        backend.key_vk(vk, false)?;
        if pace > 0.0 {
            sleep_interruptible(rng.range_u64(14, 42), backend, lock)?;
        }
    }
    Ok(())
}
