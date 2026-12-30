pub mod conn;
pub mod migrations;
pub mod repo;

pub use conn::Store;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::{episodes::NewEpisode, memory::MemoryUpsert};
    use bot_core::gen_id;
    use std::fs;

    #[test]
    fn twelve_tables_cognitive_memory_episodes_and_int8_vectors() {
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
                "episodes",
                "events",
                "goal_nodes",
                "goal_reflections",
                "human_takeovers",
                "memories",
                "memory_vectors",
                "policy_rules",
                "skills",
                "task_checkpoints",
                "tasks",
                "vault_items"
            ]
        );

        let skills = repo::sessions::list_skills_by_category(&conn, "").unwrap();
        assert_eq!(skills.len(), 3);

        // 敏感密文防注入校验
        assert!(repo::memory::save(&conn, "global", "leak", "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9", "").is_err());

        let m_id = repo::memory::save_full(
            &conn,
            &MemoryUpsert {
                scope: "global",
                mkey: "vscode",
                content: "Visual Studio Code 默认通过 winget 静默安装与升级",
                tags: "软件安装",
                entity_key: "app:vscode",
                pinned: true,
            },
        )
        .unwrap();
        repo::memory::touch_used(&conn, &[m_id]);
        let hits = repo::memory::search(&conn, "静默安装", None, 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["key"], "vscode");
        assert_eq!(hits[0]["pinned"], true);
        assert_eq!(hits[0]["use_count"], 1);

        // L2 情景记忆写入与检索
        let ep_id = repo::episodes::insert(
            &conn,
            &NewEpisode {
                task_id: "t1",
                app_or_domain: "weibo.com",
                what_seen: "微博发布编辑器已就绪",
                what_done: "保存草稿等待审批",
                outcome: "ok",
                entities: &["weibo.com".into(), "draft".into()],
                screen_dhash: "0x1234",
                thumb_path: "",
            },
        )
        .unwrap();
        let eps = repo::episodes::list_recent(&conn, Some("weibo"), "草稿", 5).unwrap();
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0]["id"], ep_id);

        // int8 标量量化向量检索 + RRF 融合
        repo::vectors::upsert(&conn, "memory", &m_id.to_string(), "test-emb", &[1.0, 0.2, 0.0, -0.3]).unwrap();
        repo::vectors::upsert(&conn, "memory", "999", "test-emb", &[-1.0, 0.0, 0.5, 0.4]).unwrap();
        let top = repo::vectors::search_top_k(&conn, "memory", &[0.95, 0.25, 0.0, -0.2], 2).unwrap();
        assert_eq!(top[0].0, m_id.to_string());
        assert!(top[0].1 > 0.9);
        let fused = repo::vectors::rrf_fuse(&[m_id.to_string(), "999".into()], &["999".into(), m_id.to_string()], 60.0);
        assert_eq!(fused.len(), 2);

        // 删除记忆同步清理 FTS5 与向量
        assert!(repo::memory::delete(&conn, m_id).unwrap());
        assert!(repo::memory::search(&conn, "静默安装", None, 5).unwrap().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
