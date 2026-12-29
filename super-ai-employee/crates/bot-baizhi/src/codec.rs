use anyhow::{bail, Result};
use serde_json::{json, Value as V};

#[derive(Clone, Debug)]
pub struct DispatchResult {
    pub session_id: String,
    pub queue_id: String,
    pub text: String,
    pub receipt_fallback: bool,
    pub hit_512k_limit: bool,
}

/// 解码 MCP `tools/call` 响应，保留 512 KiB 历史截断 / HTTP 401 回执容错识别。
pub fn decode_tool_response(tool_name: &str, resp: &V) -> Result<V> {
    if let Some(err) = resp.get("error").filter(|v| !v.is_null()) {
        bail!("百智办公 MCP 协议错误：{err}");
    }
    let result = &resp["result"];
    let is_err = result["isError"].as_bool().unwrap_or(false);
    let text = result["content"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|c| c["text"].as_str())
        .unwrap_or("")
        .to_string();

    let mut merged = merge_structured_or_text(result, &text);
    if is_err {
        if let Some(fallback) = try_mark_receipt_fallback(&mut merged, &text) {
            return Ok(fallback);
        }
        bail!("百智办公工具 {tool_name} 返回错误：{text}");
    }
    Ok(merged)
}

fn merge_structured_or_text(result: &V, text: &str) -> V {
    if let Some(sc) = result.get("structuredContent").filter(|v| v.is_object()) {
        let mut m = sc.clone();
        if let Some(obj) = m.as_object_mut() {
            obj.insert("_raw_text".into(), json!(text));
            if let Some((_, body)) = text.split_once("\n\n--- output ---\n") {
                obj.insert("_output_body".into(), json!(body.trim()));
            }
        }
        return m;
    }
    serde_json::from_str::<V>(text).unwrap_or_else(|_| parse_tool_text_fallback(text))
}

fn try_mark_receipt_fallback(merged: &mut V, text: &str) -> Option<V> {
    let delivered = merged["delivered"].as_bool() == Some(true)
        || merged["delivered"].as_str() == Some("true")
        || text.contains("Native instruction delivered");
    let has_sid = merged["session_id"]
        .as_str()
        .or_else(|| merged["session"]["id"].as_str())
        .is_some_and(|s| !s.trim().is_empty() && s.trim() != "-");
    let is_512k = text.contains("exceeded 512 KiB");
    let is_receipt_issue = is_512k
        || text.contains("result could not be checked")
        || text.contains("native read HTTP")
        || text.contains("Native instruction delivered");
    if has_sid && ((delivered && is_receipt_issue) || is_512k) {
        if is_512k {
            merged["_hit_512k_limit"] = json!(true);
        }
        if let Some(obj) = merged.as_object_mut() {
            obj.insert("_receipt_fallback".into(), json!(true));
            obj.insert("_is_error".into(), json!(true));
        }
        return Some(merged.clone());
    }
    None
}

pub fn parse_tool_text_fallback(text: &str) -> V {
    let (header, body) = match text.split_once("\n\n--- output ---\n") {
        Some((h, b)) => (h, b.trim()),
        None if text.contains("exceeded 512 KiB") => (text, text.trim()),
        None => ("", text.trim()),
    };
    let mut map = serde_json::Map::new();
    for line in header.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let (k, v) = (k.trim(), v.trim());
            if !k.is_empty() && !v.is_empty() && v != "-" {
                map.insert(k.to_string(), json!(v));
            }
        }
    }
    map.insert("raw_text".into(), json!(body));
    map.insert("_output_body".into(), json!(body));
    V::Object(map)
}

pub fn extract_dispatch_result(raw: &V, fallback_queue: &str) -> DispatchResult {
    let session_id = raw["session_id"]
        .as_str()
        .or_else(|| raw["engine_session_id"].as_str())
        .or_else(|| raw["sessionId"].as_str())
        .or_else(|| raw["session"]["id"].as_str())
        .filter(|s| !s.is_empty() && *s != "-")
        .unwrap_or("")
        .to_string();
    let queue_id = raw["queue_id"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != "-")
        .unwrap_or(fallback_queue)
        .to_string();
    let text = raw["reply"]
        .as_str()
        .or_else(|| raw["_output_body"].as_str())
        .or_else(|| raw["output"].as_str())
        .or_else(|| raw["result"].as_str())
        .or_else(|| raw["message"].as_str())
        .or_else(|| raw["raw_text"].as_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| raw.to_string());
    DispatchResult {
        session_id,
        queue_id,
        text,
        receipt_fallback: raw["_receipt_fallback"].as_bool().unwrap_or(false),
        hit_512k_limit: raw["_hit_512k_limit"].as_bool().unwrap_or(false),
    }
}
