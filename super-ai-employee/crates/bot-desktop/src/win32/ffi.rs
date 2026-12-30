use std::ffi::c_void;

pub(super) type Hwnd = *mut c_void;
pub(super) type Hdc = *mut c_void;
pub(super) type Hbitmap = *mut c_void;
pub(super) type Hgdiobj = *mut c_void;
pub(super) type Handle = *mut c_void;
pub(super) type Hglobal = *mut c_void;

pub(super) const SM_XVIRTUALSCREEN: i32 = 76;
pub(super) const SM_YVIRTUALSCREEN: i32 = 77;
pub(super) const SM_CXVIRTUALSCREEN: i32 = 78;
pub(super) const SM_CYVIRTUALSCREEN: i32 = 79;
pub(super) const SRCCOPY: u32 = 0x00CC0020;
pub(super) const DIB_RGB_COLORS: u32 = 0;
pub(super) const BI_RGB: u32 = 0;

pub(super) const INPUT_MOUSE: u32 = 0;
pub(super) const INPUT_KEYBOARD: u32 = 1;
pub(super) const MOUSEEVENTF_MOVE: u32 = 0x0001;
pub(super) const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
pub(super) const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
pub(super) const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
pub(super) const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
pub(super) const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
pub(super) const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
pub(super) const MOUSEEVENTF_WHEEL: u32 = 0x0800;
pub(super) const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
pub(super) const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;

pub(super) const KEYEVENTF_KEYUP: u32 = 0x0002;
pub(super) const KEYEVENTF_UNICODE: u32 = 0x0004;
pub(super) const KEYEVENTF_SCANCODE: u32 = 0x0008;
pub(super) const MAPVK_VK_TO_VSC: u32 = 0;

pub(super) const GENERIC_READ: u32 = 0x8000_0000;
pub(super) const GENERIC_WRITE: u32 = 0x4000_0000;
pub(super) const FILE_SHARE_READ: u32 = 0x0000_0001;
pub(super) const FILE_SHARE_WRITE: u32 = 0x0000_0002;
pub(super) const OPEN_EXISTING: u32 = 3;
pub(super) const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

pub(super) const SW_MAXIMIZE: i32 = 3;
pub(super) const SW_MINIMIZE: i32 = 6;
pub(super) const SW_RESTORE: i32 = 9;
pub(super) const WM_CLOSE: u32 = 0x0010;

pub(super) const CF_UNICODETEXT: u32 = 13;
pub(super) const GMEM_MOVEABLE: u32 = 0x0002;
pub(super) const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

