use std::time::{SystemTime, UNIX_EPOCH};

/// 当前 Unix 秒时间戳。
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// 将 Unix 秒时间戳按东八区（UTC+8）转为 `(year, month, day, hour, minute, second, weekday 1..=7)`。
pub fn local_parts(ts: i64) -> (i64, u32, u32, u32, u32, u32, u32) {
    let shifted = ts + 8 * 3600;
    let (y, m, d, hh, mm, ss) = civil_from_unix(shifted);
    let days = shifted.div_euclid(86_400);
    let wd = ((days + 3).rem_euclid(7) + 1) as u32;
    (y, m, d, hh, mm, ss, wd)
}

/// 将东八区 `(year, month, day, hour, minute)` 转回 Unix 秒时间戳。
pub fn unix_from_local(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe as i64 - 719_468;
    days * 86_400 + (hour as i64) * 3600 + (minute as i64) * 60 - 8 * 3600
}

/// 将 Unix 秒时间戳按东八区格式化为 `YYYY-MM-DD HH:MM:SS`。
pub fn format_local_datetime(ts: i64) -> String {
    let (y, m, d, hh, mm, ss) = civil_from_unix(ts + 8 * 3600);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}")
}

/// 解析 UTC ISO-8601 字符串（如 `2026-12-29T08:00:00Z`）为 Unix 秒时间戳。
pub fn parse_iso8601_utc_secs(ts: &str) -> Option<i64> {
    let raw = ts.strip_suffix('Z')?;
    let base = match raw.split_once('.') {
        Some((s, f)) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => s,
        Some(_) => return None,
        None => raw,
    };
    if base.len() != 19
        || !base
            .bytes()
            .zip(b"0000-00-00T00:00:00")
            .all(|(b, &m)| if m == b'0' { b.is_ascii_digit() } else { b == m })
    {
        return None;
    }
    let y: i64 = base[..4].parse().ok()?;
    let m: u32 = base[5..7].parse().ok()?;
    let d: u32 = base[8..10].parse().ok()?;
    let h: u32 = base[11..13].parse().ok()?;
    let min: u32 = base[14..16].parse().ok()?;
    let sec: u32 = base[17..].parse().ok()?;
    if d == 0 || !(1..=12).contains(&m) {
        return None;
    }
    let local = unix_from_local(y, m, d, h, min) + i64::from(sec);
    let (yy, mm, dd, hh, mi, ss, _) = local_parts(local);
    ((yy, mm, dd, hh, mi, ss) == (y, m, d, h, min, sec)).then_some(local + 8 * 3600)
}

fn civil_from_unix(ts: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400) as u32;
    let hh = secs / 3600;
    let mm = (secs % 3600) / 60;
    let ss = secs % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m, d, hh, mm, ss)
}
