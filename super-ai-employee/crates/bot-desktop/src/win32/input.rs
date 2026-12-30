use super::ffi;
use crate::{
    driver::normalize_virtual_desktop_coord,
    input_backend::{InputBackend, InputBackendCaps, MouseBtn},
};
use anyhow::{bail, ensure, Result};
use bot_core::Rect;
use std::{mem::size_of, ptr, thread, time::Duration};

/// Level 0 原子输入后端：封装 Win32 `SendInput` + 硬件扫描码映射 + 剪贴板安全通道 + 紧急全键释放。
pub struct Win32SendInputBackend;

impl Win32SendInputBackend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for Win32SendInputBackend {
    fn default() -> Self {
        Self::new()
    }
}

fn send_inputs(inputs: &[ffi::Input]) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe {
        ffi::SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<ffi::Input>() as i32)
    };
    ensure!(
        sent as usize == inputs.len(),
        "Win32 SendInput 仅成功注入 {sent}/{} 条输入（可能处于锁屏/UAC 提权窗口或 Session 0）",
        inputs.len()
    );
    Ok(())
}

fn mouse_ev(dx: i32, dy: i32, data: u32, flags: u32) -> ffi::Input {
    ffi::Input {
        r#type: ffi::INPUT_MOUSE,
        u: ffi::InputUnion {
            mi: ffi::MouseInput { dx, dy, mouse_data: data, dw_flags: flags, time: 0, dw_extra_info: 0 },
        },
    }
}

fn key_ev(vk: u16, scan: u16, flags: u32) -> ffi::Input {
    ffi::Input {
        r#type: ffi::INPUT_KEYBOARD,
        u: ffi::InputUnion {
            ki: ffi::KeybdInput { w_vk: vk, w_scan: scan, dw_flags: flags, time: 0, dw_extra_info: 0 },
        },
    }
}

impl InputBackend for Win32SendInputBackend {
    fn caps(&self) -> InputBackendCaps {
        InputBackendCaps {
            name: "win32-sendinput",
            level: 0,
            is_hardware_level: false,
            supports_unicode: true,
            supports_rel_mouse: true,
            supports_abs_mouse: true,
        }
    }

    fn cursor_pos(&self) -> Result<(i32, i32)> {
        let mut pt = ffi::Point::default();
        let ok = unsafe { ffi::GetCursorPos(&mut pt) };
        ensure!(ok != 0, "GetCursorPos 失败");
        Ok((pt.x, pt.y))
    }

    fn move_abs(&self, x: i32, y: i32, bounds: Rect) -> Result<()> {
        let (nx, ny) = normalize_virtual_desktop_coord(x, y, bounds);
        let flags = ffi::MOUSEEVENTF_ABSOLUTE | ffi::MOUSEEVENTF_VIRTUALDESK | ffi::MOUSEEVENTF_MOVE;
        send_inputs(&[mouse_ev(nx, ny, 0, flags)])
    }

    fn move_rel(&self, dx: i32, dy: i32) -> Result<()> {
        send_inputs(&[mouse_ev(dx, dy, 0, ffi::MOUSEEVENTF_MOVE)])
    }

    fn mouse_button(&self, btn: MouseBtn, down: bool) -> Result<()> {
        let flag = match (btn, down) {
            (MouseBtn::Left, true) => ffi::MOUSEEVENTF_LEFTDOWN,
            (MouseBtn::Left, false) => ffi::MOUSEEVENTF_LEFTUP,
            (MouseBtn::Right, true) => ffi::MOUSEEVENTF_RIGHTDOWN,
            (MouseBtn::Right, false) => ffi::MOUSEEVENTF_RIGHTUP,
            (MouseBtn::Middle, true) => ffi::MOUSEEVENTF_MIDDLEDOWN,
            (MouseBtn::Middle, false) => ffi::MOUSEEVENTF_MIDDLEUP,
        };
        send_inputs(&[mouse_ev(0, 0, 0, flag)])
    }

