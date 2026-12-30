use super::{
    assets::resolve_asset,
    auth::{authorize_request, AuthCheckInput},
    routes::{dispatch_api_with, extract_query_param},
};
use anyhow::{ensure, Result};
use bot_runtime::{
    build_default_pipeline,
    orchestrator::{dispatch_svc, gc_svc, recovery, scheduler},
    Runtime, ToolPipeline,
};
use bot_store::Store;
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};
use tiny_http::{Header, Request, Response, Server};

struct ServerCtx {
    rt: Runtime,
    pipe: ToolPipeline,
    expected_host: String,
    api_token: Option<String>,
}

fn respond(req: Request, status: u16, content_type: &str, body: Vec<u8>) {
    let resp = Response::from_data(body)
        .with_status_code(status)
        .with_header(Header::from_bytes("Content-Type", content_type).unwrap())
        .with_header(
            Header::from_bytes("Content-Security-Policy", "default-src 'self'; img-src 'self' data: blob:")
                .unwrap(),
        )
        .with_header(Header::from_bytes("X-Frame-Options", "DENY").unwrap())
        .with_header(Header::from_bytes("X-Content-Type-Options", "nosniff").unwrap())
        .with_header(Header::from_bytes("Referrer-Policy", "no-referrer").unwrap())
        .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
    let _ = req.respond(resp);
}

fn respond_json(req: Request, status: u16, val: &Value) {
    respond(req, status, "application/json; charset=utf-8", val.to_string().into_bytes());
}

fn header_val(req: &Request, name: &'static str) -> String {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str().to_string())
        .unwrap_or_default()
}

fn read_json_body(req: &mut Request) -> Result<Value, (u16, String)> {
    let mut buf = Vec::new();
    req.as_reader()
        .take(1_048_577)
        .read_to_end(&mut buf)
        .map_err(|e| (400, format!("读取请求体失败：{e}")))?;
    if buf.len() > 1_048_576 {
        return Err((413, "请求体超过 1 MiB 上限".into()));
    }
    if buf.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice::<Value>(&buf).map_err(|e| (400, format!("JSON 解析失败：{e}")))
}

fn serve_screenshot(req: Request, root: &Path, route: &str) {
    let name = extract_query_param(route, "file").unwrap_or_else(|| "latest.png".into());
    let safe = !name.contains('/') && !name.contains('\\') && !name.contains("..") && name.ends_with(".png");
    let path = root.join("screenshots").join(&name);
    if safe && path.exists() {
        if let Ok(bytes) = fs::read(&path) {
            respond(req, 200, "image/png", bytes);
            return;
        }
    }
    respond_json(req, 404, &json!({"error": "尚无截屏，请先点击刷新画面"}));
}

fn handle_request(mut req: Request, ctx: &ServerCtx) {
    let route = req.url().to_string();
    let method = req.method().as_str().to_string();
    let check = AuthCheckInput {
        method: &method,
        route: &route,
        host_hdr: &header_val(&req, "Host"),
        origin_hdr: &header_val(&req, "Origin"),
        auth_hdr: &header_val(&req, "Authorization"),
        custom_hdr: &header_val(&req, "X-BZ-EMP"),
        expected_host: &ctx.expected_host,
        api_token: ctx.api_token.as_deref(),
    };
    if let Err((code, msg)) = authorize_request(&check) {
        respond_json(req, code, &json!({"error": msg}));
        return;
    }
    if method == "GET" {
        if let Some((mime, bytes)) = resolve_asset(&route) {
            respond(req, 200, mime, bytes.to_vec());
            return;
        }
        if route == "/api/desktop/screenshot" || route.starts_with("/api/desktop/screenshot?") {
            serve_screenshot(req, ctx.rt.store.root(), &route);
            return;
        }
    }
    let body = if method == "POST" {
        match read_json_body(&mut req) {
            Ok(v) => v,
            Err((code, msg)) => {
                respond_json(req, code, &json!({"error": msg}));
                return;
            }
        }
    } else {
        json!({})
    };
    match dispatch_api_with(&ctx.rt, &ctx.pipe, &method, &route, &body) {
        Ok(val) => respond_json(req, 200, &val),
        Err(e) => respond_json(req, 400, &json!({"error": e.to_string()})),
    }
}

/// 启动本地多线程 HTTP 控制台服务与后台长任务定时调度器（全进程共享单一 Runtime 与 ToolPipeline）。
pub fn serve(root: PathBuf, addr: &str) -> Result<()> {
    ensure!(!addr.trim().is_empty(), "监听地址不能为空");
    let rt = Runtime::open(&root)?;
    let recovered = recovery::recover_interrupted_on_boot(&rt.store);
    if recovered > 0 {
        eprintln!("启动自愈：已恢复 {recovered} 个上次中断的长任务至安全暂停态");
    }
    let api_token = std::env::var("BZ_EMP_API_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty());
    if !addr.starts_with("127.0.0.1:") && !addr.starts_with("localhost:") && api_token.is_none() {
        eprintln!("安全警告：服务绑定在非本机地址 {addr} 且未设置 BZ_EMP_API_TOKEN！");
    }
    let server = Server::http(addr).map_err(|e| anyhow::anyhow!("绑定 HTTP 服务 {addr} 失败：{e}"))?;
    spawn_scheduler(rt.store.clone());

    let ctx = Arc::new(ServerCtx {
        rt,
        pipe: build_default_pipeline(),
        expected_host: addr.to_string(),
        api_token,
    });
    eprintln!("百智超级 AI 员工 Bot 2.0 控制台已启动：http://{addr}");
    let inflight = Arc::new(AtomicUsize::new(0));
    for req in server.incoming_requests() {
        if inflight.load(Ordering::Relaxed) >= 32 {
            respond_json(req, 503, &json!({"error": "服务繁忙，请稍后重试"}));
            continue;
        }
        inflight.fetch_add(1, Ordering::Relaxed);
        let (shared, counter) = (ctx.clone(), inflight.clone());
        thread::spawn(move || {
            handle_request(req, &shared);
            counter.fetch_sub(1, Ordering::Relaxed);
        });
    }
    Ok(())
}

fn spawn_scheduler(store: Store) {
    thread::spawn(move || {
        let mut ticks: u64 = 0;
        loop {
            if let Some(due_id) = scheduler::find_due_task(&store) {
                let s = store.clone();
                thread::spawn(move || {
                    if let Err(e) = dispatch_svc::dispatch_task(&s, &due_id, true) {
                        eprintln!("定时任务 {due_id} 后台派发异常：{e}");
                    }
                });
            }
            ticks += 1;
            // 每约 30 分钟空闲时自动执行磁盘自维护 GC 与 L2->L3 情景巩固
            if ticks.is_multiple_of(360) {
                let _ = gc_svc::run_idle_gc_if_quiet(&store);
            }
            thread::sleep(Duration::from_secs(5));
        }
    });
}
