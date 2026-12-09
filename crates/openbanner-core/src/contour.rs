use std::collections::{HashMap, VecDeque};

use glam::Vec2;
use image::{Rgba, RgbaImage};
use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use crate::error::{OpenBannerError, Result};
use crate::scene::ExtrusionConfig;

const MASK_INTERIOR: u32 = 224;
const MASK_PAD: u32 = 16;
const MASK_SIZE: u32 = MASK_INTERIOR + MASK_PAD * 2; // 256

/// Normalized 2D polygon with optional interior holes.
///
/// Outer loop is counter-clockwise (`area > 0`) and holes are clockwise (`area < 0`),
/// both in normalized centered coordinates `[-1.0, 1.0]`.
#[derive(Debug, Clone)]
pub struct PolygonWithHoles {
    /// Counter-clockwise outer boundary.
    pub outer: Vec<Vec2>,
    /// Clockwise interior holes.
    pub holes: Vec<Vec<Vec2>>,
}

/// Extracted logo silhouette ready for 3D extrusion plus metadata.
#[derive(Debug, Clone)]
pub struct ExtractedLogo {
    /// Outer shapes with nested holes in normalized `[-1.0, 1.0]` space.
    pub polygons: Vec<PolygonWithHoles>,
    /// Dominant sRGB color sampled from opaque pixels of the uploaded logo.
    pub dominant_color: [u8; 3],
}

/// Decodes a PNG, JPEG, WebP, or SVG logo into a padded straight-alpha `RgbaImage`.
pub fn load_logo_rgba(bytes: &[u8]) -> Result<RgbaImage> {
    if is_svg_bytes(bytes) {
        rasterize_svg(bytes, 384)
    } else {
        Ok(image::load_from_memory(bytes)?.to_rgba8())
    }
}

fn is_svg_bytes(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(bytes)
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .take(32)
        .collect::<Vec<u8>>();
    let head = String::from_utf8_lossy(&trimmed).to_ascii_lowercase();
    head.starts_with("<svg") || head.starts_with("<?xml")
}

fn rasterize_svg(bytes: &[u8], target_size: u32) -> Result<RgbaImage> {
    let opt = usvg::Options::default();
    let tree =
        usvg::Tree::from_data(bytes, &opt).map_err(|e| OpenBannerError::SvgParse(e.to_string()))?;

    let svg_size = tree.size();
    let src_w = svg_size.width().max(1.0);
    let src_h = svg_size.height().max(1.0);
    let inner = (target_size as f32) * 0.85;
    let scale = (inner / src_w).min(inner / src_h);

    let mut pixmap = Pixmap::new(target_size, target_size)
        .ok_or(OpenBannerError::InvalidDimensions {
            width: target_size,
            height: target_size,
        })?;

    let offset_x = (target_size as f32 - src_w * scale) * 0.5;
    let offset_y = (target_size as f32 - src_h * scale) * 0.5;
    let transform =
        resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(offset_x, offset_y);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // Convert premultiplied RGBA from tiny-skia into straight RGBA.
    let mut out = RgbaImage::new(target_size, target_size);
    for (dst, src) in out.pixels_mut().zip(pixmap.data().chunks_exact(4)) {
        let a = src[3];
        if a == 0 {
            *dst = Rgba([0, 0, 0, 0]);
        } else if a == 255 {
            *dst = Rgba([src[0], src[1], src[2], 255]);
        } else {
            let inv = 255.0 / (a as f32);
            *dst = Rgba([
                (src[0] as f32 * inv).round().clamp(0.0, 255.0) as u8,
                (src[1] as f32 * inv).round().clamp(0.0, 255.0) as u8,
                (src[2] as f32 * inv).round().clamp(0.0, 255.0) as u8,
                a,
            ]);
        }
    }
    Ok(out)
}

