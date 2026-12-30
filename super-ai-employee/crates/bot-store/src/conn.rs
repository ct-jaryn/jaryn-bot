use crate::migrations;
use anyhow::Result;
use rusqlite::Connection;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// 统一的 SQLite WAL 持久化入口。仅 `bot-store` 持有底层连接与 SQL。
#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn init(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root)?;
        fs::create_dir_all(root.join("screenshots"))?;
        fs::create_dir_all(root.join("workspaces"))?;
        let store = Self { root };
        let conn = store.open()?;
        migrations::apply(&conn)?;
        Ok(store)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn open(&self) -> Result<Connection> {
        let conn = Connection::open(self.root.join("employee.db"))?;
        conn.busy_timeout(Duration::from_secs(8))?;
        conn.execute_batch("PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;")?;
        Ok(conn)
    }

    /// 执行 SQLite WAL 截断检查点，回收长运行后的 WAL 文件磁盘空间。
    pub fn wal_checkpoint_truncate(&self) -> Result<()> {
        let conn = self.open()?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}
