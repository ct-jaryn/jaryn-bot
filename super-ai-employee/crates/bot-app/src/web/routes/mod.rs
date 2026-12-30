pub mod brain;
pub mod desktop;
pub mod governance;
pub mod input;
pub mod system;
pub mod tasks;

use anyhow::{bail, Result};
use bot_runtime::{build_default_pipeline, Runtime, ToolPipeline};
use serde_json::Value;
use std::path::Path;

/// 使用共享 `Runtime` 与 `ToolPipeline` 分发 JSON API 请求（避免每请求重建 Store/Driver/Pipeline）。
pub fn dispatch_api_with(
    rt: &Runtime,
    pipe: &ToolPipeline,
    method: &str,
    route: &str,
    body: &Value,
) -> Result<Value> {
    if route.starts_with("/api/brain") {
        return brain::handle(rt, method, route, body);
    }
    if route.starts_with("/api/input") {
        return input::handle(rt, method, route, body);
    }
    if route.starts_with("/api/tasks") {
        return tasks::handle(rt, method, route, body);
    }
    if route.starts_with("/api/approvals")
        || route.starts_with("/api/takeovers")
        || route.starts_with("/api/policies")
    {
        return governance::handle(rt, method, route, body);
    }
    if route.starts_with("/api/desktop") {
        return desktop::handle(rt, pipe, method, route, body);
    }
    if let Some(res) = system::try_handle(rt, method, route, body)? {
        return Ok(res);
    }
    bail!("未知接口：{method} {route}")
}

/// 便捷单次调用入口（兼容外部直接按数据目录调用的场景）。
pub fn dispatch_api(root: &Path, method: &str, route: &str, body: &Value) -> Result<Value> {
    let rt = Runtime::open(root)?;
    let pipe = build_default_pipeline();
    dispatch_api_with(&rt, &pipe, method, route, body)
}

pub fn extract_query_param(url: &str, key: &str) -> Option<String> {
    let (_, qs) = url.split_once('?')?;
    for pair in qs.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(val) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(val);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
