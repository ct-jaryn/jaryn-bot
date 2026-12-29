use crate::{
    cipher::{decrypt_b64, encrypt_b64, EphemeralSecret},
    domain_guard::scope_authorized,
    keystore::load_or_create_master_key,
};
use anyhow::{bail, ensure, Result};
use std::path::Path;

pub struct SealedSecret {
    pub alias: String,
    pub kind: String,
    pub ciphertext_b64: String,
    pub nonce_b64: String,
}

/// 校验凭据命名与合规红线（严禁存储银行卡 CVV），并返回 AES-256-GCM 密文封装。
pub fn seal_secret(
    root: &Path,
    alias: &str,
    kind: &str,
    plaintext: &str,
) -> Result<SealedSecret> {
    let alias = alias.trim();
    ensure!(
        !alias.is_empty() && alias.len() <= 80,
        "凭据 alias 不能为空且不超过 80 字符"
    );
    ensure!(
        alias
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')),
        "凭据 alias 仅允许字母、数字、下划线、横杠与点"
    );
    ensure!(!plaintext.is_empty(), "凭据内容不能为空");
    let kind_lower = kind.trim().to_ascii_lowercase();
    if matches!(
        kind_lower.as_str(),
        "cvv" | "cvc" | "card_cvv" | "payment_cvv"
    ) || alias.to_ascii_lowercase().contains("cvv")
    {
        bail!("宪法 Tier 3 资金红线：Vault 严禁存储银行卡 CVV / 安全码");
    }

    let key = load_or_create_master_key(root)?;
    let (ciphertext_b64, nonce_b64) = encrypt_b64(&key, plaintext)?;
    Ok(SealedSecret {
        alias: alias.to_string(),
        kind: if kind_lower.is_empty() {
            "password".to_string()
        } else {
            kind_lower
        },
        ciphertext_b64,
        nonce_b64,
    })
}

pub struct UnsealRequest<'a> {
    pub alias: &'a str,
    pub allowed_domains: &'a [String],
    pub allowed_apps: &'a [String],
    pub ciphertext_b64: &'a str,
    pub nonce_b64: &'a str,
}

/// 仅在通过域名/应用白名单严格核验后，瞬时解封凭据供盲填驱动使用。
pub fn unseal_for_target(
    root: &Path,
    req: &UnsealRequest<'_>,
    current_url: Option<&str>,
    current_app: Option<&str>,
) -> Result<EphemeralSecret> {
    if !scope_authorized(req.allowed_domains, req.allowed_apps, current_url, current_app) {
        bail!(
            "Vault 盲填安全拦截：目标（url={}, app={}）不在凭据 '{}' 的允许白名单内",
            current_url.unwrap_or("-"),
            current_app.unwrap_or("-"),
            req.alias
        );
    }
    let key = load_or_create_master_key(root)?;
    decrypt_b64(&key, req.ciphertext_b64, req.nonce_b64)
}