    fn scroll_wheel(&self, delta: i32) -> Result<()> {
        send_inputs(&[mouse_ev(0, 0, delta as u32, ffi::MOUSEEVENTF_WHEEL)])
    }

    fn key_vk(&self, vk: u16, down: bool) -> Result<()> {
        let scan = unsafe { ffi::MapVirtualKeyW(vk as u32, ffi::MAPVK_VK_TO_VSC) as u16 };
        let mut flags = if down { 0 } else { ffi::KEYEVENTF_KEYUP };
        if scan != 0 {
            flags |= ffi::KEYEVENTF_SCANCODE;
        }
        send_inputs(&[key_ev(vk, scan, flags)])
    }

    fn key_unicode(&self, ch: char) -> Result<()> {
        let mut buf = [0u16; 2];
        let units = ch.encode_utf16(&mut buf);
        let mut inputs = Vec::with_capacity(units.len() * 2);
        for &u in units.iter() {
            inputs.push(key_ev(0, u, ffi::KEYEVENTF_UNICODE));
            inputs.push(key_ev(0, u, ffi::KEYEVENTF_UNICODE | ffi::KEYEVENTF_KEYUP));
        }
        send_inputs(&inputs)
    }

    fn paste_clipboard_text(&self, text: &str) -> Result<()> {
        let prev = read_clipboard_utf16();
        write_clipboard_utf16(text)?;
        let res = send_inputs(&[
            key_ev(0x11, 0, 0),
            key_ev(0x56, 0, 0),
            key_ev(0x56, 0, ffi::KEYEVENTF_KEYUP),
            key_ev(0x11, 0, ffi::KEYEVENTF_KEYUP),
        ]);
        thread::sleep(Duration::from_millis(50));
        if let Some(old) = prev {
            let _ = write_clipboard_utf16(&old);
        }
        res
    }

    fn release_all(&self) -> Result<()> {
        let mut inputs = vec![
            mouse_ev(0, 0, 0, ffi::MOUSEEVENTF_LEFTUP),
            mouse_ev(0, 0, 0, ffi::MOUSEEVENTF_RIGHTUP),
            mouse_ev(0, 0, 0, ffi::MOUSEEVENTF_MIDDLEUP),
        ];
        for vk in [0x10u16, 0x11, 0x12, 0x5B, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5] {
            inputs.push(key_ev(vk, 0, ffi::KEYEVENTF_KEYUP));
        }
        let _ = send_inputs(&inputs);
        Ok(())
    }
}

fn read_clipboard_utf16() -> Option<String> {
    unsafe {
        if ffi::OpenClipboard(ptr::null_mut()) == 0 {
            return None;
        }
        let handle = ffi::GetClipboardData(ffi::CF_UNICODETEXT);
        let result = if !handle.is_null() {
            let locked = ffi::GlobalLock(handle) as *const u16;
            if !locked.is_null() {
                let mut len = 0usize;
                while *locked.add(len) != 0 && len < 65_536 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(locked, len);
                let s = String::from_utf16_lossy(slice);
                ffi::GlobalUnlock(handle);
                Some(s)
            } else {
                None
            }
        } else {
            None
        };
        ffi::CloseClipboard();
        result
    }
}

fn write_clipboard_utf16(text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * size_of::<u16>();
    unsafe {
        ensure!(ffi::OpenClipboard(ptr::null_mut()) != 0, "OpenClipboard 失败");
        ffi::EmptyClipboard();
        let hmem = ffi::GlobalAlloc(ffi::GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            ffi::CloseClipboard();
            bail!("GlobalAlloc 失败");
        }
        let dst = ffi::GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            ffi::GlobalFree(hmem);
            ffi::CloseClipboard();
            bail!("GlobalLock 失败");
        }
        ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        ffi::GlobalUnlock(hmem);
        if ffi::SetClipboardData(ffi::CF_UNICODETEXT, hmem).is_null() {
            ffi::GlobalFree(hmem);
            ffi::CloseClipboard();
            bail!("SetClipboardData 失败");
        }
        ffi::CloseClipboard();
    }
    Ok(())
}
