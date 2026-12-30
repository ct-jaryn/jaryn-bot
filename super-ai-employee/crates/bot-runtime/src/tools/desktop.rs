use crate::{
    context::Runtime,
    pipeline::{ToolHandler, ToolPipeline},
};
use anyhow::{Context, Result};
use bot_core::{
    gen_id, now, wrap_untrusted, KeyboardAction, MouseAction, Rect, RiskTier, ToolSpec,
};
use bot_desktop::elements_to_som_boxes;
use serde_json::{json, Value};

pub fn register(pipe: &mut ToolPipeline) {
    pipe.register(ScreenCaptureTool);
    pipe.register(DesktopInspectTool);
    pipe.register(WindowManageTool);
    pipe.register(MouseActionTool);
    pipe.register(KeyboardActionTool);
}

struct ScreenCaptureTool;
impl ToolHandler for ScreenCaptureTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_screen_capture",
            description: "截取正式 Windows 桌面或指定窗口（window_query）画面并保存为 PNG，可选叠加 Set-of-Mark (SoM) 编号框与返回交互元素清单（Tier 0 只读）。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "window_query": {"type": "string", "description": "可选：按窗口标题/进程名/句柄仅抓取该窗口区域"},
                    "annotate_som": {"type": "boolean", "default": true},
                    "max_width": {"type": "integer", "default": 1280}
                },
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier0Read
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let annotate = args["annotate_som"].as_bool().unwrap_or(true);
        let max_w = args["max_width"].as_u64().unwrap_or(1280) as u32;
        let (raw_img, origin_x, origin_y, captured_win) = capture_full_or_window(rt, args["window_query"].as_str())?;
        let (mut img, scale) = raw_img.downscale_if_wider(max_w);
        let elements = if annotate {
            let els = rt.driver.inspect_active_ui_elements(60).unwrap_or_default();
            let mut boxes = elements_to_som_boxes(&els);
            for b in &mut boxes {
                b.x -= origin_x;
                b.y -= origin_y;
            }
            img.annotate_som(&boxes, scale);
            els
        } else {
            vec![]
        };
        let out_path = rt
            .store
            .root()
            .join("screenshots")
            .join(format!("cap_{}_{}.png", now(), gen_id("s")));
        img.save_png(&out_path)?;
        write_latest_png_atomic(&rt.store.root().join("screenshots"), &img);
        Ok(json!({
            "ok": true,
            "backend": rt.driver.backend_name(),
            "captured_window": captured_win,
            "screenshot_path": out_path.display().to_string(),
            "width": img.width,
            "height": img.height,
            "scale": scale,
            "som_annotated": annotate,
            "elements": elements
        }))
    }
}

fn write_latest_png_atomic(dir: &std::path::Path, img: &bot_desktop::RgbImage) {
    let tmp = dir.join(format!(".latest_{}.tmp.png", gen_id("p")));
    let dst = dir.join("latest.png");
    if img.save_png(&tmp).is_ok() && std::fs::rename(&tmp, &dst).is_err() {
        let _ = std::fs::copy(&tmp, &dst);
        let _ = std::fs::remove_file(&tmp);
    }
}

fn capture_full_or_window(
    rt: &Runtime,
    window_query: Option<&str>,
) -> Result<(bot_desktop::RgbImage, i32, i32, String)> {
    if let Some(q) = window_query.map(str::trim).filter(|s| !s.is_empty()) {
        let ql = q.to_ascii_lowercase();
        let found = rt
            .driver
            .list_windows()?
            .into_iter()
            .find(|w| {
                w.handle.to_ascii_lowercase() == ql
                    || w.title.to_ascii_lowercase().contains(&ql)
                    || w.process_name.to_ascii_lowercase().contains(&ql)
            })
            .with_context(|| format!("未找到匹配抓屏窗口：{q}"))?;
        let img = rt.driver.capture_region(found.rect)?;
        return Ok((img, found.rect.x, found.rect.y, found.title));
    }
    let bounds = rt.driver.virtual_screen_bounds()?;
    Ok((rt.driver.capture_screen()?, bounds.x, bounds.y, String::new()))
}

