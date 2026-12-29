use anyhow::Result;
use bot_store::{
    repo::{
        self,
        vault::{UpsertVaultRow, VaultMetaRow},
    },
    Store,
};
use bot_vault::{seal_secret, unseal_for_target, EphemeralSecret, UnsealRequest};
use serde_json::json;

pub struct PutSecretInput<'a> {
    pub alias: &'a str,
    pub kind: &'a str,
    pub plaintext: &'a str,
    pub allowed_domains: &'a [String],
    pub allowed_apps: &'a [String],
}

pub fn put_secret(store: &Store, req: &PutSecretInput<'_>) -> Result<()> {
    let sealed = seal_secret(store.root(), req.alias, req.kind, req.plaintext)?;
    let conn = store.open()?;
    repo::vault::upsert(
        &conn,
        &UpsertVaultRow {
            alias: &sealed.alias,
            kind: &sealed.kind,
            allowed_domains: req.allowed_domains,
            allowed_apps: req.allowed_apps,
            ciphertext_b64: &sealed.ciphertext_b64,
            nonce_b64: &sealed.nonce_b64,
        },
    )?;
    let _ = repo::events::append(
        &conn,
        "",
        "human",
        "vault.put",
        &json!({
            "alias": sealed.alias,
            "kind": sealed.kind,
            "allowed_domains": req.allowed_domains,
            "allowed_apps": req.allowed_apps
        }),
    );
    Ok(())
}

pub fn list_meta(store: &Store) -> Result<Vec<VaultMetaRow>> {
    let conn = store.open()?;
    repo::vault::list_meta(&conn)
}

pub fn remove_secret(store: &Store, alias: &str) -> Result<bool> {
    let conn = store.open()?;
    let removed = repo::vault::remove(&conn, alias)?;
    if removed {
        let _ = repo::events::append(&conn, "", "human", "vault.remove", &json!({"alias": alias}));
    }
    Ok(removed)
}

pub fn resolve_for_blind_fill(
    store: &Store,
    alias: &str,
    current_url: Option<&str>,
    current_app: Option<&str>,
) -> Result<EphemeralSecret> {
    let conn = store.open()?;
    let row = repo::vault::get_cipher(&conn, alias)?;
    let req = UnsealRequest {
        alias,
        allowed_domains: &row.allowed_domains,
        allowed_apps: &row.allowed_apps,
        ciphertext_b64: &row.ciphertext_b64,
        nonce_b64: &row.nonce_b64,
    };
    match unseal_for_target(store.root(), &req, current_url, current_app) {
        Ok(secret) => {
            let _ = repo::events::append(
                &conn,
                "",
                "engine",
                "vault.blind_fill_resolved",
                &json!({
                    "alias": alias,
                    "current_url": current_url.unwrap_or(""),
                    "current_app": current_app.unwrap_or("")
                }),
            );
            Ok(secret)
        }
        Err(e) => {
            let _ = repo::events::append(
                &conn,
                "",
                "policy",
                "vault.scope_denied",
                &json!({
                    "alias": alias,
                    "current_url": current_url.unwrap_or(""),
                    "current_app": current_app.unwrap_or("")
                }),
            );
            Err(e)
        }
    }
}