/// Extracts normalized 2D polygons (with holes) and dominant color from a logo image.
pub fn extract_logo_contours(img: &RgbaImage, config: &ExtrusionConfig) -> Result<ExtractedLogo> {
    let mut working = img.clone();
    if config.auto_remove_bg {
        remove_corner_background(&mut working, 42.0);
    }

    let dominant_color = compute_dominant_color(&working, config.alpha_threshold);
    let (mask, w, h) = build_smoothed_mask(&working, config.alpha_threshold)?;

    let iso = (config.alpha_threshold as f32 / 255.0).clamp(0.08, 0.92);
    let raw_loops = marching_squares(&mask, w, h, iso);

    let mut simplified_loops: Vec<(Vec<Vec2>, f32)> = Vec::new();
    for lp in raw_loops {
        let simp = rdp_closed(&lp, config.simplify_epsilon.max(0.2));
        if simp.len() < 3 {
            continue;
        }
        let area = signed_area(&simp);
        if area.abs() < 8.0 {
            continue;
        }
        simplified_loops.push((simp, area));
    }

    if simplified_loops.is_empty() {
        return Err(OpenBannerError::EmptyLogo);
    }

    let polygons = nest_loops_with_holes(&mut simplified_loops, w, h);
    if polygons.is_empty() {
        return Err(OpenBannerError::EmptyLogo);
    }

    Ok(ExtractedLogo {
        polygons,
        dominant_color,
    })
}