#[repr(C)]
#[derive(Default, Copy, Clone)]
pub(super) struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Default, Copy, Clone)]
#[allow(dead_code)]
pub(super) struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct MouseInput {
    pub dx: i32,
    pub dy: i32,
    pub mouse_data: u32,
    pub dw_flags: u32,
    pub time: u32,
    pub dw_extra_info: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct KeybdInput {
    pub w_vk: u16,
    pub w_scan: u16,
    pub dw_flags: u32,
    pub time: u32,
    pub dw_extra_info: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
#[allow(dead_code)]
pub(super) struct HardwareInput {
    pub u_msg: u32,
    pub w_param_l: u16,
    pub w_param_h: u16,
}

#[repr(C)]
#[derive(Copy, Clone)]
#[allow(dead_code)]
pub(super) union InputUnion {
    pub mi: MouseInput,
    pub ki: KeybdInput,
    pub hi: HardwareInput,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Input {
    pub r#type: u32,
    pub u: InputUnion,
}

#[repr(C)]
#[allow(dead_code)]
pub(super) struct BitmapInfoHeader {
    pub bi_size: u32,
    pub bi_width: i32,
    pub bi_height: i32,
    pub bi_planes: u16,
    pub bi_bit_count: u16,
    pub bi_compression: u32,
    pub bi_size_image: u32,
    pub bi_x_pels_per_meter: i32,
    pub bi_y_pels_per_meter: i32,
    pub bi_clr_used: u32,
    pub bi_clr_important: u32,
}

#[repr(C)]
#[allow(dead_code)]
pub(super) struct BitmapInfo {
    pub bmi_header: BitmapInfoHeader,
    pub bmi_colors: [u32; 1],
}

#[link(name = "user32")]
extern "system" {
    pub(super) fn SetProcessDPIAware() -> i32;
    pub(super) fn GetSystemMetrics(n_index: i32) -> i32;
    pub(super) fn GetDC(hwnd: Hwnd) -> Hdc;
    pub(super) fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
    pub(super) fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    pub(super) fn EnumWindows(
        lp_enum_func: unsafe extern "system" fn(Hwnd, isize) -> i32,
        l_param: isize,
    ) -> i32;
    pub(super) fn IsWindowVisible(hwnd: Hwnd) -> i32;
    pub(super) fn GetWindowTextW(hwnd: Hwnd, lp_string: *mut u16, n_max_count: i32) -> i32;
    pub(super) fn GetWindowRect(hwnd: Hwnd, lp_rect: *mut WinRect) -> i32;
    pub(super) fn GetForegroundWindow() -> Hwnd;
    pub(super) fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    pub(super) fn ShowWindow(hwnd: Hwnd, n_cmd_show: i32) -> i32;
    pub(super) fn MoveWindow(hwnd: Hwnd, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    pub(super) fn PostMessageW(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> i32;
    pub(super) fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
    pub(super) fn OpenClipboard(hwnd_new_owner: Hwnd) -> i32;
    pub(super) fn CloseClipboard() -> i32;
    pub(super) fn EmptyClipboard() -> i32;
    pub(super) fn GetClipboardData(u_format: u32) -> Handle;
    pub(super) fn SetClipboardData(u_format: u32, h_mem: Handle) -> Handle;
    pub(super) fn GetCursorPos(lp_point: *mut Point) -> i32;
    pub(super) fn MapVirtualKeyW(u_code: u32, u_map_type: u32) -> u32;
}

#[link(name = "gdi32")]
extern "system" {
    pub(super) fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    pub(super) fn DeleteDC(hdc: Hdc) -> i32;
    pub(super) fn CreateCompatibleBitmap(hdc: Hdc, cx: i32, cy: i32) -> Hbitmap;
    pub(super) fn SelectObject(hdc: Hdc, h: Hgdiobj) -> Hgdiobj;
    pub(super) fn DeleteObject(ho: Hgdiobj) -> i32;
    pub(super) fn BitBlt(
        hdc: Hdc,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdc_src: Hdc,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    pub(super) fn GetDIBits(
        hdc: Hdc,
        hbm: Hbitmap,
        start: u32,
        c_lines: u32,
        lpv_bits: *mut c_void,
        lpbmi: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub(super) fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, pid: u32) -> Handle;
    pub(super) fn CloseHandle(h_object: Handle) -> i32;
    pub(super) fn QueryFullProcessImageNameW(
        h_process: Handle,
        dw_flags: u32,
        lp_exe_name: *mut u16,
        lpdw_size: *mut u32,
    ) -> i32;
    pub(super) fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> Hglobal;
    pub(super) fn GlobalLock(h_mem: Hglobal) -> *mut c_void;
    pub(super) fn GlobalUnlock(h_mem: Hglobal) -> i32;
    pub(super) fn GlobalFree(h_mem: Hglobal) -> Hglobal;
    pub(super) fn GetCurrentProcessId() -> u32;
    pub(super) fn ProcessIdToSessionId(dw_process_id: u32, p_session_id: *mut u32) -> i32;
    pub(super) fn GetModuleHandleW(lp_module_name: *const u16) -> Handle;
    pub(super) fn GetProcAddress(h_module: Handle, lp_proc_name: *const u8) -> *const c_void;
    pub(super) fn CreateFileW(
        lp_file_name: *const u16,
        dw_desired_access: u32,
        dw_share_mode: u32,
        lp_security_attributes: *mut c_void,
        dw_creation_disposition: u32,
        dw_flags_and_attributes: u32,
        h_template_file: Handle,
    ) -> Handle;
    pub(super) fn DeviceIoControl(
        h_device: Handle,
        dw_io_control_code: u32,
        lp_in_buffer: *const c_void,
        n_in_buffer_size: u32,
        lp_out_buffer: *mut c_void,
        n_out_buffer_size: u32,
        lp_bytes_returned: *mut u32,
        lp_overlapped: *mut c_void,
    ) -> i32;
}
