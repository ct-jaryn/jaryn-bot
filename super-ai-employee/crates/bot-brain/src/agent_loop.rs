use crate::{
    compactor::compact_messages_if_needed,
    config::BrainFileConfig,
    http_llm::{chat_completions, estimate_cost_usd, ToolCallReq},
    vision_pipe::{FrameDecision, VisionFrameGuard},
};
use anyhow::Result;
use bot_core::{
    truncate_utf8_bytes, BrainCapabilities, BrainCycleOutcome, BrainCycleRequest, BrainHealth,
    BrainProvider, BrainUsage, CycleEventSink, CycleStepEvent, ToolExecutor,
};
use serde_json::{json, Value};
use std::{path::Path, time::Instant};

/// 自有 LLM/VLM 多模态自主执行大脑（零百智依赖，直调 `ToolExecutor` 完成 OODA 闭环）。
pub struct NativeLlmBrain {
    cfg: BrainFileConfig,
}

impl NativeLlmBrain {
    pub fn new(cfg: BrainFileConfig) -> Self {
        Self { cfg }
    }
}

struct LoopState<'a> {
    req: &'a BrainCycleRequest,
    cfg: &'a BrainFileConfig,
    tools: &'a dyn ToolExecutor,
    sink: &'a dyn CycleEventSink,
    messages: Vec<Value>,
    vision: VisionFrameGuard,
    usage: BrainUsage,
    start: Instant,
    last_reply: String,
}

impl BrainProvider for NativeLlmBrain {
    fn id(&self) -> &'static str {
        "native-llm"
    }

    fn capabilities(&self) -> BrainCapabilities {
        BrainCapabilities {
            supports_vision: self.cfg.brain.vision.enabled,
            supports_tool_calling: true,
            supports_streaming: false,
            max_context_tokens: 64_000,
        }
    }

    fn health_check(&self) -> Result<BrainHealth> {
        let ok = self.cfg.has_llm_key();
        Ok(BrainHealth {
            id: self.id().into(),
            ok,
            model: self.cfg.brain.llm.model.clone(),
            detail: if ok {
                format!("endpoint={}", self.cfg.brain.llm.base_url)
            } else {
                format!("未设置环境变量 {}", self.cfg.brain.llm.api_key_env)
            },
        })
    }

    fn run_cycle(
        &self,
        req: &BrainCycleRequest,
        tools: &dyn ToolExecutor,
        sink: &dyn CycleEventSink,
    ) -> Result<BrainCycleOutcome> {
        let api_key = self.cfg.llm_api_key();
        let openai_tools = convert_mcp_specs_to_openai(&tools.list_tool_specs());
        let max_steps = req.max_steps.clamp(1, self.cfg.brain.max_cycle_steps.max(1));
        let mut st = LoopState {
            req,
            cfg: &self.cfg,
            tools,
            sink,
            messages: vec![
                json!({"role": "system", "content": req.system_prompt}),
                json!({"role": "user", "content": req.user_prompt}),
            ],
            vision: VisionFrameGuard::new(
                self.cfg.brain.vision.max_image_width,
                self.cfg.brain.vision.frame_diff_threshold,
            ),
            usage: BrainUsage::default(),
            start: Instant::now(),
            last_reply: String::new(),
        };

        for step in 1..=max_steps {
            if let Some(stop) = st.check_limits(step - 1) {
                return Ok(stop);
            }
            compact_messages_if_needed(&mut st.messages, 12);
            let resp = chat_completions(&self.cfg.brain.llm, api_key.as_deref(), &st.messages, &openai_tools)?;
            st.record_usage(resp.prompt_tokens, resp.completion_tokens);
            st.last_reply = resp.content.clone();
            st.messages.push(resp.raw_assistant_message);
            if resp.tool_calls.is_empty() {
                emit_step(sink, step, "reply", None, &st.last_reply);
                return Ok(st.finish(true, None, step));
            }
            if let Some(reason) = st.run_tool_calls(&resp.tool_calls, step)? {
                return Ok(st.finish(false, Some(reason), step));
            }
        }
        let msg = format!("已达单轮步数上限 ({max_steps})，等待下一周期继续");
        Ok(st.finish(false, Some(msg), max_steps))
    }
}

