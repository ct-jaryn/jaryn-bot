use anyhow::Result;
use bot_runtime::{build_default_pipeline, Runtime, ToolPipeline};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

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
                Ok(val) => json!({"content": [{"type": "text", "text": val.to_string()}], "isError": false}),
                Err(e) => json!({"content": [{"type": "text", "text": e.to_string()}], "isError": true}),
            };
        }
        _ => resp["error"] = json!({"code": -32601, "message": "不支持的 MCP 方法"}),
    }
    resp
}
