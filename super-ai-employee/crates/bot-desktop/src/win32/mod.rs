mod capture;
mod ffi;
mod input;
mod shell;
mod software;
mod uia;
mod window;

use crate::{driver::DesktopDriver, som::RgbImage};
use anyhow::{ensure, Result};
use bot_core::{
    KeyboardAction, MouseAction, Rect, ShellOutput, SoftwareAction, UiElement, WindowInfo,
};
use serde_json::{json, Value};
use std::{mem::transmute, path::Path};

/// 正式 Windows 桌面原生驱动（Per-Monitor DPI v2 + Session 0 自检 + 8 子模块）。
pub struct Win32DesktopDriver {
    dpi_mode: &'static str,
}

impl Win32DesktopDriver {
    pub fn new() -> Self {
        let dpi_mode = enable_best_dpi_awareness();
        Self { dpi_mode }
    }
}

impl Default for Win32DesktopDriver {
    fn default() -> Self {
        Self::new()
    }
}

/// 优先动态启用 Per-Monitor DPI Awareness v2 (-4)，兼容旧版系统自动回退 `SetProcessDPIAware`。
fn enable_best_dpi_awareness() -> &'static str {
    unsafe {
        let mod_name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
        let hmod = ffi::GetModuleHandleW(mod_name.as_ptr());
        if !hmod.is_null() {
            let proc = ffi::GetProcAddress(hmod, c"SetProcessDpiAwarenessContext".as_ptr().cast::<u8>());
            if !proc.is_null() {
                let func = transmute::<*const std::ffi::c_void, unsafe extern "system" fn(isize) -> i32>(proc);
                if func(-4isize) != 0 {
                    return "per-monitor-v2";
                }
            }
        }
        let _ = ffi::SetProcessDPIAware();
        "system-dpi-aware"
    }
}

fn current_session_id() -> Option<u32> {
    unsafe {
        let pid = ffi::GetCurrentProcessId();
        let mut sid: u32 = 0;
        if ffi::ProcessIdToSessionId(pid, &mut sid) != 0 {
            Some(sid)
        } else {
            None
        }
    }
}

impl DesktopDriver for Win32DesktopDriver {
    fn backend_name(&self) -> &'static str {
        "windows-win32-uia"
    }

    fn session_health(&self) -> Value {
        let sid = current_session_id();
        let ok = sid.is_some_and(|s| s != 0);
        json!({
            "session_id": sid,
            "interactive_desktop_ok": ok,
            "dpi_awareness": self.dpi_mode,
            "warning": if ok { "" } else { "检测到 Session 0 无头会话，BitBlt 与 SendInput 可能失效，请在交互式桌面启动" }
        })
    }

    fn virtual_screen_bounds(&self) -> Result<Rect> {
        unsafe {
            let x = ffi::GetSystemMetrics(ffi::SM_XVIRTUALSCREEN);
            let y = ffi::GetSystemMetrics(ffi::SM_YVIRTUALSCREEN);
            let width = ffi::GetSystemMetrics(ffi::SM_CXVIRTUALSCREEN);
            let height = ffi::GetSystemMetrics(ffi::SM_CYVIRTUALSCREEN);
            ensure!(
                width > 0 && height > 0,
                "无法读取 Windows 虚拟桌面尺寸（请确认运行在交互式桌面会话而非 Session 0）"
            );
            Ok(Rect { x, y, width, height })
        }
    }

    fn capture_screen(&self) -> Result<RgbImage> {
        capture::capture_rect(self.virtual_screen_bounds()?)
    }

    fn capture_region(&self, rect: Rect) -> Result<RgbImage> {
        capture::capture_rect(rect)
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        window::list_windows()
    }

    fn inspect_active_ui_elements(&self, max_elements: usize) -> Result<Vec<UiElement>> {
        uia::inspect_focused_window(max_elements)
    }

    fn manage_window(&self, query: &str, op: &str, rect: Option<Rect>) -> Result<String> {
        window::manage_window(query, op, rect)
    }

    fn mouse_action(&self, action: &MouseAction) -> Result<String> {
        input::mouse_action(self.virtual_screen_bounds()?, action)
    }

    fn keyboard_action(&self, action: &KeyboardAction) -> Result<String> {
        input::keyboard_action(action)
    }

    fn software_manage(&self, action: &SoftwareAction) -> Result<Value> {
        software::run_winget(action)
    }

    fn shell_exec(&self, command: &str, cwd: Option<&Path>, timeout_secs: u64) -> Result<ShellOutput> {
        shell::run_powershell(command, cwd, timeout_secs)
    }
}
