use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WindowInfo {
    pub handle: String,
    pub title: String,
    pub process_name: String,
    pub rect: Rect,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UiElement {
    pub id: usize,
    pub name: String,
    pub control_type: String,
    pub automation_id: String,
    pub rect: Rect,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MouseAction {
    pub action: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub to_x: Option<i32>,
    pub to_y: Option<i32>,
    pub delta_y: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeyboardAction {
    pub action: String,
    pub text: Option<String>,
    pub keys: Vec<String>,
    /// 为 true 时强制直走 Unicode 键码注入，严禁借道系统剪贴板（用于 Vault 盲填防 Win+V 留痕）。
    #[serde(default)]
    pub no_clipboard: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SoftwareAction {
    pub action: String,
    pub query: Option<String>,
    pub package_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShellOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}
