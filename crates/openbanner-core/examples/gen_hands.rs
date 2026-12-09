use std::collections::VecDeque;
use std::env;
use std::fs;
use std::path::Path;

use image::{GenericImageView, Rgba, RgbaImage, imageops::FilterType};

fn extract_hand(
    src: &RgbaImage,
    x_start: u32,
    x_end: u32,
    y_start: u32,
    y_end: u32,
    anchor_left: bool,
) -> RgbaImage {
    let crop_w = x_end - x_start;
    let crop_h = y_end - y_start;
    let sub = src.view(x_start, y_start, crop_w, crop_h).to_image();

    // Flood-fill pure-black background connected to top, bottom, and the inner-facing edge.
    let mut is_bg = vec![false; (crop_w * crop_h) as usize];
    let mut queue = VecDeque::new();

    let push_if_dark = |x: u32, y: u32, is_bg: &mut [bool], queue: &mut VecDeque<(u32, u32)>| {
        let idx = (y * crop_w + x) as usize;
        if is_bg[idx] {
            return;
        }
        let px = sub.get_pixel(x, y);
        let max_c = px[0].max(px[1]).max(px[2]);
        if max_c <= 22 {
            is_bg[idx] = true;
            queue.push_back((x, y));
        }
    };

    for x in 0..crop_w {
        push_if_dark(x, 0, &mut is_bg, &mut queue);
        push_if_dark(x, crop_h - 1, &mut is_bg, &mut queue);
    }
    let inner_x = if anchor_left { crop_w - 1 } else { 0 };
    for y in 0..crop_h {
        push_if_dark(inner_x, y, &mut is_bg, &mut queue);
    }
    // Also seed any enclosed pure-black background pockets (e.g. gap between thumb and finger).
    for y in 0..crop_h {
        for x in 0..crop_w {
            let px = sub.get_pixel(x, y);
            if px[0].max(px[1]).max(px[2]) <= 10 {
                push_if_dark(x, y, &mut is_bg, &mut queue);
            }
        }
    }

    while let Some((x, y)) = queue.pop_front() {
        let neighbors = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (nx, ny) in neighbors {
            if nx < crop_w && ny < crop_h {
                push_if_dark(nx, ny, &mut is_bg, &mut queue);
            }
        }
    }

    // Identify pixels within a 3px band of flood-filled background for smooth edge matting.
    let mut near_bg = vec![false; (crop_w * crop_h) as usize];
    for y in 0..crop_h {
        for x in 0..crop_w {
            let idx = (y * crop_w + x) as usize;
            if is_bg[idx] {
                continue;
            }
            let mut touches_bg = false;
            for dy in -3i32..=3 {
                for dx in -3i32..=3 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0
                        && ny >= 0
                        && nx < crop_w as i32
                        && ny < crop_h as i32
                        && is_bg[(ny as u32 * crop_w + nx as u32) as usize]
                    {
                        touches_bg = true;
                        break;
                    }
                }
                if touches_bg {
                    break;
                }
            }
            near_bg[idx] = touches_bg;
        }
    }

    let mut out = RgbaImage::new(crop_w, crop_h);
    let mut min_y = crop_h;
    let mut max_y = 0u32;
    let mut min_x = crop_w;
    let mut max_x = 0u32;

    for y in 0..crop_h {
        for x in 0..crop_w {
            let idx = (y * crop_w + x) as usize;
            if is_bg[idx] {
                continue;
            }
            let px = sub.get_pixel(x, y);
            let max_c = px[0].max(px[1]).max(px[2]) as f32;

            let (r, g, b, a) = if near_bg[idx] {
                // Smooth alpha ramp + de-blacking to remove JPEG halo on dark backdrop.
                let t = ((max_c - 18.0) / 36.0).clamp(0.0, 1.0);
                let alpha = t * t * (3.0 - 2.0 * t);
                if alpha <= 0.03 {
                    (0, 0, 0, 0)
                } else {
                    let inv = 1.0 / alpha.max(0.18);
                    (
                        (px[0] as f32 * inv).round().clamp(0.0, 255.0) as u8,
                        (px[1] as f32 * inv).round().clamp(0.0, 255.0) as u8,
                        (px[2] as f32 * inv).round().clamp(0.0, 255.0) as u8,
                        (alpha * 255.0).round() as u8,
                    )
                }
            } else {
                (px[0], px[1], px[2], 255)
            };

            if a > 0 {
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                out.put_pixel(x, y, Rgba([r, g, b, a]));
            }
        }
    }

    // Trim vertically and on the fingertip side while staying flush at the outer wrist edge.
    let pad = 8u32;
    let trim_top = min_y.saturating_sub(pad);
    let trim_bot = (max_y + 1 + pad).min(crop_h);
    let (trim_left, trim_right) = if anchor_left {
        (0, (max_x + 1 + pad).min(crop_w))
    } else {
        (min_x.saturating_sub(pad), crop_w)
    };

    let trimmed = out
        .view(trim_left, trim_top, trim_right - trim_left, trim_bot - trim_top)
        .to_image();

    // Scale to ~640px wide for compact WASM embedding while keeping crisp detail.
    let target_w = 640u32;
    let target_h = ((trimmed.height() as f32 * target_w as f32) / trimmed.width() as f32).round() as u32;
    image::imageops::resize(&trimmed, target_w, target_h, FilterType::Lanczos3)
}

fn to_chrome_hand(src: &RgbaImage) -> RgbaImage {
    let mut out = src.clone();
    for px in out.pixels_mut() {
        if px[3] == 0 {
            continue;
        }
        let lum = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0;
        // High-contrast metallic chrome curve with cool steel tint.
        let contrast = ((lum - 0.45) * 1.45 + 0.48).clamp(0.0, 1.0);
        let spec = if lum > 0.72 { (lum - 0.72) * 1.4 } else { 0.0 };
        let base = (contrast + spec).clamp(0.0, 1.0);
        px[0] = (base * 224.0).round().clamp(0.0, 255.0) as u8;
        px[1] = (base * 234.0).round().clamp(0.0, 255.0) as u8;
        px[2] = (base * 252.0).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn main() {
    let src_path = env::args()
        .nth(1)
        .expect("usage: gen_hands <path-to-reference-jpg>");
    let img = image::open(&src_path).expect("open reference image").to_rgba8();
    let (w, h) = img.dimensions();
    assert!(w >= 1800 && h >= 1000, "unexpected dimensions {w}x{h}");

    // Trim 22px screenshot rounded-border inset on left/right/top/bottom.
    let left = extract_hand(&img, 22, 820, 24, h - 24, true);
    let right = extract_hand(&img, 1180, w - 22, 24, h - 24, false);

    let dir = Path::new("assets/hands");
    fs::create_dir_all(dir).expect("create assets/hands");
    left.save(dir.join("classic-left.png")).expect("save classic-left");
    right.save(dir.join("classic-right.png")).expect("save classic-right");
    to_chrome_hand(&left)
        .save(dir.join("chrome-left.png"))
        .expect("save chrome-left");
    to_chrome_hand(&right)
        .save(dir.join("chrome-right.png"))
        .expect("save chrome-right");
    println!("Extracted Creation of Adam hands into assets/hands/");
}
