use std::path::PathBuf;

/// 跨平台探测本机百智办公 `monkeyai-mcp` 连接器可执行路径。
pub fn default_bin() -> String {
    for env_key in ["BZ_EMP_MONKEYAI_MCP", "RSI_MONKEYAI_MCP"] {
        if let Ok(v) = std::env::var(env_key) {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
    }
    #[cfg(target_os = "windows")]
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let cand = PathBuf::from(profile).join(".local\\bin\\monkeyai-mcp.exe");
        if cand.exists() {
            return cand.to_string_lossy().to_string();
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let cand = PathBuf::from(home).join(".local/bin/monkeyai-mcp");
        if cand.exists() {
            return cand.to_string_lossy().to_string();
        }
    }
    #[cfg(target_os = "windows")]
    {
        "monkeyai-mcp.exe".to_string()
    }
    #[cfg(not(target_os = "windows"))]
    {
        "monkeyai-mcp".to_string()
    }
}
