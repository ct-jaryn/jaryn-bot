use super::memory_svc::{consolidate_idle_episodes, load_memory_config};
use anyhow::Result;
use bot_core::now;
use bot_store::{repo, Store};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Bot 2.1 全自动磁盘自维护与防膨胀 GC：
/// 1) 截屏目录 LRU + TTL 清理（严守保护 `latest.png`、未决 HITL 截图与近期检查点截图）；
/// 2) 过期已完结任务工作区清理；
/// 3) 浏览器 Profile 仅清理 Cache/Code Cache/GPUCache（绝对保留 Cookies/Local Storage 登录态）；
/// 4) SQLite `PRAGMA wal_checkpoint(TRUNCATE)` 回收 WAL 体积；
/// 5) 执行轻量 L2->L3 情景睡眠巩固。
pub fn run_disk_gc(store: &Store) -> Result<Value> {
    let cfg = load_memory_config(store.root());
    let conn = store.open()?;
    let mut protected: HashSet<PathBuf> = HashSet::new();
    protected.insert(store.root().join("screenshots").join("latest.png"));
    for p in repo::takeovers::list_protected_screenshots(&conn) {
        protected.insert(PathBuf::from(p));
    }
    for p in repo::checkpoints::list_recent_screenshots(&conn, 40) {
        protected.insert(PathBuf::from(p));
    }

    let (shots_removed, shots_bytes) = gc_screenshots(
        &store.root().join("screenshots"),
        &protected,
        cfg.gc.screenshots_max_mb * 1024 * 1024,
        cfg.gc.screenshots_ttl_days,
    );

    let ws_cutoff = now() - (cfg.gc.completed_workspace_ttl_days as i64) * 86_400;
    let stale_ids = repo::tasks::list_stale_finished_ids(&conn, ws_cutoff);
    let (ws_removed, ws_bytes) = gc_workspaces(&store.root().join("workspaces"), &stale_ids);

    let (cache_removed, cache_bytes) = gc_browser_caches(
        &store.root().join("browser_profile"),
        cfg.gc.browser_cache_max_mb * 1024 * 1024,
    );
    drop(conn);

    let _ = store.wal_checkpoint_truncate();
    let consolidated = consolidate_idle_episodes(store).unwrap_or_else(|_| json!({}));

    let report = json!({
        "ok": true,
        "screenshots_removed": shots_removed,
        "screenshots_reclaimed_bytes": shots_bytes,
        "workspaces_removed": ws_removed,
        "workspaces_reclaimed_bytes": ws_bytes,
        "browser_cache_files_removed": cache_removed,
        "browser_cache_reclaimed_bytes": cache_bytes,
        "total_reclaimed_bytes": shots_bytes + ws_bytes + cache_bytes,
        "memory_consolidation": consolidated
    });
    if let Ok(c) = store.open() {
        let _ = repo::events::append(&c, "", "maintenance", "maintenance.gc", &report);
    }
    Ok(report)
}

/// 后台空闲检查：仅当无运行中任务且无未决人工接管时执行定期 GC。
pub fn run_idle_gc_if_quiet(store: &Store) -> Option<Value> {
    let conn = store.open().ok()?;
    if repo::tasks::count_running(&conn) > 0 {
        return None;
    }
    if repo::takeovers::find_any_open(&conn).ok().flatten().is_some() {
        return None;
    }
    drop(conn);
    run_disk_gc(store).ok()
}

fn gc_screenshots(
    dir: &Path,
    protected: &HashSet<PathBuf>,
    max_bytes: u64,
    ttl_days: u64,
) -> (usize, u64) {
    let Ok(rd) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let cutoff = SystemTime::now().checked_sub(Duration::from_secs(ttl_days.max(1) * 86_400));
    let mut entries: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_file() || protected.contains(&p) {
            continue;
        }
        if let Ok(meta) = ent.metadata() {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            entries.push((p, meta.len(), mtime));
        }
    }
    entries.sort_by_key(|e| e.2); // 最老在前（LRU）
    let mut total: u64 = entries.iter().map(|e| e.1).sum();
    let mut removed = 0usize;
    let mut reclaimed = 0u64;
    for (path, size, mtime) in entries {
        let expired = cutoff.is_some_and(|c| mtime < c);
        if expired || total > max_bytes {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
                reclaimed += size;
                total = total.saturating_sub(size);
            }
        }
    }
    (removed, reclaimed)
}

fn gc_workspaces(ws_root: &Path, stale_task_ids: &[String]) -> (usize, u64) {
    let mut removed = 0usize;
    let mut reclaimed = 0u64;
    for tid in stale_task_ids {
        let p = ws_root.join(tid);
        if p.is_dir() {
            let sz = dir_size(&p);
            if fs::remove_dir_all(&p).is_ok() {
                removed += 1;
                reclaimed += sz;
            }
        }
    }
    (removed, reclaimed)
}

/// 仅扫描 Chromium 缓存子目录，严禁触碰 Cookies / Local Storage / Login Data。
fn gc_browser_caches(profile_root: &Path, max_bytes: u64) -> (usize, u64) {
    let cache_dirs = [
        profile_root.join("Default").join("Cache"),
        profile_root.join("Default").join("Code Cache"),
        profile_root.join("Default").join("GPUCache"),
        profile_root.join("ShaderCache"),
    ];
    let total_sz: u64 = cache_dirs.iter().map(|d| dir_size(d)).sum();
    if total_sz <= max_bytes {
        return (0, 0);
    }
    let mut removed = 0usize;
    let mut reclaimed = 0u64;
    for dir in &cache_dirs {
        let Ok(rd) = fs::read_dir(dir) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_file() {
                let sz = ent.metadata().map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(&p).is_ok() {
                    removed += 1;
                    reclaimed += sz;
                }
            }
        }
    }
    (removed, reclaimed)
}

fn dir_size(path: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(path) else {
        return 0;
    };
    let mut sum = 0u64;
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            sum += dir_size(&p);
        } else if let Ok(m) = ent.metadata() {
            sum += m.len();
        }
    }
    sum
}
