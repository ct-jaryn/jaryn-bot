use super::ffi;
use anyhow::{bail, Context, Result};
use bot_core::{Rect, WindowInfo};
use std::path::Path;

struct EnumCtx {
    fg: ffi::Hwnd,
    items: Vec<WindowInfo>,
}

fn query_process_name(hwnd: ffi::Hwnd) -> String {
    unsafe {
        let mut pid: u32 = 0;
        ffi::GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return "win32".to_string();
        }
        let handle = ffi::OpenProcess(ffi::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return format!("pid:{pid}");
        }
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = ffi::QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        ffi::CloseHandle(handle);
        if ok == 0 || len == 0 {
            return format!("pid:{pid}");
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or(full)
    }
}

unsafe extern "system" fn enum_cb(hwnd: ffi::Hwnd, l_param: isize) -> i32 {
    if ffi::IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut buf = [0u16; 256];
    let len = ffi::GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
    if title.is_empty() {
        return 1;
    }
    let mut wr = ffi::WinRect::default();
    if ffi::GetWindowRect(hwnd, &mut wr) == 0 {
        return 1;
    }
    let (w, h) = (wr.right - wr.left, wr.bottom - wr.top);
    if w <= 10 || h <= 10 {
        return 1;
    }
    let ctx = &mut *(l_param as *mut EnumCtx);
    ctx.items.push(WindowInfo {
        handle: format!("0x{:x}", hwnd as usize),
        title,
        process_name: query_process_name(hwnd),
        rect: Rect { x: wr.left, y: wr.top, width: w, height: h },
        active: hwnd == ctx.fg,
    });
    1
}

pub(super) fn list_windows() -> Result<Vec<WindowInfo>> {
    let mut ctx = EnumCtx {
        fg: unsafe { ffi::GetForegroundWindow() },
        items: Vec::new(),
    };
    unsafe {
        ffi::EnumWindows(enum_cb, (&mut ctx as *mut EnumCtx) as isize);
    }
    Ok(ctx.items)
}

pub(super) fn manage_window(query: &str, op: &str, rect: Option<Rect>) -> Result<String> {
    let q = query.trim().to_ascii_lowercase();
    let found = list_windows()?
        .into_iter()
        .find(|w| {
            w.handle.to_ascii_lowercase() == q
                || w.title.to_ascii_lowercase().contains(&q)
                || w.process_name.to_ascii_lowercase().contains(&q)
        })
        .with_context(|| format!("未找到匹配窗口：{query}"))?;
    let addr = usize::from_str_radix(found.handle.trim_start_matches("0x"), 16)
        .context("解析窗口句柄失败")?;
    let hwnd = addr as ffi::Hwnd;
    unsafe {
        match op {
            "focus" | "activate" => {
                ffi::ShowWindow(hwnd, ffi::SW_RESTORE);
                ffi::SetForegroundWindow(hwnd);
            }
            "maximize" => {
                ffi::ShowWindow(hwnd, ffi::SW_MAXIMIZE);
            }
            "minimize" => {
                ffi::ShowWindow(hwnd, ffi::SW_MINIMIZE);
            }
            "move" => {
                let r = rect.context("move 操作必须提供 rect")?;
                ffi::MoveWindow(hwnd, r.x, r.y, r.width, r.height, 1);
            }
            "close" => {
                ffi::PostMessageW(hwnd, ffi::WM_CLOSE, 0, 0);
            }
            _ => bail!("不支持的窗口操作：{op}"),
        }
    }
    Ok(format!("已对窗口 '{}' ({}) 执行 {}", found.title, found.process_name, op))
}
