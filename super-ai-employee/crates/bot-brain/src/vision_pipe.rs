use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use std::{fs::File, io::BufWriter, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameDecision {
    SkippedUnchanged {
        dhash: u64,
        diff_ratio: u32,
    },
    SendImage {
        dhash: u64,
        data_uri: String,
        raw_b64: String,
        mime: &'static str,
    },
}

/// 视觉帧去重与压缩管线：通过 64-bit dHash 跳过静态重复帧，控制多模态 Token 消耗。
pub struct VisionFrameGuard {
    last_dhash: Option<u64>,
    max_width: u32,
    diff_threshold: f64,
}

impl VisionFrameGuard {
    pub fn new(max_width: u32, diff_threshold: f64) -> Self {
        Self {
            last_dhash: None,
            max_width: max_width.clamp(320, 2560),
            diff_threshold: diff_threshold.clamp(0.0, 0.5),
        }
    }

    pub fn evaluate_png(&mut self, path: &Path) -> Result<FrameDecision> {
        let (w, h, rgb) = decode_png_rgb(path)?;
        let dhash = compute_dhash_rgb(w, h, &rgb);
        if let Some(prev) = self.last_dhash {
            let ratio = hamming_ratio(prev, dhash);
            if ratio < self.diff_threshold {
                return Ok(FrameDecision::SkippedUnchanged {
                    dhash,
                    diff_ratio: (ratio * 1000.0).round() as u32,
                });
            }
        }
        self.last_dhash = Some(dhash);
        let (rw, rh, scaled) = downscale_rgb(w, h, &rgb, self.max_width);
        let png_bytes = encode_png_rgb(rw, rh, &scaled)?;
        let raw_b64 = B64.encode(png_bytes);
        let data_uri = format!("data:image/png;base64,{raw_b64}");
        Ok(FrameDecision::SendImage {
            dhash,
            data_uri,
            raw_b64,
            mime: "image/png",
        })
    }
}

/// 独立压缩编码截图为 Base64 PNG（供 MCP `mcp_inline_image` 与视觉通道复用）。
pub fn encode_screenshot_base64(path: &Path, max_width: u32) -> Result<(String, &'static str, u64)> {
    let (w, h, rgb) = decode_png_rgb(path)?;
    let dhash = compute_dhash_rgb(w, h, &rgb);
    let (rw, rh, scaled) = downscale_rgb(w, h, &rgb, max_width.clamp(320, 2560));
    let bytes = encode_png_rgb(rw, rh, &scaled)?;
    Ok((B64.encode(bytes), "image/png", dhash))
}

pub fn hamming_ratio(a: u64, b: u64) -> f64 {
    (a ^ b).count_ones() as f64 / 64.0
}

pub fn compute_dhash_rgb(w: u32, h: u32, rgb: &[u8]) -> u64 {
    if w == 0 || h == 0 || rgb.len() < 3 {
        return 0;
    }
    let mut grid = [0u16; 72];
    for gy in 0..8usize {
        let sy = ((gy as u64 * h as u64) / 8).min(h as u64 - 1) as usize;
        for gx in 0..9usize {
            let sx = ((gx as u64 * w as u64) / 9).min(w as u64 - 1) as usize;
            let idx = (sy * w as usize + sx) * 3;
            if idx + 2 < rgb.len() {
                let lum = (rgb[idx] as u16 * 30 + rgb[idx + 1] as u16 * 59 + rgb[idx + 2] as u16 * 11) / 100;
                grid[gy * 9 + gx] = lum;
            }
        }
    }
    let mut bits = 0u64;
    let mut bit_idx = 0u32;
    for gy in 0..8usize {
        for gx in 0..8usize {
            if grid[gy * 9 + gx] > grid[gy * 9 + gx + 1] {
                bits |= 1u64 << bit_idx;
            }
            bit_idx += 1;
        }
    }
    bits
}

fn decode_png_rgb(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let file = File::open(path).with_context(|| format!("读取 PNG 失败：{}", path.display()))?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().context("解析 PNG 头失败")?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).context("解码 PNG 像素失败")?;
    let raw = &buf[..info.buffer_size()];
    let rgb = match info.color_type {
        png::ColorType::Rgb => raw.to_vec(),
        png::ColorType::Rgba => raw
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|px| [px[0], px[1], px[2]])
            .collect(),
        png::ColorType::Grayscale => raw.iter().flat_map(|&g| [g, g, g]).collect(),
        png::ColorType::GrayscaleAlpha => raw
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|px| [px[0], px[0], px[0]])
            .collect(),
        _ => raw.to_vec(),
    };
    Ok((info.width, info.height, rgb))
}

fn downscale_rgb(w: u32, h: u32, rgb: &[u8], max_width: u32) -> (u32, u32, Vec<u8>) {
    if w <= max_width || max_width == 0 || w == 0 || h == 0 {
        return (w, h, rgb.to_vec());
    }
    let nw = max_width;
    let nh = ((h as u64 * nw as u64) / w as u64).max(1) as u32;
    let mut out = vec![0u8; (nw as usize) * (nh as usize) * 3];
    for ny in 0..nh as usize {
        let sy = (ny * h as usize) / nh as usize;
        for nx in 0..nw as usize {
            let sx = (nx * w as usize) / nw as usize;
            let s = (sy * w as usize + sx) * 3;
            let d = (ny * nw as usize + nx) * 3;
            if s + 2 < rgb.len() && d + 2 < out.len() {
                out[d..d + 3].copy_from_slice(&rgb[s..s + 3]);
            }
        }
    }
    (nw, nh, out)
}

fn encode_png_rgb(w: u32, h: u32, rgb: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(BufWriter::new(&mut out), w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().context("写入压缩 PNG 头失败")?;
        writer.write_image_data(rgb).context("写入压缩 PNG 像素失败")?;
    }
    Ok(out)
}