fn remove_corner_background(img: &mut RgbaImage, tolerance: f32) {
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 {
        return;
    }

    let corners = [
        *img.get_pixel(0, 0),
        *img.get_pixel(w - 1, 0),
        *img.get_pixel(0, h - 1),
        *img.get_pixel(w - 1, h - 1),
    ];
    // Only key out if at least one corner is relatively opaque.
    if corners.iter().all(|c| c[3] < 200) {
        return;
    }

    let bg = corners[0];
    let tol_sq = tolerance * tolerance;
    let mut visited = vec![false; (w * h) as usize];
    let mut queue = VecDeque::new();

    for &(sx, sy) in &[(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
        let idx = (sy * w + sx) as usize;
        if !visited[idx] {
            visited[idx] = true;
            queue.push_back((sx, sy));
        }
    }

    while let Some((x, y)) = queue.pop_front() {
        let px = *img.get_pixel(x, y);
        if px[3] == 0 {
            continue;
        }
        let dr = px[0] as f32 - bg[0] as f32;
        let dg = px[1] as f32 - bg[1] as f32;
        let db = px[2] as f32 - bg[2] as f32;
        if dr * dr + dg * dg + db * db > tol_sq {
            continue;
        }

        img.put_pixel(x, y, Rgba([px[0], px[1], px[2], 0]));

        let neighbors = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (nx, ny) in neighbors {
            if nx < w && ny < h {
                let nidx = (ny * w + nx) as usize;
                if !visited[nidx] {
                    visited[nidx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
    }
}

fn compute_dominant_color(img: &RgbaImage, alpha_threshold: u8) -> [u8; 3] {
    let mut sum_r = 0.0f64;
    let mut sum_g = 0.0f64;
    let mut sum_b = 0.0f64;
    let mut weight_sum = 0.0f64;

    for px in img.pixels() {
        if px[3] < alpha_threshold {
            continue;
        }
        let r = px[0] as f64;
        let g = px[1] as f64;
        let b = px[2] as f64;
        // Weight saturated pixels slightly higher so colorful logos pick up their signature hue.
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let sat_weight = 1.0 + (max_c - min_c) / 64.0;
        let w = (px[3] as f64 / 255.0) * sat_weight;
        sum_r += r * w;
        sum_g += g * w;
        sum_b += b * w;
        weight_sum += w;
    }

    if weight_sum <= 0.0 {
        return [230, 236, 245];
    }

    [
        (sum_r / weight_sum).round().clamp(0.0, 255.0) as u8,
        (sum_g / weight_sum).round().clamp(0.0, 255.0) as u8,
        (sum_b / weight_sum).round().clamp(0.0, 255.0) as u8,
    ]
}

fn build_smoothed_mask(img: &RgbaImage, alpha_threshold: u8) -> Result<(Vec<f32>, u32, u32)> {
    let (src_w, src_h) = img.dimensions();
    if src_w == 0 || src_h == 0 {
        return Err(OpenBannerError::EmptyLogo);
    }

    let mut min_x = src_w;
    let mut min_y = src_h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..src_h {
        for x in 0..src_w {
            if img.get_pixel(x, y)[3] >= alpha_threshold {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if !found {
        return Err(OpenBannerError::EmptyLogo);
    }

    let crop_w = (max_x - min_x + 1) as f32;
    let crop_h = (max_y - min_y + 1) as f32;
    let scale = (MASK_INTERIOR as f32 / crop_w).min(MASK_INTERIOR as f32 / crop_h);
    let draw_w = crop_w * scale;
    let draw_h = crop_h * scale;
    let offset_x = MASK_PAD as f32 + (MASK_INTERIOR as f32 - draw_w) * 0.5;
    let offset_y = MASK_PAD as f32 + (MASK_INTERIOR as f32 - draw_h) * 0.5;

    let mut raw = vec![0.0f32; (MASK_SIZE * MASK_SIZE) as usize];
    for y in 0..MASK_SIZE {
        for x in 0..MASK_SIZE {
            let sx = min_x as f32 + (x as f32 + 0.5 - offset_x) / scale - 0.5;
            let sy = min_y as f32 + (y as f32 + 0.5 - offset_y) / scale - 0.5;
            if sx >= -0.5 && sy >= -0.5 && sx <= src_w as f32 - 0.5 && sy <= src_h as f32 - 0.5 {
                raw[(y * MASK_SIZE + x) as usize] = sample_alpha_bilinear(img, sx, sy);
            }
        }
    }

    // Light 3x3 Gaussian blur eliminates staircase jaggies on low-res raster logos.
    let mut smoothed = vec![0.0f32; (MASK_SIZE * MASK_SIZE) as usize];
    for y in 1..(MASK_SIZE - 1) {
        for x in 1..(MASK_SIZE - 1) {
            let idx = (y * MASK_SIZE + x) as usize;
            let tl = raw[((y - 1) * MASK_SIZE + (x - 1)) as usize];
            let tc = raw[((y - 1) * MASK_SIZE + x) as usize];
            let tr = raw[((y - 1) * MASK_SIZE + (x + 1)) as usize];
            let ml = raw[(y * MASK_SIZE + (x - 1)) as usize];
            let mc = raw[idx];
            let mr = raw[(y * MASK_SIZE + (x + 1)) as usize];
            let bl = raw[((y + 1) * MASK_SIZE + (x - 1)) as usize];
            let bc = raw[((y + 1) * MASK_SIZE + x) as usize];
            let br = raw[((y + 1) * MASK_SIZE + (x + 1)) as usize];

            smoothed[idx] =
                (tl + tr + bl + br + 2.0 * (tc + ml + mr + bc) + 4.0 * mc) * (1.0 / 16.0);
        }
    }

    Ok((smoothed, MASK_SIZE, MASK_SIZE))
}

fn sample_alpha_bilinear(img: &RgbaImage, x: f32, y: f32) -> f32 {
    let (w, h) = img.dimensions();
    let x0 = x.floor().clamp(0.0, (w - 1) as f32) as u32;
    let y0 = y.floor().clamp(0.0, (h - 1) as f32) as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = (x - x0 as f32).clamp(0.0, 1.0);
    let fy = (y - y0 as f32).clamp(0.0, 1.0);

    let a00 = img.get_pixel(x0, y0)[3] as f32 / 255.0;
    let a10 = img.get_pixel(x1, y0)[3] as f32 / 255.0;
    let a01 = img.get_pixel(x0, y1)[3] as f32 / 255.0;
    let a11 = img.get_pixel(x1, y1)[3] as f32 / 255.0;

    let top = a00 + (a10 - a00) * fx;
    let bot = a01 + (a11 - a01) * fx;
    top + (bot - top) * fy
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum GridEdge {
    H(u32, u32),
    V(u32, u32),
}

fn lerp_crossing(a0: f32, a1: f32, iso: f32) -> f32 {
    let denom = a1 - a0;
    if denom.abs() < 1e-6 {
        0.5
    } else {
        ((iso - a0) / denom).clamp(0.02, 0.98)
    }
}

fn edge_point(mask: &[f32], w: u32, h: u32, edge: GridEdge, iso: f32) -> Vec2 {
    match edge {
        GridEdge::H(x, y) => {
            let a0 = mask[(y * w + x) as usize];
            let a1 = mask[(y * w + x + 1) as usize];
            let t = lerp_crossing(a0, a1, iso);
            Vec2::new(x as f32 + t, (h - 1) as f32 - y as f32)
        }
        GridEdge::V(x, y) => {
            let a0 = mask[(y * w + x) as usize];
            let a1 = mask[((y + 1) * w + x) as usize];
            let t = lerp_crossing(a0, a1, iso);
            Vec2::new(x as f32, (h - 1) as f32 - (y as f32 + t))
        }
    }
}

fn marching_squares(mask: &[f32], w: u32, h: u32, iso: f32) -> Vec<Vec<Vec2>> {
    let mut adj: HashMap<GridEdge, GridEdge> = HashMap::new();

    for y in 0..(h - 1) {
        for x in 0..(w - 1) {
            let tl = mask[(y * w + x) as usize];
            let tr = mask[(y * w + x + 1) as usize];
            let br = mask[((y + 1) * w + x + 1) as usize];
            let bl = mask[((y + 1) * w + x) as usize];

            let idx = ((tl >= iso) as u8) << 3
                | ((tr >= iso) as u8) << 2
                | ((br >= iso) as u8) << 1
                | ((bl >= iso) as u8);

            let top = GridEdge::H(x, y);
            let right = GridEdge::V(x + 1, y);
            let bottom = GridEdge::H(x, y + 1);
            let left = GridEdge::V(x, y);

            // Directed segments keep solid interior on the LEFT in Y-up coordinates.
            match idx {
                0 | 15 => {}
                1 => {
                    adj.insert(bottom, left);
                }
                2 => {
                    adj.insert(right, bottom);
                }
                3 => {
                    adj.insert(right, left);
                }
                4 => {
                    adj.insert(top, right);
                }
                5 => {
                    let center = (tl + tr + br + bl) * 0.25;
                    if center >= iso {
                        adj.insert(top, left);
                        adj.insert(bottom, right);
                    } else {
                        adj.insert(top, right);
                        adj.insert(bottom, left);
                    }
                }
                6 => {
                    adj.insert(top, bottom);
                }
                7 => {
                    adj.insert(top, left);
                }
                8 => {
                    adj.insert(left, top);
                }
                9 => {
                    adj.insert(bottom, top);
                }
                10 => {
                    let center = (tl + tr + br + bl) * 0.25;
                    if center >= iso {
                        adj.insert(left, bottom);
                        adj.insert(right, top);
                    } else {
                        adj.insert(left, top);
                        adj.insert(right, bottom);
                    }
                }
                11 => {
                    adj.insert(right, top);
                }
                12 => {
                    adj.insert(left, right);
                }
                13 => {
                    adj.insert(bottom, right);
                }
                14 => {
                    adj.insert(left, bottom);
                }
                _ => {}
            }
        }
    }

    let mut loops = Vec::new();
    while let Some(&start) = adj.keys().next() {
        let mut chain = Vec::new();
        let mut curr = start;
        while let Some(next) = adj.remove(&curr) {
            chain.push(edge_point(mask, w, h, curr, iso));
            curr = next;
            if curr == start {
                break;
            }
        }
        if chain.len() >= 3 {
            loops.push(chain);
        }
    }
    loops
}

fn rdp_closed(pts: &[Vec2], epsilon: f32) -> Vec<Vec2> {
    if pts.len() <= 4 {
        return pts.to_vec();
    }

    // Split closed loop at the pair of vertices farthest from index 0.
    let mut split_idx = pts.len() / 2;
    let mut max_dist_sq = -1.0f32;
    for (i, p) in pts.iter().enumerate().skip(1) {
        let d = p.distance_squared(pts[0]);
        if d > max_dist_sq {
            max_dist_sq = d;
            split_idx = i;
        }
    }

    let mut part1 = rdp_open(&pts[..=split_idx], epsilon);
    let mut open2 = pts[split_idx..].to_vec();
    open2.push(pts[0]);
    let part2 = rdp_open(&open2, epsilon);

    // Join while avoiding duplicate junction vertices.
    if part1.len() > 1 {
        part1.pop();
    }
    part1.extend_from_slice(&part2[..part2.len().saturating_sub(1)]);
    part1
}

fn rdp_open(pts: &[Vec2], epsilon: f32) -> Vec<Vec2> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }

    let a = pts[0];
    let b = pts[pts.len() - 1];
    let ab = b - a;
    let ab_len_sq = ab.length_squared();

    let mut best_idx = 0;
    let mut best_dist = -1.0f32;
    for (i, &p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = if ab_len_sq < 1e-8 {
            p.distance(a)
        } else {
            ((p.x - a.x) * ab.y - (p.y - a.y) * ab.x).abs() / ab_len_sq.sqrt()
        };
        if d > best_dist {
            best_dist = d;
            best_idx = i;
        }
    }

    if best_dist > epsilon {
        let mut left = rdp_open(&pts[..=best_idx], epsilon);
        let right = rdp_open(&pts[best_idx..], epsilon);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

fn signed_area(pts: &[Vec2]) -> f32 {
    let n = pts.len();
    let mut sum = 0.0f32;
    for i in 0..n {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % n];
        sum += p0.x * p1.y - p1.x * p0.y;
    }
    sum * 0.5
}

fn point_in_polygon(pt: Vec2, poly: &[Vec2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let pi = poly[i];
        let pj = poly[j];
        let intersects = ((pi.y > pt.y) != (pj.y > pt.y))
            && (pt.x < (pj.x - pi.x) * (pt.y - pi.y) / (pj.y - pi.y + 1e-12) + pi.x);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn nest_loops_with_holes(
    loops: &mut [(Vec<Vec2>, f32)],
    grid_w: u32,
    grid_h: u32,
) -> Vec<PolygonWithHoles> {
    // Sort largest absolute area first so parents precede children.
    loops.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));

    let n = loops.len();
    let mut parent = vec![None::<usize>; n];
    for i in 0..n {
        let sample = loops[i].0[0];
        for j in (0..i).rev() {
            if point_in_polygon(sample, &loops[j].0) {
                parent[i] = Some(j);
                break;
            }
        }
    }

    let mut depth = vec![0usize; n];
    for i in 0..n {
        let mut d = 0;
        let mut curr = parent[i];
        while let Some(p) = curr {
            d += 1;
            curr = parent[p];
        }
        depth[i] = d;
    }

    // Normalize coordinates around (0, 0) within [-1, 1] using the interior logo span.
    let cx = (grid_w as f32 - 1.0) * 0.5;
    let cy = (grid_h as f32 - 1.0) * 0.5;
    let half_span = (MASK_INTERIOR as f32) * 0.5;
    let normalize = |pts: &[Vec2], expect_ccw: bool| -> Vec<Vec2> {
        let mut out: Vec<Vec2> = pts
            .iter()
            .map(|p| Vec2::new((p.x - cx) / half_span, (p.y - cy) / half_span))
            .collect();
        let area = signed_area(&out);
        if (expect_ccw && area < 0.0) || (!expect_ccw && area > 0.0) {
            out.reverse();
        }
        out
    };

    let mut result = Vec::new();
    for i in 0..n {
        if depth[i].is_multiple_of(2) {
            let outer = normalize(&loops[i].0, true);
            let mut holes = Vec::new();
            for j in (i + 1)..n {
                if parent[j] == Some(i) && depth[j] % 2 == 1 {
                    holes.push(normalize(&loops[j].0, false));
                }
            }
            result.push(PolygonWithHoles { outer, holes });
        }
    }

    result
}
