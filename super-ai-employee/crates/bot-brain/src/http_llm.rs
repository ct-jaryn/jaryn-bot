use crate::config::LlmProfile;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{thread, time::Duration};

#[derive(Clone, Debug)]
pub struct ToolCallReq {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Clone, Debug)]
pub struct LlmResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCallReq>,
    pub raw_assistant_message: Value,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

/// OpenAI Chat Completions 兼容多模态同步客户端（基于 `ureq + rustls`，含指数退避重试）。
pub fn chat_completions(
    profile: &LlmProfile,
    api_key: Option<&str>,
    messages: &[Value],
    tools: &[Value],
) -> Result<LlmResponse> {
    let base = profile.base_url.trim().trim_end_matches('/');
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    };
    let mut body = json!({
        "model": profile.model,
        "messages": messages,
        "temperature": profile.temperature,
        "max_tokens": profile.max_tokens
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools.to_vec());
        body["tool_choice"] = json!("auto");
    }

    let max_attempts = profile.max_retries.clamp(1, 5);
    let mut last_err = String::new();
    for attempt in 1..=max_attempts {
        match send_once(&url, api_key, &body, profile.timeout_secs) {
            Ok(resp) => return parse_response(&resp),
            Err((retryable, msg)) => {
                last_err = msg;
                if !retryable || attempt == max_attempts {
                    break;
                }
                let backoff_ms = 500u64 * (1u64 << (attempt - 1));
                thread::sleep(Duration::from_millis(backoff_ms.min(8_000)));
            }
        }
    }
    bail!("LLM 接口调用失败（{}）：{last_err}", profile.model)
}

fn send_once(
    url: &str,
    api_key: Option<&str>,
    body: &Value,
    timeout_secs: u64,
) -> std::result::Result<Value, (bool, String)> {
    let mut req = ureq::post(url)
        .timeout(Duration::from_secs(timeout_secs.clamp(5, 300)))
        .set("Content-Type", "application/json");
    if let Some(k) = api_key.filter(|s| !s.trim().is_empty()) {
        req = req.set("Authorization", &format!("Bearer {}", k.trim()));
    }
    match req.send_json(body.clone()) {
        Ok(resp) => resp
            .into_json::<Value>()
            .map_err(|e| (false, format!("解析响应 JSON 失败：{e}"))),
        Err(ureq::Error::Status(code, resp)) => {
            let txt = resp.into_string().unwrap_or_default();
            let retryable = code == 429 || code >= 500;
            Err((retryable, format!("HTTP {code}: {}", txt.chars().take(320).collect::<String>())))
        }
        Err(ureq::Error::Transport(t)) => Err((true, format!("网络传输异常：{t}"))),
    }
}

fn parse_response(v: &Value) -> Result<LlmResponse> {
    let msg = v["choices"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("message"))
        .context("LLM 响应缺少 choices[0].message")?;
    let content = extract_text_content(msg.get("content"));
    let mut tool_calls = Vec::new();
    if let Some(arr) = msg["tool_calls"].as_array() {
        for tc in arr {
            let id = tc["id"].as_str().unwrap_or("call_0").to_string();
            let name = tc["function"]["name"].as_str().unwrap_or("").to_string();
            let raw_args = tc["function"]["arguments"].as_str().unwrap_or("{}");
            let arguments = serde_json::from_str::<Value>(raw_args).unwrap_or_else(|_| json!({}));
            if !name.is_empty() {
                tool_calls.push(ToolCallReq { id, name, arguments });
            }
        }
    }
    let prompt_tokens = v["usage"]["prompt_tokens"].as_u64().unwrap_or(0);
    let completion_tokens = v["usage"]["completion_tokens"].as_u64().unwrap_or(0);
    Ok(LlmResponse {
        content,
        tool_calls,
        raw_assistant_message: msg.clone(),
        prompt_tokens,
        completion_tokens,
    })
}

fn extract_text_content(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// 粗略估算美元消耗（便于日预算软封顶保护；具体费率可后续按模型覆写）。
pub fn estimate_cost_usd(prompt_tokens: u64, completion_tokens: u64) -> f64 {
    (prompt_tokens as f64) * 0.000_000_5 + (completion_tokens as f64) * 0.000_001_5
}
