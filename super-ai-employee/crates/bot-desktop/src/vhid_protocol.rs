use bot_core::Rect;

/// UMDF2 VHF 虚拟复合 HID 设备接口 GUID（与 `drivers/bz-vhid/src/hid_descriptor.h` 一致）。
pub const BZVHID_DEVICE_INTERFACE_GUID: &str = "{7E9B4C20-5A12-4F8B-9C41-3D2A8B6F0E11}";
/// Windows 用户态符号链接路径（UMDF2 驱动注册的 SymbolicLink）。
pub const BZVHID_DOS_DEVICE_PATH: &str = r"\\.\BzVirtualHid";

pub const REPORT_ID_REL_MOUSE: u8 = 1;
pub const REPORT_ID_ABS_MOUSE: u8 = 2;
pub const REPORT_ID_KEYBOARD: u8 = 3;

pub const FILE_DEVICE_UNKNOWN: u32 = 0x0000_0022;
pub const METHOD_BUFFERED: u32 = 0;
pub const FILE_READ_ACCESS: u32 = 0x0001;
pub const FILE_WRITE_ACCESS: u32 = 0x0002;

pub const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

pub const IOCTL_BZVHID_SUBMIT_REPORT: u32 =
    ctl_code(FILE_DEVICE_UNKNOWN, 0x801, METHOD_BUFFERED, FILE_WRITE_ACCESS);
pub const IOCTL_BZVHID_RELEASE_ALL: u32 =
    ctl_code(FILE_DEVICE_UNKNOWN, 0x802, METHOD_BUFFERED, FILE_WRITE_ACCESS);
pub const IOCTL_BZVHID_HEARTBEAT: u32 =
    ctl_code(FILE_DEVICE_UNKNOWN, 0x803, METHOD_BUFFERED, FILE_WRITE_ACCESS);
pub const IOCTL_BZVHID_GET_STATUS: u32 =
    ctl_code(FILE_DEVICE_UNKNOWN, 0x804, METHOD_BUFFERED, FILE_READ_ACCESS);

/// Collection 1 (Report ID = 1): 相对鼠标报告（8 字节定长 ABI）。
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VhidRelMouseReport {
    pub report_id: u8,
    pub buttons: u8,
    pub dx: i16,
    pub dy: i16,
    pub wheel: i8,
    pub hwheel: i8,
}

/// Collection 2 (Report ID = 2): 绝对指针报告（6 字节定长 ABI，坐标 0..=32767）。
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VhidAbsMouseReport {
    pub report_id: u8,
    pub buttons: u8,
    pub x: u16,
    pub y: u16,
}

/// Collection 3 (Report ID = 3): 标准 6KRO USB HID 键盘报告（8 字节定长 ABI）。
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VhidKeyboardReport {
    pub report_id: u8,
    pub modifiers: u8,
    pub reserved: u8,
    pub keycodes: [u8; 6],
}

/// `IOCTL_BZVHID_GET_STATUS` 返回结构（与驱动 C 侧严格对齐）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VhidDriverStatus {
    pub version_major: u16,
    pub version_minor: u16,
    pub active_handles: u32,
    pub submitted_frames: u64,
    pub watchdog_resets: u32,
    pub reserved: u32,
}

/// 将虚拟桌面绝对像素坐标映射到 HID 绝对指针空间 `[0, 32767]`。
pub fn normalize_hid_abs(x: i32, y: i32, bounds: Rect) -> (u16, u16) {
    let w = bounds.width.max(2) - 1;
    let h = bounds.height.max(2) - 1;
    let rel_x = (x - bounds.x).clamp(0, w) as i64;
    let rel_y = (y - bounds.y).clamp(0, h) as i64;
    let hx = ((rel_x * 32_767) / (w as i64)).clamp(0, 32_767) as u16;
    let hy = ((rel_y * 32_767) / (h as i64)).clamp(0, 32_767) as u16;
    (hx, hy)
}

/// 将 Windows `VK_*` 虚拟键码转换为 USB HID Keyboard/Keypad Usage Page (0x07) 修饰位。
pub fn vk_to_hid_modifier_bit(vk: u16) -> Option<u8> {
    match vk {
        0x11 | 0xA2 => Some(0x01), // LCtrl
        0x10 | 0xA0 => Some(0x02), // LShift
        0x12 | 0xA4 => Some(0x04), // LAlt
        0x5B => Some(0x08),        // LWin/LGui
        0xA3 => Some(0x10),        // RCtrl
        0xA1 => Some(0x20),        // RShift
        0xA5 => Some(0x40),        // RAlt
        0x5C => Some(0x80),        // RWin/RGui
        _ => None,
    }
}

/// 将 Windows `VK_*` 虚拟键码转换为 USB HID Usage Page 0x07 物理键码。
pub fn vk_to_hid_usage(vk: u16) -> Option<u8> {
    match vk {
        0x41..=0x5A => Some((vk - 0x41 + 0x04) as u8), // A..Z -> 0x04..0x1D
        0x31..=0x39 => Some((vk - 0x31 + 0x1E) as u8), // 1..9 -> 0x1E..0x26
        0x30 => Some(0x27),                            // 0
        0x0D => Some(0x28),                            // Enter
        0x1B => Some(0x29),                            // Escape
        0x08 => Some(0x2A),                            // Backspace
        0x09 => Some(0x2B),                            // Tab
        0x20 => Some(0x2C),                            // Space
        0xBD => Some(0x2D),                            // -
        0xBB => Some(0x2E),                            // =
        0xDB => Some(0x2F),                            // [
        0xDD => Some(0x30),                            // ]
        0xDC => Some(0x31),                            // \
        0xBA => Some(0x33),                            // ;
        0xDE => Some(0x34),                            // '
        0xC0 => Some(0x35),                            // `
        0xBC => Some(0x36),                            // ,
        0xBE => Some(0x37),                            // .
        0xBF => Some(0x38),                            // /
        0x70..=0x7B => Some((vk - 0x70 + 0x3A) as u8), // F1..F12 -> 0x3A..0x45
        0x2D => Some(0x49),                            // Insert
        0x24 => Some(0x4A),                            // Home
        0x21 => Some(0x4B),                            // PageUp
        0x2E => Some(0x4C),                            // Delete
        0x23 => Some(0x4D),                            // End
        0x22 => Some(0x4E),                            // PageDown
        0x27 => Some(0x4F),                            // Right
        0x25 => Some(0x50),                            // Left
        0x28 => Some(0x51),                            // Down
        0x26 => Some(0x52),                            // Up
        _ => None,
    }
}
