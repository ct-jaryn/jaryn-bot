use bot_core::truncate_utf8_bytes;
use serde_json::{json, Value};

/// 工作记忆滚动压缩器：将早期多步观测折叠为 `user`/`assistant` 延续摘要（绝不塞入 `system` 防被过滤）。
pub fn compact_messages_if_needed(messages: &mut Vec<Value>, keep_recent: usize) -> bool {
    let keep = keep_recent.max(4);
    // 保留 messages[0] (system) 与 messages[1] (初始目标 user prompt)
    if messages.len() <= 2 + keep + 4 {
        return false;
    }
    let split_at = messages.len().saturating_sub(keep);
    if split_at <= 2 {
        return false;
    }
    let mut summary_lines = Vec::new();
    for msg in &messages[2..split_at] {
        let role = msg["role"].as_str().unwrap_or("unknown");
        let text = summarize_one_message(role, msg);
        if !text.is_empty() {
            summary_lines.push(text);
        }
    }
    let joined = summary_lines.join("\n");
    let (clipped, _) = truncate_utf8_bytes(&joined, 3_600);
    let mut compacted = Vec::with_capacity(keep + 4);
    compacted.push(messages[0].clone());
    compacted.push(messages[1].clone());
    compacted.push(json!({
        "role": "user",
        "content": format!("【早期执行轨迹压缩摘要（共折叠 {} 条消息）】\n{clipped}", split_at - 2)
    }));
    compacted.push(json!({
        "role": "assistant",
        "content": "已吸收前期执行进展摘要，将继续围绕当前目标与最新状态推进下一步。"
    }));
    compacted.extend_from_slice(&messages[split_at..]);
    *messages = compacted;
    true
}

fn summarize_one_message(role: &str, msg: &Value) -> String {
    if role == "tool" {
        let name = msg["name"].as_str().unwrap_or("tool");
        let content = msg["content"].as_str().unwrap_or("");
        let (clip, _) = truncate_utf8_bytes(content, 160);
        return format!("- [tool:{name}] {clip}");
    }
    if role == "assistant" {
        if let Some(calls) = msg["tool_calls"].as_array().filter(|a| !a.is_empty()) {
            let names: Vec<&str> = calls
                .iter()
                .filter_map(|c| c["function"]["name"].as_str())
                .collect();
            return format!("- [assistant调用] {}", names.join(", "));
        }
    }
    let content = match msg.get("content") {
        Some(Value::String(s)) => s.as_str(),
        Some(Value::Array(_)) => "[多模态视觉帧观测]",
        _ => "",
    };
    if content.trim().is_empty() {
        return String::new();
    }
    let (clip, _) = truncate_utf8_bytes(content.trim(), 160);
    format!("- [{role}] {clip}")
}
