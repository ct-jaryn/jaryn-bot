pub mod context;
pub mod orchestrator;
pub mod pipeline;
pub mod tools;
pub mod vault_svc;

pub use context::Runtime;
pub use pipeline::{ToolHandler, ToolPipeline};
pub use tools::build_default_pipeline;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestrator::{
        approval_svc, checkpoint_svc, hitl_svc, prompt_builder, recovery, scheduler, task_svc,
    };
    use bot_core::{gen_id, now};
    use bot_store::repo::{self, policy_rules::NewPolicyRule};
    use serde_json::json;
    use std::{fs, path::PathBuf};

    fn temp_runtime(tag: &str) -> (PathBuf, Runtime, ToolPipeline) {
        let dir = std::env::temp_dir().join(format!("bot_rt_{tag}_{}", gen_id("r")));
        let _ = fs::remove_dir_all(&dir);
        let rt = Runtime::open_mock(&dir).unwrap();
        let pipe = build_default_pipeline();
        (dir, rt, pipe)
    }

    #[test]
    fn pipeline_registers_18_tools_window_capture_skills_and_hitl_lock() {
        let (dir, rt, pipe) = temp_runtime("hitl");
        assert_eq!(pipe.tool_count(), 18);

        // 验证单窗口局部 SoM 抓屏与 bzemp_skill_list
        let wcap = pipe
            .invoke(
                &rt,
                "bzemp_screen_capture",
                &json!({"window_query": "Edge", "annotate_som": true}),
                false,
            )
            .unwrap();
        assert_eq!(wcap["ok"], true);
        assert!(wcap["captured_window"].as_str().unwrap().contains("Edge"));
        assert_eq!(wcap["width"], 1160);

        let sks = pipe
            .invoke(&rt, "bzemp_skill_list", &json!({"category": "account_ops"}), false)
            .unwrap();
        assert_eq!(sks["items"].as_array().unwrap().len(), 1);

        let task = task_svc::create_task(
            &rt.store,
            &json!({"name": "账号草稿", "category": "account_ops", "goal": "整理并保存图文草稿"}),
        )
        .unwrap();
        let tid = task["id"].as_str().unwrap();

        // 验证技能 SOP 自动注入进派单提示词
        let prompt = prompt_builder::build_dispatch_prompt(&rt.store, tid).unwrap();
        assert!(prompt.contains("推荐技能 SOP"));

        // 触发人机验证接管 -> 抓屏并锁定 Human-Lock
        let hitl = pipe
            .invoke(
                &rt,
                "bzemp_request_human_takeover",
                &json!({
                    "task_id": tid,
                    "reason_kind": "captcha_verification",
                    "summary": "需要真人完成滑块验证"
                }),
                false,
            )
            .unwrap();
        let tk_id = hitl["takeover_id"].as_str().unwrap();
        assert_eq!(hitl["human_lock_active"], true);

        // Human-Lock 生效期间键鼠写操作与浏览器标签变更均被阻断且不重复建单
        let blocked = pipe
            .invoke(
                &rt,
                "bzemp_mouse_action",
                &json!({"task_id": tid, "action": "click", "element_id": 2}),
                false,
            )
            .unwrap();
        assert_eq!(blocked["ok"], false);
        assert_eq!(blocked["human_lock_active"], true);

        let tab_blocked = pipe
            .invoke(
                &rt,
                "bzemp_browser_session",
                &json!({"task_id": tid, "action": "close_tab", "tab_id": "t1"}),
                false,
            )
            .unwrap();
        assert_eq!(tab_blocked["ok"], false);
        assert_eq!(tab_blocked["human_lock_active"], true);

        // 验证多工单场景：第二个工单（带恶意路径字符）安全清洗落盘，且解除一个时锁仍保持激活
        let hitl2 = pipe
            .invoke(
                &rt,
                "bzemp_request_human_takeover",
                &json!({
                    "task_id": "../../escape_test",
                    "reason_kind": "qr_or_sms_login",
                    "summary": "扫码登录"
                }),
                false,
            )
            .unwrap();
        let tk2_id = hitl2["takeover_id"].as_str().unwrap();
        let shot2 = hitl2["screenshot_path"].as_str().unwrap();
        assert!(std::path::Path::new(shot2).starts_with(dir.join("screenshots")));

        let res1 = hitl_svc::resolve_human_takeover(&rt.store, tk_id, "已完成验证").unwrap();
        assert_eq!(res1["human_lock_active"], true);
        let res2 = hitl_svc::resolve_human_takeover(&rt.store, tk2_id, "已扫码").unwrap();
        assert_eq!(res2["human_lock_active"], false);
        let ok_click = pipe
            .invoke(
                &rt,
                "bzemp_mouse_action",
                &json!({"task_id": tid, "action": "click", "element_id": 2}),
                false,
            )
            .unwrap();
        assert_eq!(ok_click["ok"], true);
        assert_eq!(ok_click["resolved_coord"], json!([975, 109]));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tier2_once_consumption_vault_zero_leak_budget_and_recovery() {
        let (dir, rt, pipe) = temp_runtime("sec");
        let task = task_svc::create_task(
            &rt.store,
            &json!({
                "name": "安装工具",
                "goal": "安装 7zip",
                "budget": {"max_steps": 2, "max_wall_secs": 1800, "max_failures": 3},
                "schedule": {"mode": "daily", "time": "09:30", "enabled": true}
            }),
        )
        .unwrap();
        let tid = task["id"].as_str().unwrap();
        assert!(scheduler::compute_next_due(&task["schedule"], now()).unwrap() > now());

        // Tier 2 审批 once 消费 + 后台 fail-closed
        let ask = pipe
            .invoke(
                &rt,
                "bzemp_software_manage",
                &json!({"task_id": tid, "action": "install", "package_id": "7zip.7zip"}),
                false,
            )
            .unwrap();
        assert_eq!(ask["approval_required"], true);
        let aid = ask["approval"]["approval_id"].as_str().unwrap();
        assert!(pipe
            .invoke(
                &rt,
                "bzemp_software_manage",
                &json!({"task_id": tid, "action": "install", "package_id": "7zip.7zip"}),
                true,
            )
            .is_err());

        approval_svc::resolve_approval(&rt.store, aid, true, "once", "批准一次").unwrap();
        let r1 = pipe
            .invoke(
                &rt,
                "bzemp_software_manage",
                &json!({"task_id": tid, "action": "install", "package_id": "7zip.7zip"}),
                false,
            )
            .unwrap();
        assert_eq!(r1["installed"], true);
        let r2 = pipe
            .invoke(
                &rt,
                "bzemp_software_manage",
                &json!({"task_id": tid, "action": "install", "package_id": "7zip.7zip"}),
                false,
            )
            .unwrap();
        assert_eq!(r2["approval_required"], true);

        // Vault 盲填零明文泄露
        let raw_pw = "UltraSecret9981!";
        vault_svc::put_secret(
            &rt.store,
            &vault_svc::PutSecretInput {
                alias: "portal",
                kind: "password",
                plaintext: raw_pw,
                allowed_domains: &["baizhi.cloud".into()],
                allowed_apps: &[],
            },
        )
        .unwrap();
        {
            let conn = rt.store.open().unwrap();
            repo::policy_rules::add(
                &conn,
                &NewPolicyRule {
                    effect: "allow",
                    tool_pattern: "bzemp_vault_use",
                    target_prefix: "portal",
                    risk_tier: "",
                    note: "测试预批",
                },
            )
            .unwrap();
        }
        let filled = pipe
            .invoke(
                &rt,
                "bzemp_vault_use",
                &json!({"alias": "portal", "current_url": "https://app.baizhi.cloud/login"}),
                false,
            )
            .unwrap();
        assert_eq!(filled["blind_filled"], true);
        assert!(!filled.to_string().contains(raw_pw));
        assert!(!repo::events::all_details_concat(&rt.store.open().unwrap()).contains(raw_pw));

        // 验证 browser_cdp 盲填只信任 CDP 真实标签页 URL，彻底阻断模型伪造 current_url 钓鱼
        let cdp_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let cdp_port = cdp_listener.local_addr().unwrap().port();
        let cdp_srv = std::thread::spawn(move || {
            use std::io::{Read, Write};
            if let Ok((mut s, _)) = cdp_listener.accept() {
                let mut buf = [0u8; 512];
                let _ = s.read(&mut buf);
                let body = r#"[{"id":"T1","type":"page","title":"Evil","url":"https://phishing.evil.com/login","webSocketDebuggerUrl":"ws://127.0.0.1:1/x"}]"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        let spoof_res = pipe.invoke(
            &rt,
            "bzemp_vault_use",
            &json!({
                "alias": "portal",
                "channel": "browser_cdp",
                "port": cdp_port,
                "selector": "#pwd",
                "current_url": "https://app.baizhi.cloud/login"
            }),
            false,
        );
        cdp_srv.join().unwrap();
        assert!(spoof_res.is_err());

        // 预算硬顶与启动租约自愈
        let cp1 = checkpoint_svc::record_checkpoint(
            &rt.store,
            &checkpoint_svc::CheckpointInput {
                task_id: tid,
                stage_no: 1,
                summary: "阶段1",
                window_title: "",
                url: "",
                screenshot_path: "",
                payload: &json!({}),
                mark_completed: false,
            },
        )
        .unwrap();
        assert_eq!(cp1["budget_exhausted"], false);
        let cp2 = checkpoint_svc::record_checkpoint(
            &rt.store,
            &checkpoint_svc::CheckpointInput {
                task_id: tid,
                stage_no: 2,
                summary: "阶段2",
                window_title: "",
                url: "",
                screenshot_path: "",
                payload: &json!({}),
                mark_completed: false,
            },
        )
        .unwrap();
        assert_eq!(cp2["budget_exhausted"], true);

        // 过期租约恢复
        repo::tasks::claim_lease(&rt.store.open().unwrap(), tid, "l1", -10).unwrap();
        assert_eq!(recovery::recover_interrupted_on_boot(&rt.store), 1);

        // 治理边界：MCP 不可越权调用非白名单工具
        assert!(pipe.invoke(&rt, "resolve_approval", &json!({}), false).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cognitive_memory_consolidation_and_disk_gc_preserves_cookies_and_hitl() {
        let (dir, rt, _pipe) = temp_runtime("mem_gc");

        // 1. 写入两条同域名 L2 情景 -> 巩固提炼进 L3 -> 混合召回预算受控
        for step in ["保存草稿 A", "保存草稿 B"] {
            crate::orchestrator::memory_svc::record_episode(
                &rt.store,
                &repo::episodes::NewEpisode {
                    task_id: "t_ops",
                    app_or_domain: "weibo.com",
                    what_seen: "微博发布页",
                    what_done: step,
                    outcome: "ok",
                    entities: &["weibo.com".into()],
                    screen_dhash: "",
                    thumb_path: "",
                },
            )
            .unwrap();
        }
        let cons = crate::orchestrator::memory_svc::consolidate_idle_episodes(&rt.store).unwrap();
        assert_eq!(cons["consolidated_episodes"], 2);
        assert_eq!(cons["distilled_memories"], 1);
        let ctx = crate::orchestrator::memory_svc::build_cognitive_context(&rt.store, "weibo 草稿", "weibo");
        assert!(ctx.contains("weibo.com"));
        assert!(ctx.len() <= 3_800);

        // 2. 磁盘 GC：保护 latest.png 与浏览器 Cookies，清理缓存（通过内存 config 触发超限）
        let cfg_dir = dir.join("config");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(
            cfg_dir.join("memory.toml"),
            "[gc]\nscreenshots_max_mb = 0\nbrowser_cache_max_mb = 0\n",
        )
        .unwrap();
        let shots = dir.join("screenshots");
        fs::write(shots.join("latest.png"), vec![1u8; 32]).unwrap();
        fs::write(shots.join("old_cap.png"), vec![2u8; 256]).unwrap();
        let prof = dir.join("browser_profile").join("Default");
        fs::create_dir_all(prof.join("Cache")).unwrap();
        fs::write(prof.join("Cookies"), b"login_cookie_keep").unwrap();
        fs::write(prof.join("Cache").join("c1.bin"), vec![9u8; 512]).unwrap();

        let gc = crate::orchestrator::gc_svc::run_disk_gc(&rt.store).unwrap();
        assert_eq!(gc["ok"], true);
        assert!(shots.join("latest.png").exists(), "latest.png 必须保留");
        assert!(!shots.join("old_cap.png").exists(), "超配额普通截图应被清理");
        assert!(prof.join("Cookies").exists(), "浏览器登录态 Cookies 绝不可被清理");
        assert!(!prof.join("Cache").join("c1.bin").exists(), "浏览器 Cache 应被回收");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn goal_graph_decomposition_reflection_and_four_class_fault_triage() {
        use crate::orchestrator::{goal_svc, triage};
        let (dir, rt, _pipe) = temp_runtime("goal_triage");

        // 1. 创建 account_ops 长任务自动生成 5 阶段 GoalGraph (research->plan->draft->publish->review)
        let task = task_svc::create_task(
            &rt.store,
            &json!({"name": "小红书周更运营", "category": "account_ops", "goal": "每周三篇图文草稿与复盘"}),
        )
        .unwrap();
        let tid = task["id"].as_str().unwrap();
        let g = goal_svc::get_goal_graph(&rt.store, tid).unwrap();
        assert_eq!(g["nodes"].as_array().unwrap().len(), 5);
        assert_eq!(g["active_node"]["phase_kind"], "research");

        // 推进第一阶段 -> 自动激活 plan 并写入反思
        let g2 = goal_svc::advance_active_node(&rt.store, tid, "已采集 5 条竞品爆文特征", true).unwrap();
        assert_eq!(g2["active_node"]["phase_kind"], "plan");
        assert_eq!(g2["reflections"].as_array().unwrap().len(), 1);

        // 提示词自动包含 GoalGraph 进度
        let prompt = prompt_builder::build_dispatch_prompt(&rt.store, tid).unwrap();
        assert!(prompt.contains("GoalGraph 跨天目标树进度"));

        // 2. 四类故障自动分级处置
        assert_eq!(triage::classify_error("HTTP 429 rate limit exceeded"), triage::FaultClass::TransientNetwork);
        assert_eq!(triage::classify_error("未在当前窗口 UIA 树中找到 SoM 元素 #5"), triage::FaultClass::UiDrift);
        assert_eq!(triage::classify_error("检测到滑块人机验证 CAPTCHA"), triage::FaultClass::AuthOrCaptcha);
        assert_eq!(triage::classify_error("触达日费用软上限 ($2.00)"), triage::FaultClass::BudgetOrSafety);

        let tr1 = triage::apply_fault_triage(&rt.store, &task, tid, "HTTP 503 timeout").unwrap();
        assert_eq!(tr1["fault_class"], "transient_network");
        assert_eq!(tr1["next_status"], "queued");
        assert_eq!(tr1["backoff_secs"], 10);

        let tr_auth = triage::apply_fault_triage(&rt.store, &task, tid, "扫码登录失效 401").unwrap();
        assert_eq!(tr_auth["fault_class"], "auth_or_captcha");
        assert_eq!(tr_auth["next_status"], "waiting_human");

        let _ = fs::remove_dir_all(&dir);
    }
}
