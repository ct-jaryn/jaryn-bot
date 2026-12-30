use anyhow::{ensure, Context, Result};
use bot_core::{local_parts, unix_from_local};
use bot_store::{repo, Store};
use serde_json::Value;

fn parse_hhmm(s: &str) -> Result<(u32, u32)> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    ensure!(parts.len() == 2, "时间格式必须为 HH:MM");
    let h: u32 = parts[0].parse().context("小时必须是 00..23")?;
    let m: u32 = parts[1].parse().context("分钟必须是 00..59")?;
    ensure!(h < 24 && m < 60, "时间范围必须为 00:00..23:59");
    Ok((h, m))
}

/// 计算下一次定时执行 Unix 时间戳（东八区 UTC+8）。
pub fn compute_next_due(schedule: &Value, after_ts: i64) -> Option<i64> {
    if !schedule["enabled"].as_bool().unwrap_or(false) {
        return None;
    }
    match schedule["mode"].as_str().unwrap_or("manual") {
        "manual" => None,
        "continuous" => {
            let cd = schedule["cooldown_secs"].as_i64().unwrap_or(60).clamp(5, 3600);
            Some(after_ts + cd)
        }
        "interval" => {
            let mins = schedule["interval_minutes"].as_i64().unwrap_or(60).max(5);
            Some(after_ts + mins * 60)
        }
        "daily" => {
            let (hh, mm) = parse_hhmm(schedule["time"].as_str().unwrap_or("09:00")).ok()?;
            for offset in 0..=2i64 {
                let (y, m, d, _, _, _, _) = local_parts(after_ts + offset * 86_400);
                let cand = unix_from_local(y, m, d, hh, mm);
                if cand > after_ts {
                    return Some(cand);
                }
            }
            None
        }
        _ => None,
    }
}

/// 查询下一条到期可执行任务（包含定时任务与 GoalGraph 跨天唤醒节点；Human-Lock 期间自动让路）。
pub fn find_due_task(store: &Store) -> Option<String> {
    let conn = store.open().ok()?;
    if repo::takeovers::find_any_open(&conn).ok().flatten().is_some() {
        return None;
    }
    repo::tasks::find_due_task(&conn).or_else(|| repo::goals::find_due_goal_task(&conn, bot_core::now()))
}
