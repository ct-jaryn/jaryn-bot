pub mod conn;
pub mod migrations;
pub mod repo;

pub use conn::Store;

#[cfg(test)]
mod tests {
    use super::*;
    use bot_core::gen_id;
    use std::fs;

    #[test]
    fn ten_tables_skills_and_chinese_fts5_memory() {
        let dir = std::env::temp_dir().join(format!("bot_store_{}", gen_id("t")));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::init(&dir).unwrap();
        let conn = store.open().unwrap();

        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'memories_fts%' ORDER BY name")
            .unwrap();
        let tables: Vec<String> = stmt.query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(
            tables,
            vec![
                "approvals",
                "baizhi_sessions",
                "events",
                "human_takeovers",
                "memories",
                "policy_rules",
                "skills",
                "task_checkpoints",
                "tasks",
                "vault_items"
            ]
        );

        let skills = repo::sessions::list_skills_by_category(&conn, "").unwrap();
        assert_eq!(skills.len(), 3);

        repo::memory::save(
            &conn,
            "global",
            "vscode",
            "Visual Studio Code 默认通过 winget 静默安装与升级",
            "软件安装",
        )
        .unwrap();
        let hits = repo::memory::search(&conn, "静默安装", None, 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["key"], "vscode");

        let _ = fs::remove_dir_all(&dir);
    }
}
