use super::ffi;
use crate::som::RgbImage;
use anyhow::{bail, ensure, Result};
use bot_core::Rect;
use std::{ffi::c_void, mem::size_of};

/// 捕获指定屏幕矩形区域（全虚拟桌面或单个窗口）为 RGB24 图像。
pub(super) fn capture_rect(bounds: Rect) -> Result<RgbImage> {
    ensure!(bounds.width > 0 && bounds.height > 0, "截屏区域宽高必须大于 0");
    unsafe {
        let screen_dc = ffi::GetDC(std::ptr::null_mut());
        ensure!(!screen_dc.is_null(), "GetDC(NULL) 失败");
        let mem_dc = ffi::CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ffi::ReleaseDC(std::ptr::null_mut(), screen_dc);
            bail!("CreateCompatibleDC 失败");
        }
        let bmp = ffi::CreateCompatibleBitmap(screen_dc, bounds.width, bounds.height);
        if bmp.is_null() {
            ffi::DeleteDC(mem_dc);
            ffi::ReleaseDC(std::ptr::null_mut(), screen_dc);
            bail!("CreateCompatibleBitmap 失败");
        }
        let old = ffi::SelectObject(mem_dc, bmp);
        let ok = ffi::BitBlt(
            mem_dc,
            0,
            0,
            bounds.width,
            bounds.height,
            screen_dc,
            bounds.x,
            bounds.y,
            ffi::SRCCOPY,
        );
        let mut bi = build_bitmap_info(bounds.width, bounds.height);
        let mut bgra = vec![0u8; (bounds.width as usize) * (bounds.height as usize) * 4];
        let lines = if ok != 0 {
            ffi::GetDIBits(
                mem_dc,
                bmp,
                0,
                bounds.height as u32,
                bgra.as_mut_ptr() as *mut c_void,
                &mut bi,
                ffi::DIB_RGB_COLORS,
            )
        } else {
            0
        };
        ffi::SelectObject(mem_dc, old);
        ffi::DeleteObject(bmp);
        ffi::DeleteDC(mem_dc);
        ffi::ReleaseDC(std::ptr::null_mut(), screen_dc);
        ensure!(lines > 0, "Win32 BitBlt/GetDIBits 抓屏失败");
        Ok(RgbImage::from_bgra(bounds.width as u32, bounds.height as u32, &bgra))
    }
}

fn build_bitmap_info(width: i32, height: i32) -> ffi::BitmapInfo {
    ffi::BitmapInfo {
        bmi_header: ffi::BitmapInfoHeader {
            bi_size: size_of::<ffi::BitmapInfoHeader>() as u32,
            bi_width: width,
            bi_height: -height,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: ffi::BI_RGB,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        bmi_colors: [0],
    }
}
