use super::{ffi, input::Win32SendInputBackend};
use crate::{
    input_backend::{InputBackend, InputBackendCaps, MouseBtn},
    vhid_protocol::{
        normalize_hid_abs, vk_to_hid_modifier_bit, vk_to_hid_usage, VhidAbsMouseReport,
        VhidDriverStatus, VhidKeyboardReport, VhidRelMouseReport, BZVHID_DOS_DEVICE_PATH,
        IOCTL_BZVHID_GET_STATUS, IOCTL_BZVHID_RELEASE_ALL, IOCTL_BZVHID_SUBMIT_REPORT,
        REPORT_ID_ABS_MOUSE, REPORT_ID_KEYBOARD, REPORT_ID_REL_MOUSE,
    },
};
use anyhow::{ensure, Result};
use bot_core::Rect;
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    mem::size_of,
    ptr,
    sync::Mutex,
};

struct VhidHandle(ffi::Handle);
unsafe impl Send for VhidHandle {}

impl Drop for VhidHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != ffi::INVALID_HANDLE_VALUE {
            unsafe {
                let mut ret = 0u32;
                let _ = ffi::DeviceIoControl(
                    self.0,
                    IOCTL_BZVHID_RELEASE_ALL,
                    ptr::null(),
                    0,
                    ptr::null_mut(),
                    0,
                    &mut ret,
                    ptr::null_mut(),
                );
                ffi::CloseHandle(self.0);
            }
        }
    }
}

#[derive(Default)]
struct HidReportState {
    buttons: u8,
    modifiers: u8,
    keys: [u8; 6],
}

/// Level 1 纯软件全虚拟化硬件级 HID 后端：对接 `drivers/bz-vhid` UMDF2 VHF 驱动；
/// 英文/快捷键/鼠标 100% 走虚拟 USB HID 报告，中文 Unicode 借助辅助通道避免系统 IME 错乱。
pub struct VirtualHidVhfBackend {
    handle: Mutex<VhidHandle>,
    state: Mutex<HidReportState>,
    unicode_aux: Win32SendInputBackend,
}

