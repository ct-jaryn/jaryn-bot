use bot_core::{now, TaskStatus};
use bot_store::{repo, Store};
use serde_json::json;

/// 启动自愈：扫描租约过期的残留 `running` 任务，保留检查点安全回退为 `paused`。
pub fn recover_interrupted_on_boot(store: &Store) -> usize {
    let Ok(conn) = store.open() else {
        return 0;
    };
    let ts = now();
    let Ok(ids) = repo::tasks::find_expired_running(&conn, ts) else {
        return 0;
    };
    for id in &ids {
        let _ = repo::tasks::set_status(
            &conn,
            id,
            TaskStatus::Paused,
            "引擎重启自愈：已保留上次检查点，可一键续跑",
        );
        let _ = repo::events::append(
            &conn,
            id,
            "orchestrator",
            "task.boot_recovered",
            &json!({"recovered_at": ts}),
        );
    }
    ids.len()
}
