use anyhow::Result;
use bot_brain::{encode_screenshot_base64, load_brain_config};
use bot_runtime::{build_default_pipeline, Runtime, ToolPipeline};
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Write},
    path::Path,
};

/// 薄 JSON-RPC 2.0 stdio 协议壳：所有工具定义、门禁与执行均委托 `bot_runtime::ToolPipeline`。
pub fn serve_stdio(rt: &Runtime) -> Result<()> {
    let pipe = build_default_pipeline();
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if req.get("id").is_none() {
            continue;
        }
        let resp = handle_rpc_request(rt, &pipe, &req);
        writeln!(stdout, "{resp}")?;
        stdout.flush()?;
    }
    Ok(())
}

pub fn handle_rpc_request(rt: &Runtime, pipe: &ToolPipeline, req: &Value) -> Value {
    let mut resp = json!({"jsonrpc": "2.0", "id": req["id"]});
    match req["method"].as_str().unwrap_or("") {
        "initialize" => {
            let ver = req["params"]["protocolVersion"]
                .as_str()
                .filter(|v| matches!(*v, "2024-11-05" | "2025-03-26" | "2025-06-18"))
                .unwrap_or("2025-03-26");
            resp["result"] = json!({
                "protocolVersion": ver,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "baizhi-employee", "version": env!("CARGO_PKG_VERSION")}
            });
        }
        "ping" => resp["result"] = json!({}),
        "tools/list" => resp["result"] = json!({"tools": pipe.tool_definitions_json()}),
        "tools/call" => {
            let name = req["params"]["name"].as_str().unwrap_or("");
            let args = req["params"].get("arguments").cloned().unwrap_or_else(|| json!({}));
            resp["result"] = match pipe.invoke(rt, name, &args, false) {
                Ok(val) => build_tool_success_result(rt.store.root(), &val),
                Err(e) => json!({"content": [{"type": "text", "text": e.to_string()}], "isError": true}),
            };
        }
        _ => resp["error"] = json!({"code": -32601, "message": "不支持的 MCP 方法"}),
    }
    resp
}

fn build_tool_success_result(root: &Path, val: &Value) -> Value {
    let mut content = vec![json!({"type": "text", "text": val.to_string()})];
    let cfg = load_brain_config(root);
    if cfg.brain.vision.mcp_inline_image {
        if let Some(shot) = val["screenshot_path"].as_str().filter(|s| !s.trim().is_empty()) {
            if let Ok((b64, mime, _)) =
                encode_screenshot_base64(Path::new(shot), cfg.brain.vision.max_image_width)
            {
                content.push(json!({
                    "type": "image",
                    "data": b64,
                    "mimeType": mime
                }));
            }
        }
    }
    json!({"content": content, "isError": false})
}