impl VirtualHidVhfBackend {
    /// 尝试打开已安装的 `bz-vhid` UMDF2 驱动设备；未安装或未启动时返回 `None` 供静默降级 Level 0。
    pub fn try_open() -> Option<Self> {
        let wide: Vec<u16> = BZVHID_DOS_DEVICE_PATH.encode_utf16().chain(std::iter::once(0)).collect();
        let h = unsafe {
            ffi::CreateFileW(
                wide.as_ptr(),
                ffi::GENERIC_READ | ffi::GENERIC_WRITE,
                ffi::FILE_SHARE_READ | ffi::FILE_SHARE_WRITE,
                ptr::null_mut(),
                ffi::OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if h.is_null() || h == ffi::INVALID_HANDLE_VALUE {
            return None;
        }
        Some(Self {
            handle: Mutex::new(VhidHandle(h)),
            state: Mutex::new(HidReportState::default()),
            unicode_aux: Win32SendInputBackend::new(),
        })
    }

    fn submit_bytes(&self, payload: &[u8]) -> Result<()> {
        let g = self.handle.lock().map_err(|_| anyhow::anyhow!("VHF 锁损坏"))?;
        let mut returned = 0u32;
        let ok = unsafe {
            ffi::DeviceIoControl(
                g.0,
                IOCTL_BZVHID_SUBMIT_REPORT,
                payload.as_ptr().cast::<c_void>(),
                payload.len() as u32,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        ensure!(ok != 0, "bz-vhid IOCTL_BZVHID_SUBMIT_REPORT 失败");
        Ok(())
    }

    fn query_driver_status(&self) -> Option<VhidDriverStatus> {
        let g = self.handle.lock().ok()?;
        let mut st = VhidDriverStatus::default();
        let mut returned = 0u32;
        let ok = unsafe {
            ffi::DeviceIoControl(
                g.0,
                IOCTL_BZVHID_GET_STATUS,
                ptr::null(),
                0,
                (&mut st as *mut VhidDriverStatus).cast::<c_void>(),
                size_of::<VhidDriverStatus>() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        (ok != 0).then_some(st)
    }
}

fn struct_as_bytes<T: Copy>(val: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts((val as *const T).cast::<u8>(), size_of::<T>()) }
}

impl InputBackend for VirtualHidVhfBackend {
    fn caps(&self) -> InputBackendCaps {
        InputBackendCaps {
            name: "virtual-hid-vhf",
            level: 1,
            is_hardware_level: true,
            supports_unicode: true,
            supports_rel_mouse: true,
            supports_abs_mouse: true,
        }
    }

    fn cursor_pos(&self) -> Result<(i32, i32)> {
        self.unicode_aux.cursor_pos()
    }

    fn move_abs(&self, x: i32, y: i32, bounds: Rect) -> Result<()> {
        let (hx, hy) = normalize_hid_abs(x, y, bounds);
        let buttons = self.state.lock().map_err(|_| anyhow::anyhow!("状态锁损坏"))?.buttons;
        let report = VhidAbsMouseReport { report_id: REPORT_ID_ABS_MOUSE, buttons, x: hx, y: hy };
        self.submit_bytes(struct_as_bytes(&report))
    }

    fn move_rel(&self, dx: i32, dy: i32) -> Result<()> {
        let buttons = self.state.lock().map_err(|_| anyhow::anyhow!("状态锁损坏"))?.buttons;
        let report = VhidRelMouseReport {
            report_id: REPORT_ID_REL_MOUSE,
            buttons,
            dx: dx.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            dy: dy.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            wheel: 0,
            hwheel: 0,
        };
        self.submit_bytes(struct_as_bytes(&report))
    }

    fn mouse_button(&self, btn: MouseBtn, down: bool) -> Result<()> {
        let bit = match btn {
            MouseBtn::Left => 0x01,
            MouseBtn::Right => 0x02,
            MouseBtn::Middle => 0x04,
        };
        let buttons = {
            let mut st = self.state.lock().map_err(|_| anyhow::anyhow!("状态锁损坏"))?;
            if down {
                st.buttons |= bit;
            } else {
                st.buttons &= !bit;
            }
            st.buttons
        };
        let report = VhidRelMouseReport { report_id: REPORT_ID_REL_MOUSE, buttons, ..Default::default() };
        self.submit_bytes(struct_as_bytes(&report))
    }

    fn scroll_wheel(&self, delta: i32) -> Result<()> {
        let buttons = self.state.lock().map_err(|_| anyhow::anyhow!("状态锁损坏"))?.buttons;
        let notches = (delta / 120).clamp(-127, 127) as i8;
        let wheel = if notches == 0 && delta != 0 { if delta > 0 { 1 } else { -1 } } else { notches };
        let report = VhidRelMouseReport { report_id: REPORT_ID_REL_MOUSE, buttons, wheel, ..Default::default() };
        self.submit_bytes(struct_as_bytes(&report))
    }

    fn key_vk(&self, vk: u16, down: bool) -> Result<()> {
        let report = {
            let mut st = self.state.lock().map_err(|_| anyhow::anyhow!("状态锁损坏"))?;
            if let Some(mbit) = vk_to_hid_modifier_bit(vk) {
                if down {
                    st.modifiers |= mbit;
                } else {
                    st.modifiers &= !mbit;
                }
            } else if let Some(usage) = vk_to_hid_usage(vk) {
                if down {
                    if !st.keys.contains(&usage) {
                        if let Some(slot) = st.keys.iter_mut().find(|k| **k == 0) {
                            *slot = usage;
                        }
                    }
                } else {
                    for slot in &mut st.keys {
                        if *slot == usage {
                            *slot = 0;
                        }
                    }
                }
            } else {
                drop(st);
                return self.unicode_aux.key_vk(vk, down);
            }
            VhidKeyboardReport {
                report_id: REPORT_ID_KEYBOARD,
                modifiers: st.modifiers,
                reserved: 0,
                keycodes: st.keys,
            }
        };
        self.submit_bytes(struct_as_bytes(&report))
    }

    fn key_unicode(&self, ch: char) -> Result<()> {
        self.unicode_aux.key_unicode(ch)
    }

    fn paste_clipboard_text(&self, text: &str) -> Result<()> {
        self.unicode_aux.paste_clipboard_text(text)
    }

    fn release_all(&self) -> Result<()> {
        if let Ok(mut st) = self.state.lock() {
            *st = HidReportState::default();
        }
        let g = self.handle.lock().map_err(|_| anyhow::anyhow!("VHF 锁损坏"))?;
        let mut returned = 0u32;
        let _ = unsafe {
            ffi::DeviceIoControl(
                g.0,
                IOCTL_BZVHID_RELEASE_ALL,
                ptr::null(),
                0,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        let _ = self.unicode_aux.release_all();
        Ok(())
    }

    fn health_json(&self) -> Value {
        let mut base = json!({
            "name": "virtual-hid-vhf",
            "level": 1,
            "is_hardware_level": true,
            "device_path": BZVHID_DOS_DEVICE_PATH
        });
        if let Some(st) = self.query_driver_status() {
            base["driver_version"] = json!(format!("{}.{}", st.version_major, st.version_minor));
            base["submitted_frames"] = json!(st.submitted_frames);
            base["watchdog_resets"] = json!(st.watchdog_resets);
        }
        base
    }
}
