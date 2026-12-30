use bot_app::{
    cli::{self, pack_expert::pack_expert},
    mcp::stdio::handle_rpc_request,
    web::{assets::resolve_asset, authorize_request, dispatch_api_with, AuthCheckInput},
};
use bot_core::gen_id;
use bot_runtime::{build_default_pipeline, Runtime};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bot_app_e2e_{tag}_{}", gen_id("e")));
    let _ = fs::remove_dir_all(&d);
    d
}

#[test]
fn e2e_web_auth_assets_and_full_api_routes() {
    let root = temp_dir("web");

    // 0. CLI --help / --version 不应污染创建数据目录
    let help_dir = temp_dir("help_clean");
    cli::run(&["--data".into(), help_dir.display().to_string(), "--help".into()]).unwrap();
    assert!(!help_dir.exists());

    // 1. 静态模块化前端资源全部编译期嵌入，且 index.html 无内联逻辑块
    for route in [
        "/",
        "/assets/style.css",
        "/assets/api.js",
        "/assets/main.js",
        "/assets/views/tasks.js",
        "/assets/views/governance.js",
        "/assets/views/desktop.js",
        "/assets/views/vault_memory.js",
    ] {
        let (mime, bytes) = resolve_asset(route).expect(route);
        assert!(!mime.is_empty() && !bytes.is_empty());
    }

    // 2. 安全鉴权中间件：兼容 localhost/127.0.0.1 环回等价，拦截非法 Host / 跨站 Origin / 缺 CSRF / 错 Token
    let base = AuthCheckInput {
        method: "POST",
        route: "/api/tasks",
        host_hdr: "127.0.0.1:17920",
        origin_hdr: "http://127.0.0.1:17920",
        auth_hdr: "Bearer sec-tok",
        custom_hdr: "console",
        expected_host: "127.0.0.1:17920",
        api_token: Some("sec-tok"),
    };
    assert!(authorize_request(&base).is_ok());
    assert!(authorize_request(&AuthCheckInput {
        host_hdr: "localhost:17920",
        origin_hdr: "http://localhost:17920",
        ..base
    })
    .is_ok());
    assert!(authorize_request(&AuthCheckInput { host_hdr: "evil.com", ..base }).is_err());
    assert!(authorize_request(&AuthCheckInput { origin_hdr: "https://evil.com", ..base }).is_err());
    assert!(authorize_request(&AuthCheckInput { custom_hdr: "", ..base }).is_err());
    assert!(authorize_request(&AuthCheckInput { auth_hdr: "Bearer bad", ..base }).is_err());

    // 3. 共享 Runtime + ToolPipeline 分域 API 全链路验证（强制 Mock 驱动，Windows 真机安全隔离）
    let rt = Runtime::open_mock(&root).unwrap();
    let pipe = build_default_pipeline();

    let hz = dispatch_api_with(&rt, &pipe, "GET", "/healthz", &json!({})).unwrap();
    assert_eq!(hz["ok"], true);
    assert_eq!(hz["version"], "2.1.0");

    let task = dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/tasks",
        &json!({"name": "安装 7-Zip", "category": "software_install", "goal": "静默安装并核验"}),
    )
    .unwrap();
    let tid = task["id"].as_str().unwrap();
    assert_eq!(task["status"], "queued");
    assert!(resolve_asset("/assets/views/brain_input.js").is_some());
    let goals = dispatch_api_with(&rt, &pipe, "GET", &format!("/api/tasks/goals?id={tid}"), &json!({})).unwrap();
    assert_eq!(goals["nodes"].as_array().unwrap().len(), 3);
    let adv = dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/tasks/goals/advance",
        &json!({"task_id": tid, "observed": "已查得 7zip.7zip", "completed": true}),
    )
    .unwrap();
    assert_eq!(adv["active_node"]["phase_kind"], "publish");

    let paused = dispatch_api_with(&rt, &pipe, "POST", "/api/tasks/pause", &json!({"task_id": tid})).unwrap();
    assert_eq!(paused["status"], "paused");

    let resumed = dispatch_api_with(&rt, &pipe, "POST", "/api/tasks/resume", &json!({"task_id": tid, "note": "继续"})).unwrap();
    assert_eq!(resumed["status"], "queued");

    let detail = dispatch_api_with(&rt, &pipe, "GET", &format!("/api/tasks/detail?id={tid}"), &json!({})).unwrap();
    assert_eq!(detail["id"], tid);

    let wins = dispatch_api_with(&rt, &pipe, "GET", "/api/desktop/windows", &json!({})).unwrap();
    assert!(!wins["items"].as_array().unwrap().is_empty());

    let cap = dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/desktop/capture",
        &json!({"annotate_som": true, "window_query": "Edge"}),
    )
    .unwrap();
    assert_eq!(cap["ok"], true);
    assert_eq!(cap["width"], 1160);
    assert!(root.join("screenshots").join("latest.png").exists());

    dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/skills",
        &json!({"slug": "daily-ops", "name": "每日运营", "category": "account_ops", "steps": ["步骤1", "步骤2"]}),
    )
    .unwrap();
    let sks = dispatch_api_with(&rt, &pipe, "GET", "/api/skills?category=account_ops", &json!({})).unwrap();
    assert!(sks["items"].as_array().unwrap().len() >= 2);
    dispatch_api_with(&rt, &pipe, "POST", "/api/skills/delete", &json!({"slug": "daily-ops"})).unwrap();

    // 策略规则新增与删除闭环
    let pol_add = dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/policies",
        &json!({"effect": "allow", "tool_pattern": "bzemp_software_*", "target_prefix": "7zip.", "note": "测试放行"}),
    )
    .unwrap();
    let rule_id = pol_add["rule_id"].as_i64().unwrap();
    let pol_del = dispatch_api_with(&rt, &pipe, "POST", "/api/policies/delete", &json!({"rule_id": rule_id})).unwrap();
    assert_eq!(pol_del["ok"], true);

    // Vault 新增、零明文脱敏与删除闭环
    dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/vault",
        &json!({"alias": "demo", "secret": "TopSecret88", "allowed_domains": ["example.com"]}),
    )
    .unwrap();
    let vt = dispatch_api_with(&rt, &pipe, "GET", "/api/vault", &json!({})).unwrap();
    assert!(!vt.to_string().contains("TopSecret88"));
    let vt_rm = dispatch_api_with(&rt, &pipe, "POST", "/api/vault/remove", &json!({"alias": "demo"})).unwrap();
    assert_eq!(vt_rm["ok"], true);

    dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/memory",
        &json!({"key": "winget_tip", "content": "使用静默参数避免弹窗阻塞"}),
    )
    .unwrap();
    let mem = dispatch_api_with(&rt, &pipe, "GET", "/api/memory?q=%E9%9D%99%E9%BB%98", &json!({})).unwrap();
    assert_eq!(mem["items"].as_array().unwrap().len(), 1);
    let mid = mem["items"][0]["id"].as_i64().unwrap();
    let pin_res = dispatch_api_with(&rt, &pipe, "POST", "/api/memory/pin", &json!({"id": mid, "pinned": true})).unwrap();
    assert_eq!(pin_res["ok"], true);
    let eps = dispatch_api_with(&rt, &pipe, "GET", "/api/memory/episodes", &json!({})).unwrap();
    assert!(eps["items"].is_array());
    let gc_res = dispatch_api_with(&rt, &pipe, "POST", "/api/maintenance/gc", &json!({})).unwrap();
    assert_eq!(gc_res["ok"], true);
    let forget_res = dispatch_api_with(&rt, &pipe, "POST", "/api/memory/forget", &json!({"id": mid})).unwrap();
    assert_eq!(forget_res["ok"], true);

    let evs = dispatch_api_with(&rt, &pipe, "GET", "/api/events", &json!({})).unwrap();
    assert!(!evs["items"].as_array().unwrap().is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn e2e_mcp_stdio_hitl_and_pack_expert() {
    let root = temp_dir("mcp");
    let rt = Runtime::open_mock(&root).unwrap();
    let pipe = build_default_pipeline();

    // 1. initialize + tools/list
    let r_init = handle_rpc_request(
        &rt,
        &pipe,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
    );
    assert_eq!(r_init["result"]["serverInfo"]["name"], "baizhi-employee");
    assert_eq!(r_init["result"]["serverInfo"]["version"], "2.1.0");

    let r_list = handle_rpc_request(
        &rt,
        &pipe,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
    );
    assert_eq!(r_list["result"]["tools"].as_array().unwrap().len(), 18);

    // 2. MCP 发起人机验证接管 -> Human-Lock 阻断鼠标 -> Web API 解除锁定 -> 鼠标恢复
    let r_hitl = handle_rpc_request(
        &rt,
        &pipe,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "bzemp_request_human_takeover",
                "arguments": {"reason_kind": "captcha_verification", "summary": "需要真人过滑块"}
            }
        }),
    );
    let hitl_body: Value = serde_json::from_str(r_hitl["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let tk_id = hitl_body["takeover_id"].as_str().unwrap();

    let r_blocked = handle_rpc_request(
        &rt,
        &pipe,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {"name": "bzemp_mouse_action", "arguments": {"action": "click", "element_id": 2}}
        }),
    );
    let blk: Value = serde_json::from_str(r_blocked["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(blk["ok"], false);
    assert_eq!(blk["human_lock_active"], true);

    dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/takeovers/resolve",
        &json!({"takeover_id": tk_id, "human_note": "已验证完成"}),
    )
    .unwrap();

    let r_ok = handle_rpc_request(
        &rt,
        &pipe,
        &json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {"name": "bzemp_mouse_action", "arguments": {"action": "click", "element_id": 2}}
        }),
    );
    let ok_body: Value = serde_json::from_str(r_ok["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(ok_body["ok"], true);

    // 2.5 双脑配置 API + MCP 原生 image 内容块回传验证
    let brain_st = dispatch_api_with(&rt, &pipe, "GET", "/api/brain/status", &json!({})).unwrap();
    assert!(brain_st["configured_mode"].is_string());
    let cfg_res = dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/brain/config",
        &json!({"mode": "native_llm", "mcp_inline_image": true}),
    )
    .unwrap();
    assert_eq!(cfg_res["ok"], true);
    assert_eq!(cfg_res["status"]["configured_mode"], "native_llm");
    assert_eq!(cfg_res["status"]["mcp_inline_image"], true);
    let r_cap = handle_rpc_request(
        &rt,
        &pipe,
        &json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {"name": "bzemp_screen_capture", "arguments": {"annotate": false}}
        }),
    );
    let cap_blocks = r_cap["result"]["content"].as_array().unwrap();
    assert_eq!(cap_blocks.len(), 2);
    assert_eq!(cap_blocks[1]["type"], "image");
    assert_eq!(cap_blocks[1]["mimeType"], "image/png");
    assert!(!cap_blocks[1]["data"].as_str().unwrap().is_empty());

    // 2.6 输入后端状态与拟人动力学档位热切换验证
    let inp_st = dispatch_api_with(&rt, &pipe, "GET", "/api/input/status", &json!({})).unwrap();
    assert!(inp_st["active_backend"]["name"].is_string());
    let inp_upd = dispatch_api_with(
        &rt,
        &pipe,
        "POST",
        "/api/input/profile",
        &json!({"profile": "careful_browse"}),
    )
    .unwrap();
    assert_eq!(inp_upd["ok"], true);
    assert_eq!(inp_upd["status"]["profile"], "careful_browse");

    // 3. pack_expert 输出完整专家包且无 Windows UNC 扩展前缀
    let exp_dir = root.join("exp");
    let packed = pack_expert(&root, Some(exp_dir.clone())).unwrap();
    assert_eq!(packed["ok"], true);
    assert!(exp_dir.join("expert.json").exists());
    let mcp_txt = fs::read_to_string(exp_dir.join("mcp.json")).unwrap();
    assert!(!mcp_txt.contains(r"\\?\"));
    assert!(exp_dir.join("agent/expert.md").exists());

    let _ = fs::remove_dir_all(&root);
}
