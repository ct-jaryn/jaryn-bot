use crate::keystore::generate_nonce_12;
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

/// 仅供底层盲填瞬时使用的受保护明文包装体；Drop 时主动清零内存。
pub struct EphemeralSecret {
    buf: Vec<u8>,
}

impl EphemeralSecret {
    pub fn as_str(&self) -> Result<&str> {
        std::str::from_utf8(&self.buf).context("Vault 解密数据非合法 UTF-8")
    }
}

impl Drop for EphemeralSecret {
    fn drop(&mut self) {
        for b in &mut self.buf {
            unsafe {
                std::ptr::write_volatile(b, 0);
            }
        }
    }
}

/// 使用 AES-256-GCM 加密明文，返回 `(ciphertext_b64, nonce_b64)`。
pub fn encrypt_b64(key: &[u8; 32], plaintext: &str) -> Result<(String, String)> {
    let cipher = Aes256Gcm::new_from_slice(key).context("初始化 AES-256-GCM 失败")?;
    let nonce_bytes = generate_nonce_12();
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_bytes())
        .map_err(|_| anyhow::anyhow!("Vault 加密失败"))?;
    Ok((B64.encode(ciphertext), B64.encode(nonce_bytes)))
}

/// 使用 AES-256-GCM 解密密文，返回 Drop 自动清零的 `EphemeralSecret`。
pub fn decrypt_b64(key: &[u8; 32], ciphertext_b64: &str, nonce_b64: &str) -> Result<EphemeralSecret> {
    let cipher = Aes256Gcm::new_from_slice(key)?;
    let ct = B64.decode(ciphertext_b64).context("Vault 密文 base64 解码失败")?;
    let nb = B64.decode(nonce_b64).context("Vault nonce base64 解码失败")?;
    ensure!(nb.len() == 12, "Vault nonce 长度异常");
    let plain = cipher
        .decrypt(Nonce::from_slice(&nb), ct.as_slice())
        .map_err(|_| anyhow::anyhow!("Vault 解密失败：主密钥不匹配或密文损坏"))?;
    Ok(EphemeralSecret { buf: plain })
}
