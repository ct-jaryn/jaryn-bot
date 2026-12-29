use crate::{actions::validate_nav_url, detect::detect_browser_binary};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

pub const DEFAULT_CDP_PORT: u16 = 9222;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BrowserTab {
    pub id: String,
    pub title: String,
    pub url: String,
    pub ws_url: String,
}

pub fn probe_cdp_version(port: u16) -> Result<Value> {
    let url = format!("http://127.0.0.1:{port}/json/version");
    let resp = ureq::get(&url)
        .timeout(Duration::from_secs(3))
        .call()
        .with_context(|| format!("无法连接本地浏览器 CDP 端点 {url}"))?;
    resp.into_json().context("解析 CDP /json/version JSON 失败")
}

pub fn ensure_browser_session(root: &Path, port: u16) -> Result<Value> {
    if let Ok(ver) = probe_cdp_version(port) {
        let tabs = list_tabs(port).unwrap_or_default();
        return Ok(json!({
            "running": true,
            "spawned": false,
            "port": port,
            "browser": ver["Browser"].as_str().unwrap_or("unknown"),
            "tabs": tabs
        }));
    }
    let bin = detect_browser_binary()
        .context("未检测到本机 Chrome/Edge，请安装或通过 BZ_EMP_BROWSER_BIN 指定路径")?;
    let profile_dir = root.join("browser-profile");
    fs::create_dir_all(&profile_dir)?;
    let _child = Command::new(&bin)
        .arg(format!("--remote-debugging-port={port}"))
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("启动正式桌面浏览器失败：{}", bin.display()))?;

    for _ in 0..20 {
        thread::sleep(Duration::from_millis(250));
        if let Ok(ver) = probe_cdp_version(port) {
            return Ok(json!({
                "running": true,
                "spawned": true,
                "port": port,
                "binary": bin.display().to_string(),
                "browser": ver["Browser"].as_str().unwrap_or("unknown"),
                "tabs": list_tabs(port).unwrap_or_default()
            }));
        }
    }
    bail!("已拉起浏览器但端口 {port} 在 5s 内未就绪，请检查端口占用")
}

pub fn list_tabs(port: u16) -> Result<Vec<BrowserTab>> {
    let url = format!("http://127.0.0.1:{port}/json/list");
    let resp = ureq::get(&url)
        .timeout(Duration::from_secs(3))
        .call()
        .with_context(|| format!("拉取浏览器标签页失败：{url}"))?;
    let arr: Vec<Value> = resp.into_json().context("解析 /json/list JSON 失败")?;
    let mut tabs = Vec::new();
    for item in arr {
        if item["type"].as_str() != Some("page") {
            continue;
        }
        let ws = item["webSocketDebuggerUrl"].as_str().unwrap_or("");
        if ws.is_empty() {
            continue;
        }
        tabs.push(BrowserTab {
            id: item["id"].as_str().unwrap_or("").to_string(),
            title: item["title"].as_str().unwrap_or("").to_string(),
            url: item["url"].as_str().unwrap_or("").to_string(),
            ws_url: ws.to_string(),
        });
    }
    Ok(tabs)
}

pub fn new_tab(port: u16, url: Option<&str>) -> Result<Value> {
    let target = match url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(u) => {
            validate_nav_url(u)?;
            format!("http://127.0.0.1:{port}/json/new?{}", encode_query_url(u))
        }
        None => format!("http://127.0.0.1:{port}/json/new"),
    };
    let resp = match ureq::put(&target).timeout(Duration::from_secs(5)).call() {
        Ok(r) => r,
        Err(_) => ureq::get(&target)
            .timeout(Duration::from_secs(5))
            .call()
            .with_context(|| format!("新建浏览器标签页失败：{target}"))?,
    };
    resp.into_json().context("解析新建标签响应失败")
}

fn encode_query_url(u: &str) -> String {
    let mut out = String::with_capacity(u.len());
    for b in u.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b':' | b'/' | b'?' | b'=' | b'&' | b'#') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn close_tab(port: u16, tab_id: &str) -> Result<String> {
    let url = format!("http://127.0.0.1:{port}/json/close/{tab_id}");
    let resp = ureq::get(&url)
        .timeout(Duration::from_secs(5))
        .call()
        .with_context(|| format!("关闭标签页失败：{tab_id}"))?;
    Ok(resp.into_string().unwrap_or_else(|_| "closed".to_string()))
}
