use super::ffi;
use crate::driver::{map_key_to_vk, normalize_virtual_desktop_coord};
use anyhow::{bail, ensure, Context, Result};
use bot_core::{KeyboardAction, MouseAction, Rect};
use std::{mem::size_of, ptr, thread, time::Duration};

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

pub(super) fn mouse_action(bounds: Rect, action: &MouseAction) -> Result<String> {
    let abs = ffi::MOUSEEVENTF_ABSOLUTE | ffi::MOUSEEVENTF_VIRTUALDESK;
    match action.action.as_str() {
        "move" => {
            let (nx, ny) = norm_pt(action.x, action.y, bounds)?;
            send_inputs(&[mouse_ev(nx, ny, 0, abs | ffi::MOUSEEVENTF_MOVE)])?;
            Ok(format!("鼠标已移动至 ({:?}, {:?})", action.x, action.y))
        }
        "click" => {
            let (nx, ny) = norm_pt(action.x, action.y, bounds)?;
            send_click(nx, ny, abs, ffi::MOUSEEVENTF_LEFTDOWN, ffi::MOUSEEVENTF_LEFTUP)?;
            Ok(format!("已在 ({:?}, {:?}) 单击左键", action.x, action.y))
        }
        "double_click" => {
            let (nx, ny) = norm_pt(action.x, action.y, bounds)?;
            send_click(nx, ny, abs, ffi::MOUSEEVENTF_LEFTDOWN, ffi::MOUSEEVENTF_LEFTUP)?;
            thread::sleep(Duration::from_millis(60));
            send_click(nx, ny, abs, ffi::MOUSEEVENTF_LEFTDOWN, ffi::MOUSEEVENTF_LEFTUP)?;
            Ok(format!("已在 ({:?}, {:?}) 双击左键", action.x, action.y))
        }
        "right_click" => {
            let (nx, ny) = norm_pt(action.x, action.y, bounds)?;
            send_click(nx, ny, abs, ffi::MOUSEEVENTF_RIGHTDOWN, ffi::MOUSEEVENTF_RIGHTUP)?;
            Ok(format!("已在 ({:?}, {:?}) 单击右键", action.x, action.y))
        }
        "drag" => send_drag(bounds, action, abs),
        "scroll" => {
            let delta = action.delta_y.unwrap_or(-360);
            send_inputs(&[mouse_ev(0, 0, delta as u32, ffi::MOUSEEVENTF_WHEEL)])?;
            Ok(format!("已滚动鼠标滚轮 delta={delta}"))
        }
        other => bail!("不支持的鼠标操作：{other}"),
    }
}

fn norm_pt(x: Option<i32>, y: Option<i32>, bounds: Rect) -> Result<(i32, i32)> {
    Ok(normalize_virtual_desktop_coord(
        x.context("缺少 x 坐标")?,
        y.context("缺少 y 坐标")?,
        bounds,
    ))
}

fn send_click(nx: i32, ny: i32, abs: u32, down: u32, up: u32) -> Result<()> {
    send_inputs(&[
        mouse_ev(nx, ny, 0, abs | ffi::MOUSEEVENTF_MOVE),
        mouse_ev(nx, ny, 0, abs | down),
        mouse_ev(nx, ny, 0, abs | up),
    ])
}

fn send_drag(bounds: Rect, action: &MouseAction, abs: u32) -> Result<String> {
    let (nx1, ny1) = norm_pt(action.x, action.y, bounds)?;
    let (nx2, ny2) = norm_pt(action.to_x, action.to_y, bounds)?;
    send_inputs(&[
        mouse_ev(nx1, ny1, 0, abs | ffi::MOUSEEVENTF_MOVE),
        mouse_ev(nx1, ny1, 0, abs | ffi::MOUSEEVENTF_LEFTDOWN),
    ])?;
    thread::sleep(Duration::from_millis(80));
    send_inputs(&[
        mouse_ev(nx2, ny2, 0, abs | ffi::MOUSEEVENTF_MOVE),
        mouse_ev(nx2, ny2, 0, abs | ffi::MOUSEEVENTF_LEFTUP),
    ])?;
    Ok(format!("已从 ({:?},{:?}) 拖拽至 ({:?},{:?})", action.x, action.y, action.to_x, action.to_y))
}

pub(super) fn keyboard_action(action: &KeyboardAction) -> Result<String> {
    match action.action.as_str() {
        "type_text" => {
            let text = action.text.as_deref().unwrap_or("");
            // Bot 2.0 双通道中文输入：非密文长文本/多行优先剪贴板原子粘贴；no_clipboard=true（Vault 盲填）强制直走 Unicode 防剪贴板留痕
            if !action.no_clipboard
                && (text.chars().count() > 64 || text.contains('\n'))
                && paste_via_clipboard(text).is_ok()
            {
                return Ok(format!("已通过剪贴板安全通道粘贴 {} 个字符", text.chars().count()));
            }
            type_unicode_chars(text)?;
            Ok(format!("已通过 Unicode 通道输入 {} 个字符", text.chars().count()))
        }
        "hotkey" | "key_press" => send_hotkey(&action.keys),
        other => bail!("不支持的键盘操作：{other}"),
    }
}

fn type_unicode_chars(text: &str) -> Result<()> {
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        inputs.push(key_ev(0, unit, ffi::KEYEVENTF_UNICODE));
        inputs.push(key_ev(0, unit, ffi::KEYEVENTF_UNICODE | ffi::KEYEVENTF_KEYUP));
    }
    send_inputs(&inputs)
}

fn send_hotkey(keys: &[String]) -> Result<String> {
    ensure!(!keys.is_empty(), "keys 不能为空");
    let mut vks = Vec::with_capacity(keys.len());
    for k in keys {
        vks.push(map_key_to_vk(k).with_context(|| format!("未知虚拟键名：{k}"))?);
    }
    let mut inputs = Vec::with_capacity(vks.len() * 2);
    for &vk in &vks {
        inputs.push(key_ev(vk, 0, 0));
    }
    for &vk in vks.iter().rev() {
        inputs.push(key_ev(vk, 0, ffi::KEYEVENTF_KEYUP));
    }
    send_inputs(&inputs)?;
    Ok(format!("已发送按键组合 {keys:?}"))
}

fn paste_via_clipboard(text: &str) -> Result<()> {
    let prev = read_clipboard_utf16();
    write_clipboard_utf16(text)?;
    let paste_res = send_hotkey(&["ctrl".to_string(), "v".to_string()]);
    thread::sleep(Duration::from_millis(50));
    if let Some(old) = prev {
        let _ = write_clipboard_utf16(&old);
    }
    paste_res.map(|_| ())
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
