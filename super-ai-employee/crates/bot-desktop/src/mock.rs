use crate::{
    driver::{validate_package_id, DesktopDriver},
    human::{config::HumanProfile, HumanizedInputEngine},
    input_backend::MockInputBackend,
    proc_exec::exec_command_with_timeout,
    som::RgbImage,
};
use anyhow::{bail, Context, Result};
use bot_core::{
    KeyboardAction, MouseAction, Rect, ShellOutput, SoftwareAction, UiElement, WindowInfo,
};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
};

pub struct MockDesktopDriver {
    #[allow(dead_code)]
    root: PathBuf,
    input: HumanizedInputEngine,
    state: Mutex<MockState>,
}

struct MockState {
    windows: Vec<WindowInfo>,
    installed: Vec<(String, String)>,
    action_log: Vec<String>,
}

impl MockDesktopDriver {
    pub fn new(root: &Path) -> Self {
        let backend = Arc::new(MockInputBackend::new(120, 120));
        let input = HumanizedInputEngine::new_with_profile(root, backend, HumanProfile::InstantTest, 42);
        Self {
            root: root.to_path_buf(),
            input,
            state: Mutex::new(MockState {
                windows: default_windows(),
                installed: vec![
                    ("Microsoft.Edge".to_string(), "131.0.2903.86".to_string()),
                    ("Git.Git".to_string(), "2.47.1".to_string()),
                ],
                action_log: Vec::new(),
            }),
        }
    }
}

fn default_windows() -> Vec<WindowInfo> {
    vec![
        WindowInfo {
            handle: "0x1001".into(),
            title: "Microsoft Edge - 百智办公工作台".into(),
            process_name: "msedge.exe".into(),
            rect: Rect { x: 60, y: 40, width: 1160, height: 680 },
            active: true,
        },
        WindowInfo {
            handle: "0x1002".into(),
            title: "百智办公 (MonkeyAI Desktop)".into(),
            process_name: "MonkeyAI.exe".into(),
            rect: Rect { x: 100, y: 90, width: 980, height: 620 },
            active: false,
        },
    ]
}

fn default_mock_elements() -> Vec<UiElement> {
    vec![
        UiElement {
            id: 1,
            name: "地址和搜索栏".into(),
            control_type: "Edit".into(),
            automation_id: "address_bar".into(),
            rect: Rect { x: 140, y: 92, width: 760, height: 34 },
            enabled: true,
        },
        UiElement {
            id: 2,
            name: "前往页面".into(),
            control_type: "Button".into(),
            automation_id: "btn_go".into(),
            rect: Rect { x: 920, y: 92, width: 110, height: 34 },
            enabled: true,
        },
        UiElement {
            id: 3,
            name: "内容编辑区".into(),
            control_type: "Edit".into(),
            automation_id: "editor_body".into(),
            rect: Rect { x: 140, y: 160, width: 980, height: 220 },
            enabled: true,
        },
        UiElement {
            id: 4,
            name: "保存草稿".into(),
            control_type: "Button".into(),
            automation_id: "btn_save_draft".into(),
            rect: Rect { x: 140, y: 410, width: 180, height: 42 },
            enabled: true,
        },
        UiElement {
            id: 5,
            name: "预览效果".into(),
            control_type: "Button".into(),
            automation_id: "btn_preview".into(),
            rect: Rect { x: 340, y: 410, width: 180, height: 42 },
            enabled: true,
        },
    ]
}

