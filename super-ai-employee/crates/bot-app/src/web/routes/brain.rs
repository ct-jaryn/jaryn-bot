use anyhow::{bail, Result};
use bot_baizhi::{default_bin, status as baizhi_status};
use bot_brain::{brain_status_json, load_brain_config, save_brain_config};
use bot_core::BrainMode;
use bot_runtime::Runtime;
use bot_store::repo;
use serde_json::{json, Value};

/// 处理 `/api/brain/*` 双脑状态查询与模式/模型切换路由（API Key 仅引用环境变量，绝不落盘）。
pub fn handle(rt: &Runtime, method: &str, route: &str, body: &Value) -> Result<Value> {
    match (method, route) {
        ("GET", "/api/brain/status") => {
            let cfg = load_brain_config(rt.store.root());
            let bin = if cfg.brain.baizhi.bin_path.trim().is_empty() {
                default_bin()
            } else {
                cfg.brain.baizhi.bin_path.clone()
            };
            let bz_ok = cfg.brain.baizhi.enabled && baizhi_status(&bin, None).is_ok();
            Ok(brain_status_json(rt.store.root(), bz_ok))
        }
        ("POST", "/api/brain/config") => {
            let mut cfg = load_brain_config(rt.store.root());
            if let Some(m) = body["mode"].as_str() {
                let parsed = BrainMode::parse(m)
                    .ok_or_else(|| anyhow::anyhow!("非法大脑模式：{m}（仅支持 auto/native_llm/baizhi_fallback/hybrid）"))?;
                cfg.brain.mode = parsed.as_str().to_string();
            }
            if let Some(u) = body["base_url"].as_str().filter(|s| !s.trim().is_empty()) {
                cfg.brain.llm.base_url = u.trim().to_string();
            }
            if let Some(model) = body["model"].as_str().filter(|s| !s.trim().is_empty()) {
                cfg.brain.llm.model = model.trim().to_string();
            }
            if let Some(v) = body["vision_enabled"].as_bool() {
                cfg.brain.vision.enabled = v;
            }
            if let Some(v) = body["mcp_inline_image"].as_bool() {
                cfg.brain.vision.mcp_inline_image = v;
            }
            if let Some(v) = body["baizhi_enabled"].as_bool() {
                cfg.brain.baizhi.enabled = v;
            }
            if let Some(budget) = body["daily_budget_usd"].as_f64().filter(|x| *x >= 0.0) {
                cfg.brain.daily_budget_usd = budget;
            }
            save_brain_config(rt.store.root(), &cfg)?;
            if let Ok(conn) = rt.store.open() {
                let _ = repo::events::append(
                    &conn,
                    "",
                    "human",
                    "brain.config_updated",
                    &json!({"mode": cfg.brain.mode, "model": cfg.brain.llm.model}),
                );
            }
            let bz_ok = cfg.brain.baizhi.enabled && baizhi_status(&default_bin(), None).is_ok();
            Ok(json!({"ok": true, "status": brain_status_json(rt.store.root(), bz_ok)}))
        }
        _ => bail!("未知大脑接口：{method} {route}"),
    }
}
