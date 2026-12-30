use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const DPAPI_PREFIX: &str = "dpapi:";

/// 加载或首次生成 32 字节本地主密钥：
/// - 环境变量 `BZ_EMP_VAULT_KEY` 优先；
/// - Windows 下 `<root>/vault.key` 自动使用当前用户态 DPAPI (`crypt32.dll`) 加密保护，且兼容透明迁移旧版明文 hex；
/// - Unix 下采用 0o600 权限文件保护。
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
        let trimmed = text.trim();
        #[cfg(target_os = "windows")]
        if let Some(enc_hex) = trimmed.strip_prefix(DPAPI_PREFIX) {
            let cipher = hex::decode(enc_hex).context("解析 DPAPI vault.key 失败")?;
            let plain = dpapi_unprotect(&cipher)?;
            ensure!(plain.len() == 32, "DPAPI 解密后的 vault.key 长度异常");
            let mut key = [0u8; 32];
            key.copy_from_slice(&plain);
            return Ok(key);
        }
        let key = decode_hex_32(trimmed, "vault.key")?;
        #[cfg(target_os = "windows")]
        if let Ok(enc) = dpapi_protect(&key) {
            let _ = fs::write(&key_path, format!("{DPAPI_PREFIX}{}", hex::encode(enc)));
        }
        return Ok(key);
    }

    fs::create_dir_all(root)?;
    let key = generate_entropy_32();
    persist_master_key(&key_path, &key)?;
    Ok(key)
}

fn persist_master_key(key_path: &Path, key: &[u8; 32]) -> Result<()> {
    #[cfg(target_os = "windows")]
    if let Ok(enc) = dpapi_protect(key) {
        fs::write(key_path, format!("{DPAPI_PREFIX}{}", hex::encode(enc)))?;
        return Ok(());
    }
    let _ = DPAPI_PREFIX;
    fs::write(key_path, hex::encode(key))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(key_path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn decode_hex_32(s: &str, label: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(s).with_context(|| format!("{label} 必须是 64 位十六进制"))?;
    ensure!(bytes.len() == 32, "{label} 长度必须为 32 字节");
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Ok(key)
}

#[cfg(target_os = "windows")]
fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>> {
    use crate::win32_ffi::{CryptProtectData, DataBlob, LocalFree};
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;
    let in_blob = DataBlob { cb_data: plain.len() as u32, pb_data: plain.as_ptr() as *mut u8 };
    let mut out_blob = DataBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    ensure!(ok != 0 && !out_blob.pb_data.is_null(), "Windows DPAPI CryptProtectData 失败");
    let out = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec() };
    unsafe { LocalFree(out_blob.pb_data.cast::<std::ffi::c_void>()) };
    Ok(out)
}

#[cfg(target_os = "windows")]
fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
    use crate::win32_ffi::{CryptUnprotectData, DataBlob, LocalFree};
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;
    let in_blob = DataBlob { cb_data: cipher.len() as u32, pb_data: cipher.as_ptr() as *mut u8 };
    let mut out_blob = DataBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    ensure!(ok != 0 && !out_blob.pb_data.is_null(), "Windows DPAPI CryptUnprotectData 失败");
    let out = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec() };
    unsafe { LocalFree(out_blob.pb_data.cast::<std::ffi::c_void>()) };
    Ok(out)
}

#[cfg(target_os = "windows")]
fn fill_windows_csprng(buf: &mut [u8]) -> bool {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    unsafe {
        crate::win32_ffi::BCryptGenRandom(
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
