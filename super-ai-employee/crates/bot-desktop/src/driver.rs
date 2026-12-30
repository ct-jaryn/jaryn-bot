use crate::{mock, som::{RgbImage, SomBox}};
use anyhow::{ensure, Result};
use bot_core::{
    KeyboardAction, MouseAction, Rect, ShellOutput, SoftwareAction, UiElement, WindowInfo,
};
use serde_json::{json, Value};
use std::path::Path;

/// 正式 Windows 桌面驱动抽象（Windows 使用 Win32+UIA+winget，非 Windows 使用仿真驱动）。
pub trait DesktopDriver: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn session_health(&self) -> Value {
        json!({"interactive_desktop_ok": true, "dpi_awareness": "virtual-mock"})
    }
    fn virtual_screen_bounds(&self) -> Result<Rect>;
    fn capture_screen(&self) -> Result<RgbImage>;
    fn capture_region(&self, rect: Rect) -> Result<RgbImage> {
        let bounds = self.virtual_screen_bounds()?;
        let full = self.capture_screen()?;
        Ok(full.crop(rect.x - bounds.x, rect.y - bounds.y, rect.width, rect.height))
    }
    fn list_windows(&self) -> Result<Vec<WindowInfo>>;
    fn inspect_active_ui_elements(&self, max_elements: usize) -> Result<Vec<UiElement>>;
    fn manage_window(&self, query: &str, op: &str, rect: Option<Rect>) -> Result<String>;
    fn mouse_action(&self, action: &MouseAction) -> Result<String>;
    fn mouse_action_in_rect(&self, action: &MouseAction, _target_rect: Option<Rect>) -> Result<String> {
        self.mouse_action(action)
    }
    fn keyboard_action(&self, action: &KeyboardAction) -> Result<String>;
    fn set_human_lock(&self, _locked: bool) {}
    fn input_status(&self) -> Value {
        json!({"active_backend": {"name": self.backend_name()}, "profile": "natural_default"})
    }
    fn set_input_profile(&self, _profile: &str, _backend: Option<&str>) -> Result<Value> {
        Ok(self.input_status())
    }
    fn software_manage(&self, action: &SoftwareAction) -> Result<Value>;
    fn shell_exec(&self, command: &str, cwd: Option<&Path>, timeout_secs: u64) -> Result<ShellOutput>;
}

pub fn default_driver(root: &Path) -> Box<dyn DesktopDriver> {
    let force_mock = std::env::var("BZ_EMP_MOCK_DESKTOP")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
        .unwrap_or(false);
    #[cfg(target_os = "windows")]
    if !force_mock {
        return Box::new(crate::win32::Win32DesktopDriver::new(root));
    }
    let _ = force_mock;
    Box::new(mock::MockDesktopDriver::new(root))
}

/// 独立包 ID 安全字符校验（防命令/参数注入，供 L2 驱动层自守边界）。
pub fn validate_package_id(id: &str) -> Result<()> {
    let trimmed = id.trim();
    ensure!((2..=128).contains(&trimmed.len()), "软件包 ID 长度必须在 2..=128 之间");
    ensure!(
        trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')),
        "软件包 ID 含非法字符：{trimmed}"
    );
    ensure!(!trimmed.starts_with('-'), "软件包 ID 不能以 '-' 开头");
    Ok(())
}

/// 多屏高 DPI 虚拟桌面坐标归一化至 Win32 `SendInput` 规范空间 `[0, 65535]`。
pub fn normalize_virtual_desktop_coord(x: i32, y: i32, bounds: Rect) -> (i32, i32) {
    let w = bounds.width.max(2) - 1;
    let h = bounds.height.max(2) - 1;
    let rel_x = (x - bounds.x).clamp(0, w) as i64;
    let rel_y = (y - bounds.y).clamp(0, h) as i64;
    let nx = ((rel_x * 65_535) / (w as i64)) as i32;
    let ny = ((rel_y * 65_535) / (h as i64)) as i32;
    (nx.clamp(0, 65_535), ny.clamp(0, 65_535))
}

