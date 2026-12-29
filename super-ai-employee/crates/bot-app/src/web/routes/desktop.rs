use anyhow::{bail, Result};
use bot_runtime::{Runtime, ToolPipeline};
use serde_json::{json, Value};

pub fn handle(
    rt: &Runtime,
    pipe: &ToolPipeline,
    method: &str,
    route: &str,
    body: &Value,
) -> Result<Value> {
    match (method, route) {
        ("GET", "/api/desktop/windows") => {
            let windows = rt.driver.list_windows()?;
            Ok(json!({
                "backend": rt.driver.backend_name(),
                "session": rt.driver.session_health(),
                "items": windows
            }))
        }
        ("POST", "/api/desktop/capture") => {
            let annotate = body["annotate_som"].as_bool().unwrap_or(true);
            let mut arg = json!({"annotate_som": annotate, "max_width": 1280});
            if let Some(wq) = body["window_query"].as_str().filter(|s| !s.trim().is_empty()) {
                arg["window_query"] = json!(wq.trim());
            }
            pipe.invoke(rt, "bzemp_screen_capture", &arg, false)
        }
        _ => bail!("未知桌面接口：{method} {route}"),
    }
}
