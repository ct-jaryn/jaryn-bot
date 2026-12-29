use anyhow::{Context, Result};
use bot_core::now;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

/// 仅元数据行（永不含密文或明文）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultMetaRow {
    pub alias: String,
    pub kind: String,
    pub allowed_domains: Vec<String>,
    pub allowed_apps: Vec<String>,
    pub updated_at: i64,
}

/// 仅供 `bot-vault` 内部解密使用的密文行。
#[derive(Clone, Debug)]
pub struct VaultCipherRow {
    pub allowed_domains: Vec<String>,
    pub allowed_apps: Vec<String>,
    pub ciphertext_b64: String,
    pub nonce_b64: String,
}

pub struct UpsertVaultRow<'a> {
    pub alias: &'a str,
    pub kind: &'a str,
    pub allowed_domains: &'a [String],
    pub allowed_apps: &'a [String],
    pub ciphertext_b64: &'a str,
    pub nonce_b64: &'a str,
}

pub fn upsert(conn: &Connection, row: &UpsertVaultRow<'_>) -> Result<()> {
    let ts = now();
    conn.execute(
        "INSERT INTO vault_items(alias, kind, allowed_domains, allowed_apps, ciphertext_b64, nonce_b64, created_at, updated_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
         ON CONFLICT(alias) DO UPDATE SET
           kind = excluded.kind,
           allowed_domains = excluded.allowed_domains,
           allowed_apps = excluded.allowed_apps,
           ciphertext_b64 = excluded.ciphertext_b64,
           nonce_b64 = excluded.nonce_b64,
           updated_at = excluded.updated_at",
        params![
            row.alias,
            row.kind,
            serde_json::to_string(row.allowed_domains)?,
            serde_json::to_string(row.allowed_apps)?,
            row.ciphertext_b64,
            row.nonce_b64,
            ts
        ],
    )?;
    Ok(())
}

pub fn list_meta(conn: &Connection) -> Result<Vec<VaultMetaRow>> {
    let mut stmt = conn.prepare(
        "SELECT alias, kind, allowed_domains, allowed_apps, updated_at FROM vault_items ORDER BY alias ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let d: String = r.get(2)?;
            let a: String = r.get(3)?;
            Ok(VaultMetaRow {
                alias: r.get(0)?,
                kind: r.get(1)?,
                allowed_domains: serde_json::from_str(&d).unwrap_or_default(),
                allowed_apps: serde_json::from_str(&a).unwrap_or_default(),
                updated_at: r.get(4)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get_cipher(conn: &Connection, alias: &str) -> Result<VaultCipherRow> {
    conn.query_row(
        "SELECT allowed_domains, allowed_apps, ciphertext_b64, nonce_b64 FROM vault_items WHERE alias = ?",
        params![alias],
        |r| {
            let d: String = r.get(0)?;
            let a: String = r.get(1)?;
            Ok(VaultCipherRow {
                allowed_domains: serde_json::from_str(&d).unwrap_or_default(),
                allowed_apps: serde_json::from_str(&a).unwrap_or_default(),
                ciphertext_b64: r.get(2)?,
                nonce_b64: r.get(3)?,
            })
        },
    )
    .with_context(|| format!("未找到 Vault 凭据：{alias}"))
}

pub fn remove(conn: &Connection, alias: &str) -> Result<bool> {
    let n = conn.execute("DELETE FROM vault_items WHERE alias = ?", params![alias])?;
    Ok(n > 0)
}

pub fn count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM vault_items", [], |r| r.get(0))
        .unwrap_or(0)
}
