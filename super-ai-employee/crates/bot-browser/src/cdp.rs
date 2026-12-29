use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tungstenite::{connect, stream::MaybeTlsStream, Message};

/// 通过 WebSocket 向指定目标执行一次 CDP JSON-RPC 调用（带 15s TCP 读写超时保护）。
pub fn cdp_call(ws_url: &str, method: &str, params: Value) -> Result<Value> {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let req_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (mut socket, _) =
        connect(ws_url).with_context(|| format!("连接 CDP WebSocket 失败：{ws_url}"))?;

    if let MaybeTlsStream::Plain(tcp) = socket.get_ref() {
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(15)));
        let _ = tcp.set_write_timeout(Some(Duration::from_secs(15)));
    }

    let payload = json!({
        "id": req_id,
        "method": method,
        "params": params
    });
    socket
        .send(Message::Text(payload.to_string().into()))
        .context("发送 CDP 请求失败")?;

    for _ in 0..200 {
        let msg = socket.read().context("读取 CDP 响应失败")?;
        if let Message::Text(txt) = msg {
            let Ok(v) = serde_json::from_str::<Value>(&txt) else {
                continue;
            };
            if v.get("id").and_then(Value::as_u64) == Some(req_id) {
                let _ = socket.close(None);
                if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
                    bail!("CDP {method} 返回错误：{err}");
                }
                return Ok(v["result"].clone());
            }
        }
    }
    let _ = socket.close(None);
    bail!("等待 CDP {method} 响应超限")
}
