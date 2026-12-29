use anyhow::{Context, Result};
use std::{fs::File, io::BufWriter, path::Path};

#[derive(Clone, Debug)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct SomBox {
    pub id: usize,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl RgbImage {
    pub fn new(width: u32, height: u32, bg: [u8; 3]) -> Self {
        let count = (width as usize).saturating_mul(height as usize);
        let mut pixels = Vec::with_capacity(count.saturating_mul(3));
        for _ in 0..count {
            pixels.extend_from_slice(&bg);
        }
        Self { width, height, pixels }
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn from_bgra(width: u32, height: u32, bgra: &[u8]) -> Self {
        let count = (width as usize).saturating_mul(height as usize);
        let mut pixels = Vec::with_capacity(count * 3);
        for chunk in bgra.as_chunks::<4>().0.iter().take(count) {
            pixels.push(chunk[2]);
            pixels.push(chunk[1]);
            pixels.push(chunk[0]);
        }
        pixels.resize(count * 3, 0);
        Self { width, height, pixels }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, color: [u8; 3]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 3;
        if idx + 2 < self.pixels.len() {
            self.pixels[idx..idx + 3].copy_from_slice(&color);
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 3]) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(self.width as i32), (y + h).min(self.height as i32));
        for py in y0..y1 {
            for px in x0..x1 {
                self.set_pixel(px, py, color);
            }
        }
    }

    pub fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, thickness: i32, color: [u8; 3]) {
        if w <= 0 || h <= 0 || thickness <= 0 {
            return;
        }
        self.fill_rect(x, y, w, thickness, color);
        self.fill_rect(x, y + h - thickness, w, thickness, color);
        self.fill_rect(x, y, thickness, h, color);
        self.fill_rect(x + w - thickness, y, thickness, h, color);
    }

    pub fn downscale_if_wider(&self, max_width: u32) -> (Self, f64) {
        if self.width <= max_width || max_width == 0 {
            return (self.clone(), 1.0);
        }
        let scale = max_width as f64 / self.width as f64;
        let new_h = ((self.height as f64) * scale).round().max(1.0) as u32;
        let mut out = Self::new(max_width, new_h, [0, 0, 0]);
        for ny in 0..new_h {
            let sy = ((ny as f64) / scale).floor().min((self.height - 1) as f64) as usize;
            for nx in 0..max_width {
                let sx = ((nx as f64) / scale).floor().min((self.width - 1) as f64) as usize;
                let s_idx = (sy * self.width as usize + sx) * 3;
                let d_idx = (ny as usize * max_width as usize + nx as usize) * 3;
                out.pixels[d_idx..d_idx + 3].copy_from_slice(&self.pixels[s_idx..s_idx + 3]);
            }
        }
        (out, scale)
    }

    /// 按屏幕像素矩形裁剪子区域（用于单窗口局部抓屏，减少多屏无关像素与 token 消耗）。
    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32) -> Self {
        let x0 = x.clamp(0, (self.width as i32 - 1).max(0));
        let y0 = y.clamp(0, (self.height as i32 - 1).max(0));
        let x1 = (x + w).clamp(x0 + 1, self.width as i32);
        let y1 = (y + h).clamp(y0 + 1, self.height as i32);
        let cw = (x1 - x0) as u32;
        let ch = (y1 - y0) as u32;
        let mut out = Self::new(cw, ch, [0, 0, 0]);
        for py in 0..ch {
            let sy = (y0 as u32 + py) as usize;
            let s_start = (sy * self.width as usize + x0 as usize) * 3;
            let d_start = (py as usize * cw as usize) * 3;
            let row_bytes = cw as usize * 3;
            if s_start + row_bytes <= self.pixels.len() && d_start + row_bytes <= out.pixels.len() {
                out.pixels[d_start..d_start + row_bytes]
                    .copy_from_slice(&self.pixels[s_start..s_start + row_bytes]);
            }
        }
        out
    }

    pub fn annotate_som(&mut self, boxes: &[SomBox], scale: f64) {
        const PALETTE: &[[u8; 3]] = &[
            [220, 38, 38],
            [11, 107, 88],
            [37, 99, 235],
            [147, 51, 234],
            [217, 119, 6],
        ];
        for (idx, b) in boxes.iter().enumerate() {
            let color = PALETTE[idx % PALETTE.len()];
            let x = ((b.x as f64) * scale).round() as i32;
            let y = ((b.y as f64) * scale).round() as i32;
            let w = ((b.w as f64) * scale).round().max(8.0) as i32;
            let h = ((b.h as f64) * scale).round().max(8.0) as i32;
            self.stroke_rect(x, y, w, h, 2, color);

            let label = b.id.to_string();
            let badge_w = (label.len() as i32) * 6 + 6;
            let bx = x.clamp(0, (self.width as i32 - badge_w).max(0));
            let by = (y - 11).max(0);
            self.fill_rect(bx, by, badge_w, 11, color);
            draw_digits(self, bx + 3, by + 2, &label, [255, 255, 255]);
        }
    }

    pub fn save_png(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = File::create(path).with_context(|| format!("创建 PNG 失败：{}", path.display()))?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().context("写入 PNG 头失败")?;
        writer.write_image_data(&self.pixels).context("写入 PNG 像素失败")?;
        Ok(())
    }
}

fn digit_glyph(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0b0110, 0b1001, 0b1001, 0b1001, 0b1001, 0b1001, 0b0110],
        '1' => [0b0010, 0b0110, 0b0010, 0b0010, 0b0010, 0b0010, 0b0111],
        '2' => [0b0110, 0b1001, 0b0001, 0b0010, 0b0100, 0b1000, 0b1111],
        '3' => [0b1110, 0b0001, 0b0001, 0b0110, 0b0001, 0b0001, 0b1110],
        '4' => [0b1001, 0b1001, 0b1001, 0b1111, 0b0001, 0b0001, 0b0001],
        '5' => [0b1111, 0b1000, 0b1110, 0b0001, 0b0001, 0b1001, 0b0110],
        '6' => [0b0110, 0b1000, 0b1110, 0b1001, 0b1001, 0b1001, 0b0110],
        '7' => [0b1111, 0b0001, 0b0010, 0b0010, 0b0100, 0b0100, 0b0100],
        '8' => [0b0110, 0b1001, 0b1001, 0b0110, 0b1001, 0b1001, 0b0110],
        '9' => [0b0110, 0b1001, 0b1001, 0b0111, 0b0001, 0b0001, 0b0110],
        _ => [0; 7],
    }
}

fn draw_digits(img: &mut RgbImage, start_x: i32, start_y: i32, text: &str, color: [u8; 3]) {
    let mut cx = start_x;
    for ch in text.chars() {
        for (row, bits) in digit_glyph(ch).iter().enumerate() {
            for col in 0..4 {
                if (bits >> (3 - col)) & 1 == 1 {
                    img.set_pixel(cx + col, start_y + row as i32, color);
                }
            }
        }
        cx += 6;
    }
}
