use anyhow::Result;
use bot_core::Rect;
use serde_json::{json, Value};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseBtn {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug)]
pub struct InputBackendCaps {
    pub name: &'static str,
    pub level: u8,
    pub is_hardware_level: bool,
    pub supports_unicode: bool,
    pub supports_rel_mouse: bool,
    pub supports_abs_mouse: bool,
}

/// 三层统一底层键鼠注入抽象：
/// - Level 0: `Win32SendInputBackend`（零驱动开箱即用）
/// - Level 1: `VirtualHidVhfBackend`（UMDF2 VHF 纯软件虚拟 HID 硬件设备）
/// - Level 2: 外部物理 USB/BLE HID 扩展预留
pub trait InputBackend: Send + Sync {
    fn caps(&self) -> InputBackendCaps;
    fn cursor_pos(&self) -> Result<(i32, i32)>;
    fn move_abs(&self, x: i32, y: i32, bounds: Rect) -> Result<()>;
    fn move_rel(&self, dx: i32, dy: i32) -> Result<()>;
    fn mouse_button(&self, btn: MouseBtn, down: bool) -> Result<()>;
    fn scroll_wheel(&self, delta: i32) -> Result<()>;
    fn key_vk(&self, vk: u16, down: bool) -> Result<()>;
    fn key_unicode(&self, ch: char) -> Result<()>;
    fn paste_clipboard_text(&self, text: &str) -> Result<()>;
    fn release_all(&self) -> Result<()>;

    fn health_json(&self) -> Value {
        let c = self.caps();
        json!({
            "name": c.name,
            "level": c.level,
            "is_hardware_level": c.is_hardware_level,
            "supports_unicode": c.supports_unicode,
            "supports_rel_mouse": c.supports_rel_mouse,
            "supports_abs_mouse": c.supports_abs_mouse
        })
    }
}

/// 跨平台可记录仿真后端：用于非 Windows 开发、Mock 驱动以及拟人动力学统计回归测试。
pub struct MockInputBackend {
    state: Mutex<MockInputState>,
}

#[derive(Default)]
pub struct MockInputState {
    pub cursor: (i32, i32),
    pub move_points: Vec<(i32, i32)>,
    pub events: Vec<String>,
    pub clipboard_pastes: usize,
    pub release_all_count: usize,
    pub held_buttons: usize,
    pub held_keys: usize,
}

pub struct MockInputSnapshot {
    pub move_points: Vec<(i32, i32)>,
    pub clipboard_pastes: usize,
    pub release_all_count: usize,
    pub held_buttons: usize,
    pub held_keys: usize,
}

impl MockInputBackend {
    pub fn new(start_x: i32, start_y: i32) -> Self {
        Self {
            state: Mutex::new(MockInputState {
                cursor: (start_x, start_y),
                ..Default::default()
            }),
        }
    }

    pub fn snapshot(&self) -> MockInputSnapshot {
        let g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        MockInputSnapshot {
            move_points: g.move_points.clone(),
            clipboard_pastes: g.clipboard_pastes,
            release_all_count: g.release_all_count,
            held_buttons: g.held_buttons,
            held_keys: g.held_keys,
        }
    }

    pub fn clear_trace(&self) {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        g.move_points.clear();
        g.events.clear();
        g.clipboard_pastes = 0;
        g.release_all_count = 0;
    }
}

impl InputBackend for MockInputBackend {
    fn caps(&self) -> InputBackendCaps {
        InputBackendCaps {
            name: "mock-input-backend",
            level: 0,
            is_hardware_level: false,
            supports_unicode: true,
            supports_rel_mouse: true,
            supports_abs_mouse: true,
        }
    }

    fn cursor_pos(&self) -> Result<(i32, i32)> {
        Ok(self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?.cursor)
    }

    fn move_abs(&self, x: i32, y: i32, _: Rect) -> Result<()> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        g.cursor = (x, y);
        g.move_points.push((x, y));
        Ok(())
    }

    fn move_rel(&self, dx: i32, dy: i32) -> Result<()> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        g.cursor.0 += dx;
        g.cursor.1 += dy;
        let pt = g.cursor;
        g.move_points.push(pt);
        Ok(())
    }

    fn mouse_button(&self, btn: MouseBtn, down: bool) -> Result<()> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        if down {
            g.held_buttons += 1;
        } else {
            g.held_buttons = g.held_buttons.saturating_sub(1);
        }
        g.events.push(format!("btn:{btn:?}:{down}"));
        Ok(())
    }

    fn scroll_wheel(&self, delta: i32) -> Result<()> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        g.events.push(format!("wheel:{delta}"));
        Ok(())
    }

    fn key_vk(&self, vk: u16, down: bool) -> Result<()> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        if down {
            g.held_keys += 1;
        } else {
            g.held_keys = g.held_keys.saturating_sub(1);
        }
        g.events.push(format!("vk:{vk}:{down}"));
        Ok(())
    }

    fn key_unicode(&self, ch: char) -> Result<()> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        g.events.push(format!("u:{}", ch as u32));
        Ok(())
    }

    fn paste_clipboard_text(&self, text: &str) -> Result<()> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        g.clipboard_pastes += 1;
        g.events.push(format!("paste:{}", text.chars().count()));
        Ok(())
    }

    fn release_all(&self) -> Result<()> {
        let mut g = self.state.lock().map_err(|_| anyhow::anyhow!("锁损坏"))?;
        g.held_buttons = 0;
        g.held_keys = 0;
        g.release_all_count += 1;
        g.events.push("release_all".into());
        Ok(())
    }
}