impl LoopState<'_> {
    fn check_limits(&self, steps_done: usize) -> Option<BrainCycleOutcome> {
        let reason = if self.sink.should_stop() {
            Some("收到 Human-Lock 或停止信号，立即挂起自主循环".to_string())
        } else if self.req.max_wall_secs > 0 && self.start.elapsed().as_secs() >= self.req.max_wall_secs {
            Some(format!("触达单轮墙钟时长上限 ({}s)，安全暂停保留断点", self.req.max_wall_secs))
        } else if self.cfg.brain.daily_budget_usd > 0.0
            && self.usage.estimated_cost_usd >= self.cfg.brain.daily_budget_usd
        {
            Some(format!("触达日费用软上限 (${:.2})，自动休眠至次日", self.cfg.brain.daily_budget_usd))
        } else {
            None
        };
        reason.map(|r| self.finish(false, Some(r), steps_done))
    }

    fn record_usage(&mut self, prompt: u64, completion: u64) {
        self.usage.llm_calls += 1;
        self.usage.prompt_tokens += prompt;
        self.usage.completion_tokens += completion;
        self.usage.estimated_cost_usd += estimate_cost_usd(prompt, completion);
    }

    fn finish(&self, completed: bool, suspended_reason: Option<String>, steps: usize) -> BrainCycleOutcome {
        let reply = if !self.last_reply.is_empty() {
            self.last_reply.clone()
        } else {
            suspended_reason.clone().unwrap_or_default()
        };
        BrainCycleOutcome {
            completed,
            suspended_reason,
            final_reply: reply,
            steps_executed: steps,
            usage: self.usage.clone(),
        }
    }

    fn run_tool_calls(&mut self, calls: &[ToolCallReq], step: usize) -> Result<Option<String>> {
        for tc in calls {
            if self.sink.should_stop() {
                return Ok(Some("执行中检测到 Human-Lock，已立即中止工具调用".into()));
            }
            let result = match self.tools.invoke_tool(&tc.name, &tc.arguments, self.req.is_background) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e.to_string()}),
            };
            let raw_text = result.to_string();
            let (clipped, _) = truncate_utf8_bytes(&raw_text, 6_000);
            emit_step(self.sink, step, "tool", Some(&tc.name), clipped);
            self.messages.push(json!({
                "role": "tool",
                "tool_call_id": tc.id,
                "name": tc.name,
                "content": clipped
            }));

            if let Some(suspend) = detect_suspension(&result) {
                return Ok(Some(suspend));
            }
            if self.cfg.brain.vision.enabled {
                self.maybe_attach_vision_frame(&result);
            }
        }
        Ok(None)
    }

    fn maybe_attach_vision_frame(&mut self, result: &Value) {
        let Some(shot) = result["screenshot_path"].as_str().filter(|s| !s.trim().is_empty()) else {
            return;
        };
        let Ok(decision) = self.vision.evaluate_png(Path::new(shot)) else {
            return;
        };
        match decision {
            FrameDecision::SkippedUnchanged { dhash, .. } => {
                self.usage.vision_frames_skipped += 1;
                self.messages.push(json!({
                    "role": "user",
                    "content": format!("[视觉帧去重提示] 画面 dHash=0x{dhash:016x} 与上一帧基本一致 (screen_unchanged=true)，已跳过重复传图。")
                }));
            }
            FrameDecision::SendImage { data_uri, .. } => {
                self.usage.vision_frames_sent += 1;
                self.messages.push(json!({
                    "role": "user",
                    "content": [
                        {"type": "text", "text": "以下是刚截取的桌面/浏览器画面，请结合 UIA/DOM 元素继续推进任务："},
                        {"type": "image_url", "image_url": {"url": data_uri, "detail": "auto"}}
                    ]
                }));
            }
        }
    }
}

fn detect_suspension(result: &Value) -> Option<String> {
    if result["human_takeover_required"].as_bool() == Some(true)
        || result["human_lock_active"].as_bool() == Some(true)
    {
        return Some(
            result["message"]
                .as_str()
                .unwrap_or("已转人工桌面接管 (waiting_human)")
                .to_string(),
        );
    }
    if result["approval_required"].as_bool() == Some(true) {
        return Some(
            result["message"]
                .as_str()
                .unwrap_or("已创建 Tier 2 审批单 (waiting_approval)")
                .to_string(),
        );
    }
    None
}

fn emit_step(sink: &dyn CycleEventSink, step: usize, kind: &str, tool: Option<&str>, text: &str) {
    let (short, _) = truncate_utf8_bytes(text, 200);
    sink.on_step(&CycleStepEvent {
        step_no: step,
        kind: kind.into(),
        tool_name: tool.map(ToString::to_string),
        summary: short.into(),
    });
}

fn convert_mcp_specs_to_openai(specs: &Value) -> Vec<Value> {
    let Some(arr) = specs.as_array() else {
        return vec![];
    };
    arr.iter()
        .filter_map(|t| {
            let name = t["name"].as_str()?;
            Some(json!({
                "type": "function",
                "function": {
                    "name": name,
                    "description": t["description"].as_str().unwrap_or(""),
                    "parameters": t["inputSchema"].clone()
                }
            }))
        })
        .collect()
}