impl DesktopDriver for MockDesktopDriver {
    fn backend_name(&self) -> &'static str {
        "virtual-desktop-mock"
    }

    fn virtual_screen_bounds(&self) -> Result<Rect> {
        Ok(Rect { x: 0, y: 0, width: 1280, height: 760 })
    }

    fn capture_screen(&self) -> Result<RgbImage> {
        let mut img = RgbImage::new(1280, 760, [24, 46, 62]);
        img.fill_rect(0, 716, 1280, 44, [15, 29, 40]);
        img.fill_rect(60, 40, 1160, 640, [246, 249, 252]);
        img.fill_rect(60, 40, 1160, 38, [18, 41, 51]);
        img.fill_rect(140, 92, 760, 34, [255, 255, 255]);
        img.stroke_rect(140, 92, 760, 34, 1, [190, 206, 218]);
        img.fill_rect(920, 92, 110, 34, [11, 107, 88]);
        img.fill_rect(140, 160, 980, 220, [255, 255, 255]);
        img.stroke_rect(140, 160, 980, 220, 1, [215, 225, 232]);
        img.fill_rect(140, 410, 180, 42, [37, 99, 235]);
        img.fill_rect(340, 410, 180, 42, [229, 236, 242]);
        Ok(img)
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        Ok(self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?.windows.clone())
    }

    fn inspect_active_ui_elements(&self, max_elements: usize) -> Result<Vec<UiElement>> {
        let mut items = default_mock_elements();
        items.truncate(max_elements.max(1));
        Ok(items)
    }

    fn manage_window(&self, query: &str, op: &str, rect: Option<Rect>) -> Result<String> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        let q = query.trim().to_ascii_lowercase();
        let idx = g
            .windows
            .iter()
            .position(|w| w.handle.to_ascii_lowercase() == q || w.title.to_ascii_lowercase().contains(&q))
            .with_context(|| format!("未找到匹配窗口：{query}"))?;
        let title = g.windows[idx].title.clone();
        match op {
            "focus" | "activate" => {
                for (i, w) in g.windows.iter_mut().enumerate() {
                    w.active = i == idx;
                }
            }
            "maximize" => g.windows[idx].rect = Rect { x: 0, y: 0, width: 1280, height: 716 },
            "minimize" => g.windows[idx].active = false,
            "move" => g.windows[idx].rect = rect.context("move 操作必须提供 rect")?,
            "close" => {
                g.windows.remove(idx);
            }
            other => bail!("不支持的窗口操作：{other}"),
        }
        g.action_log.push(format!("window:{op}:{title}"));
        Ok(format!("[mock] 已对窗口 '{title}' 执行 {op}"))
    }

    fn mouse_action(&self, action: &MouseAction) -> Result<String> {
        self.mouse_action_in_rect(action, None)
    }

    fn mouse_action_in_rect(&self, action: &MouseAction, target_rect: Option<Rect>) -> Result<String> {
        let msg = self.input.execute_mouse(action, self.virtual_screen_bounds()?, target_rect)?;
        if let Ok(mut g) = self.state.lock() {
            g.action_log.push(msg.clone());
        }
        Ok(msg)
    }

    fn keyboard_action(&self, action: &KeyboardAction) -> Result<String> {
        let msg = self.input.execute_keyboard(action)?;
        if let Ok(mut g) = self.state.lock() {
            g.action_log.push(msg.clone());
        }
        Ok(msg)
    }

    fn set_human_lock(&self, locked: bool) {
        self.input.set_human_lock(locked);
    }

    fn input_status(&self) -> Value {
        self.input.status_json()
    }

    fn set_input_profile(&self, profile: &str, backend: Option<&str>) -> Result<Value> {
        self.input.set_profile(profile, backend)
    }

    fn software_manage(&self, action: &SoftwareAction) -> Result<Value> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        match action.action.as_str() {
            "list" => {
                let q = action.query.as_deref().unwrap_or("").to_ascii_lowercase();
                let pkgs: Vec<Value> = g
                    .installed
                    .iter()
                    .filter(|(id, _)| q.is_empty() || id.to_ascii_lowercase().contains(&q))
                    .map(|(id, ver)| json!({"package_id": id, "version": ver}))
                    .collect();
                Ok(json!({"backend": "mock-winget", "action": "list", "packages": pkgs}))
            }
            "search" => Ok(json!({
                "backend": "mock-winget",
                "action": "search",
                "query": action.query.as_deref().unwrap_or("").trim(),
                "candidates": [
                    {"package_id": "Microsoft.VisualStudioCode", "name": "Visual Studio Code", "version": "1.96.0"},
                    {"package_id": "7zip.7zip", "name": "7-Zip", "version": "24.09"}
                ]
            })),
            "install" | "upgrade" => {
                let pkg = action.package_id.as_deref().context("必须提供 package_id")?;
                validate_package_id(pkg)?;
                if !g.installed.iter().any(|(id, _)| id == pkg) {
                    g.installed.push((pkg.to_string(), "latest".to_string()));
                }
                Ok(json!({"backend": "mock-winget", "action": action.action, "package_id": pkg, "installed": true}))
            }
            "uninstall" => {
                let pkg = action.package_id.as_deref().context("必须提供 package_id")?;
                validate_package_id(pkg)?;
                g.installed.retain(|(id, _)| id != pkg);
                Ok(json!({"backend": "mock-winget", "action": "uninstall", "package_id": pkg, "removed": true}))
            }
            other => bail!("不支持的软件管理操作：{other}"),
        }
    }

    fn shell_exec(&self, command: &str, cwd: Option<&Path>, timeout_secs: u64) -> Result<ShellOutput> {
        #[cfg(target_os = "windows")]
        let mut cmd = {
            let wrapped = format!(
                "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); $OutputEncoding = [Console]::OutputEncoding; {command}"
            );
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &wrapped]);
            c
        };
        #[cfg(not(target_os = "windows"))]
        let mut cmd = {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", command]);
            c
        };
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        exec_command_with_timeout(cmd, timeout_secs.clamp(2, 120), "shell")
    }
}
