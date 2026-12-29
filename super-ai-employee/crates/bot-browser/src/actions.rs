use crate::{
    cdp::cdp_call,
    dom_scripts::{
        check_selector_exists_js, click_selector_js, scroll_page_js, type_selector_js, READ_DOM_JS,
    },
    session::{list_tabs, BrowserTab},
};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use bot_core::{now, wrap_untrusted};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

pub fn pick_tab(port: u16, tab_id: Option<&str>) -> Result<BrowserTab> {
    let tabs = list_tabs(port)?;
    if let Some(tid) = tab_id.filter(|s| !s.trim().is_empty()) {
        tabs.into_iter()
            .find(|t| t.id == tid)
            .with_context(|| format!("未找到指定标签页：{tid}"))
    } else {
        tabs.into_iter().next().context("当前浏览器没有可用页面标签")
    }
}

/// 校验导航 URL 协议白名单（彻底阻断 `file://`、`javascript:` 与控制字符越权跳转）。
pub fn validate_nav_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    ensure!(
        !trimmed.is_empty() && !trimmed.chars().any(char::is_control),
        "URL 不能为空且禁止包含控制字符"
    );
    let lower = trimmed.to_ascii_lowercase();
    ensure!(
        lower.starts_with("http://") || lower.starts_with("https://") || lower == "about:blank",
        "仅允许导航到 http(s):// 或 about:blank，拒绝非法协议：{trimmed}"
    );
    Ok(())
}

/// 执行结构化浏览器动作（全部读回内容经 `<untrusted_screen_data>` 包装防提示注入）。
pub fn execute_browser_action(
    root: &Path,
    port: u16,
    tab_id: Option<&str>,
    action: &str,
    args: &Value,
) -> Result<Value> {
    let tab = pick_tab(port, tab_id)?;
    match action {
        "navigate" => do_navigate(&tab, args),
        "read_dom" | "extract" => do_read_dom(&tab),
        "ax_tree" => do_ax_tree(&tab),
        "click" => do_click(&tab, args),
        "type" => do_type(&tab, args),
        "scroll" => do_scroll(&tab, args),
        "wait_for" => do_wait_for(&tab, args),
        "screenshot" => do_screenshot(root, &tab),
        other => bail!("不支持的浏览器操作：{other}"),
    }
}

fn eval_js(tab: &BrowserTab, expr: &str) -> Result<Value> {
    cdp_call(
        &tab.ws_url,
        "Runtime.evaluate",
        json!({"expression": expr, "returnByValue": true}),
    )
}

fn do_navigate(tab: &BrowserTab, args: &Value) -> Result<Value> {
    let url = args["url"].as_str().context("navigate 必须提供 url")?;
    validate_nav_url(url)?;
    let res = cdp_call(&tab.ws_url, "Page.navigate", json!({"url": url}))?;
    Ok(json!({"tab_id": tab.id, "navigated_to": url, "frame_id": res["frameId"]}))
}

fn do_read_dom(tab: &BrowserTab) -> Result<Value> {
    let res = eval_js(tab, READ_DOM_JS)?;
    let raw = res["result"]["value"].as_str().unwrap_or("{}");
    Ok(json!({"tab_id": tab.id, "url": tab.url, "untrusted_content": wrap_untrusted(raw)}))
}

fn do_ax_tree(tab: &BrowserTab) -> Result<Value> {
    let res = cdp_call(&tab.ws_url, "Accessibility.getFullAXTree", json!({"depth": 4}))?;
    let clipped: String = serde_json::to_string(&res)?.chars().take(12_000).collect();
    Ok(json!({"tab_id": tab.id, "url": tab.url, "untrusted_ax_tree": wrap_untrusted(&clipped)}))
}

fn do_click(tab: &BrowserTab, args: &Value) -> Result<Value> {
    let selector = args["selector"].as_str().context("click 必须提供 CSS selector")?;
    let res = eval_js(tab, &click_selector_js(selector)?)?;
    let parsed: Value = serde_json::from_str(res["result"]["value"].as_str().unwrap_or("{}"))
        .unwrap_or_else(|_| json!({"ok": false}));
    Ok(json!({"tab_id": tab.id, "selector": selector, "result": parsed}))
}

fn do_type(tab: &BrowserTab, args: &Value) -> Result<Value> {
    let selector = args["selector"].as_str().context("type 必须提供 CSS selector")?;
    let text = args["text"].as_str().unwrap_or("");
    let res = eval_js(tab, &type_selector_js(selector, text)?)?;
    let parsed: Value = serde_json::from_str(res["result"]["value"].as_str().unwrap_or("{}"))
        .unwrap_or_else(|_| json!({"ok": false}));
    Ok(json!({"tab_id": tab.id, "selector": selector, "result": parsed}))
}

fn do_scroll(tab: &BrowserTab, args: &Value) -> Result<Value> {
    let delta = args["delta_y"].as_i64().unwrap_or(600) as i32;
    let res = eval_js(tab, &scroll_page_js(delta))?;
    let parsed: Value = serde_json::from_str(res["result"]["value"].as_str().unwrap_or("{}"))
        .unwrap_or_else(|_| json!({"ok": false}));
    Ok(json!({"tab_id": tab.id, "delta_y": delta, "result": parsed}))
}

fn do_wait_for(tab: &BrowserTab, args: &Value) -> Result<Value> {
    let selector = args["selector"].as_str().context("wait_for 必须提供 CSS selector")?;
    let timeout_ms = args["timeout_ms"].as_u64().unwrap_or(5000).clamp(200, 30_000);
    let expr = check_selector_exists_js(selector)?;
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while Instant::now() < deadline {
        if eval_js(tab, &expr)?["result"]["value"].as_bool() == Some(true) {
            return Ok(json!({"tab_id": tab.id, "selector": selector, "found": true}));
        }
        thread::sleep(Duration::from_millis(200));
    }
    Ok(json!({"tab_id": tab.id, "selector": selector, "found": false, "timed_out": true}))
}

fn do_screenshot(root: &Path, tab: &BrowserTab) -> Result<Value> {
    let res = cdp_call(&tab.ws_url, "Page.captureScreenshot", json!({"format": "png"}))?;
    let bytes = B64
        .decode(res["data"].as_str().context("CDP 未返回截图数据")?)
        .context("解码截图 base64 失败")?;
    let file = root.join("screenshots").join(format!("browser_{}.png", now()));
    fs::write(&file, bytes)?;
    Ok(json!({"tab_id": tab.id, "url": tab.url, "screenshot_path": file.display().to_string()}))
}