struct DesktopInspectTool;
impl ToolHandler for DesktopInspectTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_desktop_inspect",
            description: "获取虚拟桌面分辨率、全部可见窗口列表及当前焦点窗口的 Windows UI Automation (UIA) 控件树（Tier 0 只读）。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "max_elements": {"type": "integer", "default": 50}
                },
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier0Read
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let max_el = args["max_elements"].as_u64().unwrap_or(50) as usize;
        let bounds = rt.driver.virtual_screen_bounds()?;
        let windows = rt.driver.list_windows()?;
        let elements = rt.driver.inspect_active_ui_elements(max_el)?;
        let raw_obs = serde_json::to_string(&json!({"windows": windows, "active_elements": elements}))?;
        Ok(json!({
            "ok": true,
            "backend": rt.driver.backend_name(),
            "screen_bounds": bounds,
            "untrusted_observation": wrap_untrusted(&raw_obs),
            "element_count": elements.len()
        }))
    }
}

struct WindowManageTool;
impl ToolHandler for WindowManageTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_window_manage",
            description: "对指定 Windows 窗口执行 focus/maximize/minimize/move/close 操作（Tier 1；人工接管期间锁定）。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "query": {"type": "string"},
                    "op": {"type": "string", "enum": ["focus", "maximize", "minimize", "move", "close"]},
                    "rect": {"type": "object"}
                },
                "required": ["query", "op"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier1Act
    }
    fn extract_target(&self, args: &Value) -> String {
        args["query"].as_str().unwrap_or("").to_string()
    }
    fn is_mutating_desktop(&self, _: &Value) -> bool {
        true
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let query = args["query"].as_str().context("缺少 query")?;
        let op = args["op"].as_str().context("缺少 op")?;
        let rect = args.get("rect").and_then(|v| serde_json::from_value::<Rect>(v.clone()).ok());
        Ok(json!({"ok": true, "message": rt.driver.manage_window(query, op, rect)?}))
    }
}

struct MouseActionTool;
impl ToolHandler for MouseActionTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_mouse_action",
            description: "执行 Windows 原生鼠标操作（支持传 element_id 自动定位 UIA/SoM 控件中心，或传绝对像素坐标 x/y）。人工接管锁定期间物理拒绝。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "action": {"type": "string", "enum": ["move", "click", "double_click", "right_click", "drag", "scroll"]},
                    "element_id": {"type": "integer"},
                    "x": {"type": "integer"},
                    "y": {"type": "integer"},
                    "to_x": {"type": "integer"},
                    "to_y": {"type": "integer"},
                    "delta_y": {"type": "integer"},
                    "target_label": {"type": "string"}
                },
                "required": ["action"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier1Act
    }
    fn extract_target(&self, args: &Value) -> String {
        args["target_label"].as_str().unwrap_or("").to_string()
    }
    fn is_mutating_desktop(&self, _: &Value) -> bool {
        true
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let act_name = args["action"].as_str().context("缺少 action")?;
        let mut x = args["x"].as_i64().map(|n| n as i32);
        let mut y = args["y"].as_i64().map(|n| n as i32);
        let mut target_rect = None;
        if let Some(el_id) = args["element_id"].as_u64() {
            let found = rt
                .driver
                .inspect_active_ui_elements(120)?
                .into_iter()
                .find(|e| e.id == el_id as usize)
                .with_context(|| format!("未在当前窗口 UIA 树中找到 SoM 元素编号 #{el_id}"))?;
            let (cx, cy) = found.rect.center();
            x = Some(cx);
            y = Some(cy);
            target_rect = Some(found.rect);
        }
        let ma = MouseAction {
            action: act_name.to_string(),
            x,
            y,
            to_x: args["to_x"].as_i64().map(|n| n as i32),
            to_y: args["to_y"].as_i64().map(|n| n as i32),
            delta_y: args["delta_y"].as_i64().map(|n| n as i32),
        };
        let msg = rt.driver.mouse_action_in_rect(&ma, target_rect)?;
        Ok(json!({"ok": true, "message": msg, "resolved_coord": [x, y]}))
    }
}

struct KeyboardActionTool;
impl ToolHandler for KeyboardActionTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_keyboard_action",
            description: "执行键盘输入（Unicode / 剪贴板安全中文通道防输入法干扰）或组合快捷键。人工接管锁定期间物理拒绝。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "action": {"type": "string", "enum": ["type_text", "hotkey", "key_press"]},
                    "text": {"type": "string"},
                    "keys": {"type": "array", "items": {"type": "string"}}
                },
                "required": ["action"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier1Act
    }
    fn is_mutating_desktop(&self, _: &Value) -> bool {
        true
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let act_name = args["action"].as_str().context("缺少 action")?;
        let keys = args["keys"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
            .unwrap_or_default();
        let ka = KeyboardAction {
            action: act_name.to_string(),
            text: args["text"].as_str().map(ToString::to_string),
            keys,
            no_clipboard: false,
        };
        Ok(json!({"ok": true, "message": rt.driver.keyboard_action(&ka)?}))
    }
}