/// 映射可读键名为标准 Windows 虚拟键码（`VK_*`）。
pub fn map_key_to_vk(key: &str) -> Option<u16> {
    let k = key.trim().to_ascii_lowercase();
    if k.len() == 1 {
        let ch = k.as_bytes()[0];
        if ch.is_ascii_lowercase() {
            return Some((ch - b'a' + 0x41) as u16);
        }
        if ch.is_ascii_digit() {
            return Some(ch as u16);
        }
    }
    match k.as_str() {
        "ctrl" | "control" => Some(0x11),
        "shift" => Some(0x10),
        "alt" | "menu" => Some(0x12),
        "win" | "lwin" | "meta" | "super" => Some(0x5B),
        "enter" | "return" => Some(0x0D),
        "tab" => Some(0x09),
        "esc" | "escape" => Some(0x1B),
        "space" => Some(0x20),
        "backspace" | "bs" => Some(0x08),
        "delete" | "del" => Some(0x2E),
        "insert" | "ins" => Some(0x2D),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "f1" => Some(0x70),
        "f2" => Some(0x71),
        "f3" => Some(0x72),
        "f4" => Some(0x73),
        "f5" => Some(0x74),
        "f6" => Some(0x75),
        "f7" => Some(0x76),
        "f8" => Some(0x77),
        "f9" => Some(0x78),
        "f10" => Some(0x79),
        "f11" => Some(0x7A),
        "f12" => Some(0x7B),
        _ => None,
    }
}

/// 解析 PowerShell UIA 输出 JSON（兼容单对象与数组）并分配 1-based SoM 编号。
pub fn parse_uia_elements_json(raw: &str, max_elements: usize) -> Vec<UiElement> {
    let Ok(val) = serde_json::from_str::<Value>(raw.trim()) else {
        return vec![];
    };
    let items: Vec<&Value> = match &val {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(_) => vec![&val],
        _ => return vec![],
    };
    let mut out = Vec::new();
    for item in items {
        if out.len() >= max_elements {
            break;
        }
        let w = item["width"].as_f64().unwrap_or(0.0).round() as i32;
        let h = item["height"].as_f64().unwrap_or(0.0).round() as i32;
        if w < 4 || h < 4 {
            continue;
        }
        out.push(UiElement {
            id: out.len() + 1,
            name: item["name"].as_str().unwrap_or("").trim().to_string(),
            control_type: item["control_type"].as_str().unwrap_or("Control").to_string(),
            automation_id: item["automation_id"].as_str().unwrap_or("").to_string(),
            rect: Rect {
                x: item["x"].as_f64().unwrap_or(0.0).round() as i32,
                y: item["y"].as_f64().unwrap_or(0.0).round() as i32,
                width: w,
                height: h,
            },
            enabled: item["enabled"].as_bool().unwrap_or(true),
        });
    }
    out
}

pub fn elements_to_som_boxes(elements: &[UiElement]) -> Vec<SomBox> {
    elements
        .iter()
        .map(|e| SomBox {
            id: e.id,
            x: e.rect.x,
            y: e.rect.y,
            w: e.rect.width,
            h: e.rect.height,
        })
        .collect()
}

/// 将 `winget list` / `winget search` 终端表格文本解析为结构化包清单（跨平台可单测）。
pub fn parse_winget_table_output(raw: &str) -> Vec<Value> {
    let mut started = false;
    let mut items = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !started {
            if trimmed.len() >= 10 && trimmed.chars().all(|c| c == '-') {
                started = true;
            }
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed
            .split("  ")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if cols.len() >= 2 && validate_package_id(cols[1]).is_ok() {
            items.push(json!({
                "name": cols[0],
                "package_id": cols[1],
                "version": cols.get(2).copied().unwrap_or("")
            }));
        }
        if items.len() >= 80 {
            break;
        }
    }
    items
}
