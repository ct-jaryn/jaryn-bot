use std::path::PathBuf;

/// 查找本机已安装的正式 Chrome / Edge 可执行文件（含 Windows `%LOCALAPPDATA%` 与注册表 App Paths 兜底）。
pub fn detect_browser_binary() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("BZ_EMP_BROWSER_BIN") {
        let p = PathBuf::from(custom.trim());
        if p.exists() {
            return Some(p);
        }
    }
    let mut candidates: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
    ];
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(local_app);
        candidates.push(base.join(r"Google\Chrome\Application\chrome.exe"));
        candidates.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
    }
    #[cfg(target_os = "windows")]
    for exe in ["msedge.exe", "chrome.exe"] {
        if let Some(p) = query_windows_app_path(exe) {
            candidates.push(p);
        }
    }
    for unix_path in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ] {
        candidates.push(PathBuf::from(unix_path));
    }
    candidates.into_iter().find(|p| p.exists())
}

/// 通过 Windows 注册表 `App Paths` 探测非标准盘符（如 D:\Chrome）安装的正式浏览器。
#[cfg(target_os = "windows")]
fn query_windows_app_path(exe_name: &str) -> Option<PathBuf> {
    let keys = [
        format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"),
        format!(r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"),
    ];
    for key in keys {
        let out = std::process::Command::new("reg")
            .args(["query", &key, "/ve"])
            .output()
            .ok()?;
        if !out.status.success() {
            continue;
        }
        let txt = String::from_utf8_lossy(&out.stdout);
        for line in txt.lines() {
            if let Some(pos) = line.find("REG_SZ") {
                let raw = line[pos + 6..].trim().trim_matches('"');
                if !raw.is_empty() {
                    let p = PathBuf::from(raw);
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}
