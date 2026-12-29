use crate::dispatcher::status;
use anyhow::{bail, Result};
use bot_core::{now, parse_iso8601_utc_secs};
use serde_json::Value as V;
use std::{
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WaitIdleOutcome {
    Idle,
    Stalled {
        elapsed_secs: u64,
        last_updated_at: String,
    },
}

/// 监测百智办公桌面会话活跃度：持续刷新自动宽限，长期无更新判定僵死。
#[derive(Default)]
pub struct ActivityWatch(Option<(String, Instant)>);

impl ActivityWatch {
    pub fn observe(&mut self, sess: &V, stall_secs: u64) -> Option<WaitIdleOutcome> {
        let upd = sess["updated_at"].as_str().unwrap_or("");
        let active = matches!(
            sess["status"].as_str(),
            Some("running" | "created" | "queued" | "pending")
        );
        if upd.is_empty() || !active {
            self.0 = None;
            return None;
        }
        if let Some((prev, since)) = &self.0 {
            if prev == upd {
                let current = now();
                let age = parse_iso8601_utc_secs(upd)
                    .filter(|&t| t <= current + 60)
                    .map_or(0, |t| (current - t).max(0) as u64);
                let elapsed = since.elapsed().as_secs().max(age);
                if elapsed >= stall_secs {
                    return Some(WaitIdleOutcome::Stalled {
                        elapsed_secs: elapsed,
                        last_updated_at: upd.to_owned(),
                    });
                }
                return None;
            }
        }
        self.0 = Some((upd.to_owned(), Instant::now()));
        None
    }
}

fn poll_interval() -> Duration {
    let ms = std::env::var("BZ_EMP_POLL_MS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(4000)
        .clamp(20, 30_000);
    Duration::from_millis(ms)
}

/// 轮询本地只读 `monkeyai_status`，安全等待桌面端会话完成（绝不撞 512 KiB/401）。
pub fn wait_desktop_session_idle(
    bin: &str,
    cwd: Option<&str>,
    session_id: &str,
    max_wait_secs: u64,
    stall_secs: u64,
) -> Result<WaitIdleOutcome> {
    let start = Instant::now();
    let base = max_wait_secs.clamp(5, 7200);
    let mut deadline = start + Duration::from_secs(base);
    let hard_cap = start + Duration::from_secs((base + 1800).min(9000));
    let interval = poll_interval();
    let (mut idle_streak, mut seen) = (0u32, false);
    let (mut last_upd, mut last_act) = (String::new(), start);
    let mut watch = ActivityWatch::default();

    loop {
        if let Ok(st) = status(bin, cwd) {
            let sess = st["desktop_sessions"]
                .as_array()
                .and_then(|arr| arr.iter().find(|s| s["session_id"].as_str() == Some(session_id)));
            if let Some(s) = sess {
                seen = true;
                let upd = s["updated_at"].as_str().unwrap_or("");
                if !upd.is_empty() && upd != last_upd {
                    last_upd = upd.to_string();
                    last_act = Instant::now();
                }
                if let Some(stalled) = watch.observe(s, stall_secs.max(1)) {
                    return Ok(stalled);
                }
                let st_str = s["status"].as_str().unwrap_or("unknown");
                if matches!(st_str, "idle" | "completed" | "failed" | "stopped" | "cancelled") {
                    idle_streak += 1;
                    if idle_streak >= 2 {
                        return Ok(WaitIdleOutcome::Idle);
                    }
                } else {
                    idle_streak = 0;
                    maybe_extend(&mut deadline, hard_cap, last_act, &last_upd);
                }
            } else if seen {
                return Ok(WaitIdleOutcome::Idle);
            }
        }
        if Instant::now() >= deadline {
            bail!("等待百智办公桌面会话 {session_id} 超过 {}s 超时", start.elapsed().as_secs());
        }
        thread::sleep(interval);
    }
}

fn maybe_extend(deadline: &mut Instant, hard_cap: Instant, last_act: Instant, last_upd: &str) {
    if Instant::now() + Duration::from_secs(15) >= *deadline
        && *deadline < hard_cap
        && last_act.elapsed() < Duration::from_secs(300)
        && !last_upd.is_empty()
    {
        *deadline = (*deadline + Duration::from_secs(300)).min(hard_cap);
    }
}

/// 查询目标项目在百智办公桌面端当前全部活跃会话（防并发叠单守卫）。
pub fn active_desktop_sessions(bin: &str, cwd: Option<&str>, project_id: Option<&str>) -> Result<Vec<V>> {
    let st = status(bin, cwd)?;
    let mut active = Vec::new();
    if let Some(arr) = st["desktop_sessions"].as_array() {
        for item in arr {
            if let Some(pid) = project_id.filter(|s| !s.trim().is_empty()) {
                if item["project_id"].as_str() != Some(pid) {
                    continue;
                }
            }
            let s = item["status"].as_str().unwrap_or("");
            if matches!(s, "running" | "created" | "queued" | "pending") {
                active.push(item.clone());
            }
        }
    }
    Ok(active)
}

/// 派单前等待同项目活跃桌面会话空闲（可排除当前准备续接的 `exclude_session_id`）。
pub fn wait_project_sessions_free(
    bin: &str,
    cwd: Option<&str>,
    project_id: Option<&str>,
    exclude_session_id: Option<&str>,
    max_wait_secs: u64,
) -> Result<usize> {
    let deadline = Instant::now() + Duration::from_secs(max_wait_secs.clamp(1, 600));
    let interval = poll_interval();
    let mut waited_rounds = 0usize;
    loop {
        let busy: Vec<V> = active_desktop_sessions(bin, cwd, project_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|item| {
                exclude_session_id.is_none_or(|ex| item["session_id"].as_str() != Some(ex))
            })
            .collect();
        if busy.is_empty() {
            return Ok(waited_rounds);
        }
        if Instant::now() >= deadline {
            bail!(
                "百智办公桌面端该项目仍有 {} 个活跃会话运行中，已触发并发防重派保护（避免叠单）",
                busy.len()
            );
        }
        waited_rounds += 1;
        thread::sleep(interval);
    }
}
