pub mod agent_loop;
pub mod compactor;
pub mod config;
pub mod http_llm;
pub mod router;
pub mod vision_pipe;

pub use agent_loop::NativeLlmBrain;
pub use config::{load_brain_config, save_brain_config, BrainFileConfig};
pub use router::{brain_status_json, resolve_effective_brain, EffectiveBrain};
pub use vision_pipe::{compute_dhash_rgb, encode_screenshot_base64, hamming_ratio, FrameDecision, VisionFrameGuard};

#[cfg(test)]
mod tests {
    use super::*;
    use bot_core::{
        gen_id, BrainCycleRequest, BrainProvider, CycleEventSink, CycleStepEvent, ToolExecutor,
    };
    use serde_json::{json, Value};
    use std::{
        fs,
        io::{BufWriter, Read, Write},
        net::TcpListener,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        thread,
    };

    struct MockSink(AtomicBool);
    impl CycleEventSink for MockSink {
        fn on_step(&self, _: &CycleStepEvent) {}
        fn should_stop(&self) -> bool {
            self.0.load(Ordering::Acquire)
        }
    }

    struct MockTools(String);
    impl ToolExecutor for MockTools {
        fn list_tool_specs(&self) -> Value {
            json!([{
                "name": "bzemp_screen_capture",
                "description": "capture",
                "inputSchema": {"type": "object", "properties": {}}
            }])
        }
        fn invoke_tool(&self, name: &str, _: &Value, _: bool) -> anyhow::Result<Value> {
            Ok(json!({"ok": true, "tool": name, "screenshot_path": self.0}))
        }
    }

    fn write_test_png(path: &std::path::Path, seed: u8) {
        let f = fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(BufWriter::new(f), 32, 24);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        let mut pixels = vec![0u8; 32 * 24 * 3];
        for (i, b) in pixels.iter_mut().enumerate() {
            *b = ((i as u8).wrapping_mul(seed)).wrapping_add(seed);
        }
        w.write_image_data(&pixels).unwrap();
    }

    #[test]
    fn router_modes_dhash_dedup_compactor_and_native_loop() {
        let dir = std::env::temp_dir().join(format!("bot_brain_{}", gen_id("t")));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. 双脑路由模式矩阵验证
        let mut cfg = BrainFileConfig::default();
        cfg.brain.llm.base_url = "https://api.example.com/v1".into();
        cfg.brain.llm.api_key_env = "BZ_TEST_NONEXISTENT_KEY_XYZ".into();
        assert_eq!(resolve_effective_brain(&cfg, true), EffectiveBrain::BaizhiFallback);
        assert_eq!(resolve_effective_brain(&cfg, false), EffectiveBrain::Degraded);
        cfg.brain.llm.base_url = "http://127.0.0.1:11434/v1".into();
        assert_eq!(resolve_effective_brain(&cfg, false), EffectiveBrain::NativeLlm);
        assert_eq!(resolve_effective_brain(&cfg, true), EffectiveBrain::Hybrid);

        // 2. 视觉帧 dHash 去重验证（相同帧跳过，变化帧发送）
        let p1 = dir.join("f1.png");
        let p2 = dir.join("f2.png");
        write_test_png(&p1, 17);
        write_test_png(&p2, 17);
        let mut guard = VisionFrameGuard::new(640, 0.03);
        assert!(matches!(guard.evaluate_png(&p1).unwrap(), FrameDecision::SendImage { .. }));
        assert!(matches!(guard.evaluate_png(&p2).unwrap(), FrameDecision::SkippedUnchanged { .. }));

        // 3. 工作记忆压缩不写入 system 角色
        let mut msgs = vec![
            json!({"role": "system", "content": "sys"}),
            json!({"role": "user", "content": "root goal"}),
        ];
        for i in 0..16 {
            msgs.push(json!({"role": "user", "content": format!("step {i}")}));
        }
        assert!(compactor::compact_messages_if_needed(&mut msgs, 6));
        assert_eq!(msgs[2]["role"], "user");
        assert_eq!(msgs[3]["role"], "assistant");

        // 4. Mock OpenAI /chat/completions 两步工具调用 + 多模态视觉帧闭环
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let turn = AtomicUsize::new(0);
        let srv = thread::spawn(move || {
            for _ in 0..2 {
                let (mut s, _) = listener.accept().unwrap();
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let mut expected_total: Option<usize> = None;
                loop {
                    let nread = s.read(&mut buf).unwrap_or(0);
                    if nread == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..nread]);
                    if expected_total.is_none() {
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            let hdr = String::from_utf8_lossy(&raw[..pos]);
                            let cl = hdr
                                .lines()
                                .find_map(|l| {
                                    let (k, v) = l.split_once(':')?;
                                    k.eq_ignore_ascii_case("content-length")
                                        .then(|| v.trim().parse::<usize>().ok())
                                        .flatten()
                                })
                                .unwrap_or(0);
                            expected_total = Some(pos + 4 + cl);
                        }
                    }
                    if let Some(tot) = expected_total {
                        if raw.len() >= tot {
                            break;
                        }
                    }
                }
                let n = turn.fetch_add(1, Ordering::SeqCst);
                let body = if n == 0 {
                    json!({
                        "choices": [{
                            "message": {
                                "role": "assistant",
                                "content": "",
                                "tool_calls": [{
                                    "id": "call_1",
                                    "type": "function",
                                    "function": {"name": "bzemp_screen_capture", "arguments": "{}"}
                                }]
                            }
                        }],
                        "usage": {"prompt_tokens": 120, "completion_tokens": 30}
                    })
                    .to_string()
                } else {
                    json!({
                        "choices": [{"message": {"role": "assistant", "content": "已完成桌面观察并交付"}}],
                        "usage": {"prompt_tokens": 200, "completion_tokens": 25}
                    })
                    .to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });

        cfg.brain.llm.base_url = format!("http://127.0.0.1:{port}/v1");
        save_brain_config(&dir, &cfg).unwrap();
        let loaded = load_brain_config(&dir);
        let brain = NativeLlmBrain::new(loaded);
        let out = brain
            .run_cycle(
                &BrainCycleRequest {
                    task_id: "t_demo".into(),
                    system_prompt: "sys".into(),
                    user_prompt: "查看桌面".into(),
                    max_steps: 5,
                    max_wall_secs: 30,
                    is_background: false,
                },
                &MockTools(p1.display().to_string()),
                &MockSink(AtomicBool::new(false)),
            )
            .unwrap();
        srv.join().unwrap();
        assert!(out.completed);
        assert_eq!(out.steps_executed, 2);
        assert_eq!(out.usage.vision_frames_sent, 1);
        assert!(out.final_reply.contains("已完成"));

        let _ = fs::remove_dir_all(&dir);
    }
}
