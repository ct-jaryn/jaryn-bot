use bot_core::{now, TaskStatus};
use bot_store::{repo, Store};
use serde_json::json;

/// 启动自愈：扫描 60s 短租约过期的残留 `running` 任务，保留检查点自动恢复为 `queued` 以便分钟级续跑。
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
            TaskStatus::Queued,
            "引擎重启自愈：短租约已过期，保留上次检查点自动恢复待续跑",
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
