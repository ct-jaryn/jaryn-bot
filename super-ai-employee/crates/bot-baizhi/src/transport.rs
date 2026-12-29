use crate::codec::decode_tool_response;
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value as V};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

struct McpPipe {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Result<String>>,
    err_handle: JoinHandle<String>,
}

fn spawn_pipe(bin: &str) -> Result<McpPipe> {
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("无法启动百智办公 MCP 连接器：{bin}"))?;
    let stdin = child.stdin.take().context("无法获取 monkeyai-mcp stdin")?;
    let stdout = child.stdout.take().context("无法获取 monkeyai-mcp stdout")?;
    let stderr = child.stderr.take().context("无法获取 monkeyai-mcp stderr")?;

    let err_handle = thread::spawn(move || {
        let mut s = String::new();
        let mut r = BufReader::new(stderr);
        let mut line = String::new();
        while r.read_line(&mut line).unwrap_or(0) > 0 {
            if s.len() < 4096 {
                s.push_str(&line);
            }
            line.clear();
        }
        s
    });

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut r = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match r.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) if tx.send(Ok(line.clone())).is_err() => break,
                Ok(_) => {}
                Err(e) => {
                    let _ = tx.send(Err(anyhow::anyhow!(e)));
                    break;
                }
            }
        }
    });
    Ok(McpPipe { child, stdin, rx, err_handle })
}

fn write_msg(st: &mut ChildStdin, msg: &V) -> Result<()> {
    writeln!(st, "{msg}")?;
    st.flush()?;
    Ok(())
}

fn wait_for_id(rx: &Receiver<Result<String>>, target_id: u64, timeout_secs: u64, name: &str) -> Result<V> {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        let now_i = Instant::now();
        if now_i >= deadline {
            bail!("调用百智办公 MCP 工具 {name} 超过 {timeout_secs}s 超时");
        }
        let rem = (deadline - now_i).min(Duration::from_secs(2));
        match rx.recv_timeout(rem) {
            Ok(Ok(line)) => {
                if let Ok(v) = serde_json::from_str::<V>(line.trim()) {
                    if v.get("id").and_then(V::as_u64) == Some(target_id) {
                        return Ok(v);
                    }
                }
            }
            Ok(Err(e)) => return Err(e),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("百智办公 MCP 连接器提前关闭输出管道"),
        }
    }
}

fn shutdown_pipe(mut child: Child, err_handle: JoinHandle<String>) -> String {
    let deadline = Instant::now() + Duration::from_millis(500);
    while child.try_wait().ok().flatten().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    err_handle.join().unwrap_or_default()
}

/// 一次 MCP 会话批量调用多个百智办公工具（减少子进程启停开销）。
pub fn call_tools_batch(bin: &str, calls: &[(&str, V)], timeout_secs: u64) -> Result<Vec<V>> {
    ensure!(!calls.is_empty(), "calls 不能为空");
    let mut pipe = spawn_pipe(bin)?;
    let init_req = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26", "capabilities": {},
            "clientInfo": {"name": "baizhi-super-employee", "version": "2.0.0"}
        }
    });
    write_msg(&mut pipe.stdin, &init_req)?;
    if let Err(e) = wait_for_id(&pipe.rx, 1, 20, "initialize") {
        let err_txt = shutdown_pipe(pipe.child, pipe.err_handle);
        bail!("百智办公 MCP 握手失败：{e} ({})", err_txt.trim());
    }
    write_msg(&mut pipe.stdin, &json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}))?;

    let mut raw_outputs = Vec::with_capacity(calls.len());
    let mut call_err = None;
    for (idx, (tool_name, arguments)) in calls.iter().enumerate() {
        let req_id = (idx + 2) as u64;
        let req = json!({
            "jsonrpc": "2.0", "id": req_id, "method": "tools/call",
            "params": {"name": tool_name, "arguments": arguments}
        });
        if let Err(e) = write_msg(&mut pipe.stdin, &req) {
            call_err = Some(e);
            break;
        }
        match wait_for_id(&pipe.rx, req_id, timeout_secs.clamp(10, 7200), tool_name) {
            Ok(resp) => raw_outputs.push((tool_name.to_string(), resp)),
            Err(e) => {
                call_err = Some(e);
                break;
            }
        }
    }
    drop(pipe.stdin);
    let err_txt = shutdown_pipe(pipe.child, pipe.err_handle);
    if let Some(e) = call_err {
        return match err_txt.trim() {
            "" => Err(e),
            extra => bail!("{e} ({extra})"),
        };
    }
    raw_outputs
        .into_iter()
        .map(|(name, resp)| decode_tool_response(&name, &resp))
        .collect()
}

pub fn call_tool(bin: &str, tool_name: &str, arguments: V, timeout_secs: u64) -> Result<V> {
    let mut res = call_tools_batch(bin, &[(tool_name, arguments)], timeout_secs)?;
    res.pop().context("未收到工具返回")
}
