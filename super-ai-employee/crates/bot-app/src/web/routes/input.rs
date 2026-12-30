use anyhow::{bail, Result};
use bot_runtime::Runtime;
use bot_store::repo;
use serde_json::{json, Value};

/// 处理 `/api/input/*` 输入后端健康状态查询与真人动力学档位热切换路由。
pub fn handle(rt: &Runtime, method: &str, route: &str, body: &Value) -> Result<Value> {
    match (method, route) {
        ("GET", "/api/input/status") => Ok(rt.driver.input_status()),
        ("POST", "/api/input/profile") => {
            let profile = body["profile"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("natural_default");
            let backend = body["backend"].as_str();
            let status = rt.driver.set_input_profile(profile, backend)?;
            if let Ok(conn) = rt.store.open() {
                let _ = repo::events::append(
                    &conn,
                    "",
                    "human",
                    "input.profile_updated",
                    &json!({"profile": profile, "backend": backend.unwrap_or("")}),
                );
            }
            Ok(json!({"ok": true, "status": status}))
        }
        _ => bail!("未知输入控制接口：{method} {route}"),
    }
}
