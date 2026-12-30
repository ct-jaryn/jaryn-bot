pub mod cipher;
pub mod domain_guard;
pub mod keystore;
pub mod service;
#[cfg(target_os = "windows")]
mod win32_ffi;

pub use cipher::EphemeralSecret;
pub use domain_guard::{domain_allowed, extract_host, scope_authorized};
pub use service::{seal_secret, unseal_for_target, SealedSecret, UnsealRequest};

#[cfg(test)]
mod tests {
    use super::*;
    use bot_core::gen_id;
    use std::fs;

    #[test]
    fn seal_unseal_domain_isolation_and_cvv_ban() {
        let dir = std::env::temp_dir().join(format!("bot_vault_{}", gen_id("t")));
        let _ = fs::remove_dir_all(&dir);

        assert!(seal_secret(&dir, "card_cvv", "cvv", "888").is_err());

        let sealed = seal_secret(&dir, "portal_pw", "password", "S3cr3t-9981!").unwrap();
        let req = UnsealRequest {
            alias: &sealed.alias,
            allowed_domains: &["baizhi.cloud".to_string()],
            allowed_apps: &["Edge".to_string()],
            ciphertext_b64: &sealed.ciphertext_b64,
            nonce_b64: &sealed.nonce_b64,
        };

        // 拦截仿冒钓鱼域、查询串 @ 绕过、userinfo 钓鱼与非法协议
        assert!(unseal_for_target(&dir, &req, Some("https://evil-baizhi.cloud/login"), None).is_err());
        assert!(unseal_for_target(&dir, &req, Some("https://evil.com?x=@baizhi.cloud"), None).is_err());
        assert!(unseal_for_target(&dir, &req, Some("https://baizhi.cloud@evil.com/login"), None).is_err());
        assert!(unseal_for_target(&dir, &req, Some("javascript://baizhi.cloud"), None).is_err());
        assert!(unseal_for_target(&dir, &req, Some("file:///baizhi.cloud"), None).is_err());
        // 拦截宽泛子串进程仿冒，放行规范化别名 msedge.exe -> Edge
        assert!(!scope_authorized(&[], &["code".into()], None, Some("malicious_code_stealer.exe")));
        assert!(scope_authorized(&[], &["Edge".into()], None, Some(r"C:\Program Files\msedge.exe")));
        // 放行真实子域
        let plain = unseal_for_target(&dir, &req, Some("https://app.baizhi.cloud/login"), None).unwrap();
        assert_eq!(plain.as_str().unwrap(), "S3cr3t-9981!");

        let _ = fs::remove_dir_all(&dir);
    }
}
