//! 智能高光蒙版的可视化探针。
//!
//! 把 `HighlightMask` 画成一张灰度 PNG，并把统计量打出来：覆盖了多大面积、
//! 亮部占多少、暗部有没有溢出来。调参数时靠它判断"蒙版是不是长对了"，
//! 比盯着增益图猜要准。
//!
//! 解码走 [`PreviewFrame`]，和界面里看到的是同一份像素，所以这里的统计就是
//! 用户拖强度滑块时蒙版的真实形状。
//!
//! 用法：`auto_mask_probe <图片或目录> [输出目录]`

use std::path::{Path, PathBuf};

use jpg2ultrahdr::PreviewFrame;
use jpg2ultrahdr::highlight::HighlightMask;

fn main() {
    let input = std::env::args()
        .nth(1)
        .expect("用法: auto_mask_probe <图片或目录> [输出目录]");
    let out_dir = std::env::args()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);

    let mut files = Vec::new();
    collect(Path::new(&input), &mut files);
    if files.is_empty() {
        println!("{input} 下没有 JPEG");
        return;
    }

    for src in &files {
        let frame = match PreviewFrame::load(src, 1024) {
            Ok(frame) => frame,
            Err(err) => {
                println!("{} 跳过：{err:#}", src.display());
                continue;
            }
        };
        let (width, height) = (frame.width, frame.height);
        let mask = HighlightMask::build(&frame.rgb, width, height);
        let (mw, mh) = (mask.width, mask.height);

        let mut covered = 0usize;
        let mut strong = 0usize;
        let mut sum = 0.0f64;
        let mut bright_sum = 0.0f64;
        let mut bright_count = 0usize;
        let mut mid_sum = 0.0f64;
        let mut mid_count = 0usize;
        let mut dark_sum = 0.0f64;
        let mut dark_count = 0usize;

        for y in 0..mh {
            for x in 0..mw {
                let value = mask.at(x, y);
                sum += value as f64;
                if value > 0.05 {
                    covered += 1;
                }
                if value > 0.5 {
                    strong += 1;
                }
                // 蒙版和原图分辨率可能不同，按比例取最近的像素。
                let sx = (x as u64 * width as u64 / mw as u64).min(width as u64 - 1) as usize;
                let sy = (y as u64 * height as u64 / mh as u64).min(height as u64 - 1) as usize;
                let px = (sy * width as usize + sx) * 3;
                let level = (frame.rgb[px] as f32 * 0.299
                    + frame.rgb[px + 1] as f32 * 0.587
                    + frame.rgb[px + 2] as f32 * 0.114)
                    / 255.0;
                if level > 0.75 {
                    bright_sum += value as f64;
                    bright_count += 1;
                } else if level < 0.35 {
                    dark_sum += value as f64;
                    dark_count += 1;
                } else {
                    mid_sum += value as f64;
                    mid_count += 1;
                }
            }
        }

        let total = (mw as usize * mh as usize).max(1);
        println!(
            "{}  {}x{}  蒙版 {mw}x{mh}",
            src.file_name().unwrap().to_string_lossy(),
            width,
            height
        );
        println!(
            "  均值 {:.3}  >0.05 占 {:.1}%  >0.5 占 {:.1}%",
            sum / total as f64,
            100.0 * covered as f64 / total as f64,
            100.0 * strong as f64 / total as f64,
        );
        println!(
            "  亮部(>0.75) {:.3}  中间调 {:.3}  暗部(<0.35) {:.3}",
            bright_sum / bright_count.max(1) as f64,
            mid_sum / mid_count.max(1) as f64,
            dark_sum / dark_count.max(1) as f64,
        );

        let stem = src.file_stem().unwrap().to_string_lossy();
        let out = out_dir.join(format!("{stem}_mask.png"));
        match write_gray(&out, &mask) {
            Ok(()) => println!("  -> {}", out.display()),
            Err(err) => println!("  写出失败：{err:#}"),
        }

        // 同时渲染"提亮后"的样子：蒙版如果只是几何上对、实际却把噪点放大了，
        // 只有看图才发现得了。
        let mut settings = jpg2ultrahdr::Settings::default();
        settings.auto_tone = false;
        let tone = jpg2ultrahdr::ToneParams {
            knee: frame.tone().knee,
            max_boost: 3.0,
            top_level: 1.0,
            top_stops: 3.0f32.log2(),
        };
        let mut preview = frame;
        preview.sync_auto_mask(&settings);
        let rgba = preview.simulated_rgba(&settings.masks, tone, 1.0);
        let sim = out_dir.join(format!("{stem}_sim.png"));
        match write_rgba(&sim, preview.width, preview.height, &rgba) {
            Ok(()) => println!("  -> {}", sim.display()),
            Err(err) => println!("  写出失败：{err:#}"),
        }
    }
}

/// 把 RGBA 缓冲写成 PNG。
fn write_rgba(path: &Path, width: u32, height: u32, rgba: &[u8]) -> anyhow::Result<()> {
    let buffer = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| anyhow::anyhow!("RGBA 缓冲区尺寸不匹配"))?;
    buffer.save(path)?;
    Ok(())
}

/// 把蒙版写成灰度 PNG。
fn write_gray(path: &Path, mask: &HighlightMask) -> anyhow::Result<()> {
    let mut bytes = Vec::with_capacity((mask.width * mask.height) as usize);
    for y in 0..mask.height {
        for x in 0..mask.width {
            bytes.push((mask.at(x, y).clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    let image = image::GrayImage::from_raw(mask.width, mask.height, bytes)
        .ok_or_else(|| anyhow::anyhow!("灰度缓冲区尺寸不匹配"))?;
    image.save(path)?;
    Ok(())
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    if dir.is_file() {
        out.push(dir.to_path_buf());
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if let Some(ext) = path.extension() {
            let ext = ext.to_string_lossy().to_ascii_lowercase();
            if ext == "jpg" || ext == "jpeg" {
                out.push(path);
            }
        }
    }
    out.sort();
}
