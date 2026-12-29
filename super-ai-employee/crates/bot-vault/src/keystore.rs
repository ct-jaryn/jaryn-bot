use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

/// 加载或首次生成 32 字节本地主密钥（环境变量 `BZ_EMP_VAULT_KEY` 优先，其次 `<root>/vault.key`）。
pub fn load_or_create_master_key(root: &Path) -> Result<[u8; 32]> {
    if let Ok(hex_key) = std::env::var("BZ_EMP_VAULT_KEY") {
        let trimmed = hex_key.trim();
        if !trimmed.is_empty() {
            return decode_hex_32(trimmed, "BZ_EMP_VAULT_KEY");
        }
    }

    let key_path = root.join("vault.key");
    if key_path.exists() {
        let text = fs::read_to_string(&key_path).context("读取 vault.key 失败")?;
        return decode_hex_32(text.trim(), "vault.key");
    }

    fs::create_dir_all(root)?;
    let key = generate_entropy_32();
    fs::write(&key_path, hex::encode(key))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
    }
    Ok(key)
}

fn decode_hex_32(s: &str, label: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(s).with_context(|| format!("{label} 必须是 64 位十六进制"))?;
    ensure!(bytes.len() == 32, "{label} 长度必须为 32 字节");
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Ok(key)
}

#[cfg(target_os = "windows")]
fn fill_windows_csprng(buf: &mut [u8]) -> bool {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut std::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        ) == 0
    }
}

pub fn generate_entropy_32() -> [u8; 32] {
    #[cfg(target_os = "windows")]
    {
        let mut buf = [0u8; 32];
        if fill_windows_csprng(&mut buf) {
            return buf;
        }
    }
    #[cfg(unix)]
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        let mut buf = [0u8; 32];
        if f.read_exact(&mut buf).is_ok() {
            return buf;
        }
    }
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let mut hasher = Sha256::new();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    hasher.update(format!("{:p}", &COUNTER).as_bytes());
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest[..32]);
    out
}

pub fn generate_nonce_12() -> [u8; 12] {
    let raw = generate_entropy_32();
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&raw[..12]);
    nonce
}
