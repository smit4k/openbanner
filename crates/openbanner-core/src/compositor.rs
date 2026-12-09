use std::f32::consts::{FRAC_PI_2, TAU};

use image::{Rgba, RgbaImage};

use crate::renderer::RenderedLayer;
use crate::scene::{BackgroundConfig, HandsPreset, RenderConfig};

const CLASSIC_LEFT_BYTES: &[u8] = include_bytes!("../../../assets/hands/classic-left.png");
const CLASSIC_RIGHT_BYTES: &[u8] = include_bytes!("../../../assets/hands/classic-right.png");
const CHROME_LEFT_BYTES: &[u8] = include_bytes!("../../../assets/hands/chrome-left.png");
const CHROME_RIGHT_BYTES: &[u8] = include_bytes!("../../../assets/hands/chrome-right.png");

/// Pre-decoded built-in and custom hand PNG overlays.
pub struct HandLibrary {
    /// Default illustrated left hand.
    pub classic_left: RgbaImage,
    /// Default illustrated right hand.
    pub classic_right: RgbaImage,
    /// Metallic chrome left hand.
    pub chrome_left: RgbaImage,
    /// Metallic chrome right hand.
    pub chrome_right: RgbaImage,
    /// Optional user-uploaded left hand PNG.
    pub custom_left: Option<RgbaImage>,
    /// Optional user-uploaded right hand PNG.
    pub custom_right: Option<RgbaImage>,
}

impl HandLibrary {
    /// Decodes all bundled hand PNG assets once.
    pub fn load_bundled() -> Self {
        let decode = |bytes: &[u8]| -> RgbaImage {
            image::load_from_memory(bytes)
                .map(|img| img.to_rgba8())
                .unwrap_or_else(|_| RgbaImage::new(1, 1))
        };
        Self {
            classic_left: decode(CLASSIC_LEFT_BYTES),
            classic_right: decode(CLASSIC_RIGHT_BYTES),
            chrome_left: decode(CHROME_LEFT_BYTES),
            chrome_right: decode(CHROME_RIGHT_BYTES),
            custom_left: None,
            custom_right: None,
        }
    }

    fn resolve_pair(&self, preset: HandsPreset) -> Option<(&RgbaImage, &RgbaImage)> {
        match preset {
            HandsPreset::ClassicPoint => Some((&self.classic_left, &self.classic_right)),
            HandsPreset::ChromeGlove => Some((&self.chrome_left, &self.chrome_right)),
            HandsPreset::Custom => match (&self.custom_left, &self.custom_right) {
                (Some(l), Some(r)) => Some((l, r)),
                (Some(l), None) => Some((l, &self.classic_right)),
                (None, Some(r)) => Some((&self.classic_left, r)),
                (None, None) => Some((&self.classic_left, &self.classic_right)),
            },
            HandsPreset::None => None,
        }
    }
}

/// Composites the background, 3D logo layer, and left/right pointing hand PNGs.
pub fn composite_frame(
    logo_layer: &RenderedLayer,
    config: &RenderConfig,
    hands: &HandLibrary,
    custom_bg: Option<&RgbaImage>,
    t: f32,
) -> RgbaImage {
    let w = logo_layer.width;
    let h = logo_layer.height;
    let mut canvas = render_background(w, h, &config.background, custom_bg);

    if !config.hands.in_front {
        composite_hands(&mut canvas, config, hands, t);
    }

    composite_logo_layer(&mut canvas, logo_layer);

    if config.hands.in_front {
        composite_hands(&mut canvas, config, hands, t);
    }

    canvas
}

fn render_background(
    width: u32,
    height: u32,
    bg: &BackgroundConfig,
    custom_bg: Option<&RgbaImage>,
) -> RgbaImage {
    let mut img = RgbaImage::new(width, height);
    match bg {
        BackgroundConfig::Transparent => img,
        BackgroundConfig::Solid { color } => {
            for px in img.pixels_mut() {
                *px = Rgba(*color);
            }
            img
        }
        BackgroundConfig::StudioDark => {
            fill_gradient_with_spotlight(&mut img, [11, 13, 20], [5, 6, 10], true);
            img
        }
        BackgroundConfig::Gradient {
            top,
            bottom,
            spotlight,
        } => {
            fill_gradient_with_spotlight(&mut img, *top, *bottom, *spotlight);
            img
        }
        BackgroundConfig::CustomImage => {
            if let Some(src) = custom_bg {
                draw_cover_image(&mut img, src);
            } else {
                fill_gradient_with_spotlight(&mut img, [11, 13, 20], [5, 6, 10], true);
            }
            img
        }
    }
}

fn fill_gradient_with_spotlight(
    img: &mut RgbaImage,
    top: [u8; 3],
    bottom: [u8; 3],
    spotlight: bool,
) {
    let (w, h) = img.dimensions();
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let aspect = wf / hf;

    for y in 0..h {
        let ty = y as f32 / (hf - 1.0).max(1.0);
        let base_r = top[0] as f32 + (bottom[0] as f32 - top[0] as f32) * ty;
        let base_g = top[1] as f32 + (bottom[1] as f32 - top[1] as f32) * ty;
        let base_b = top[2] as f32 + (bottom[2] as f32 - top[2] as f32) * ty;

        for x in 0..w {
            let mut r = base_r;
            let mut g = base_g;
            let mut b = base_b;

            if spotlight {
                let nx = (x as f32 / wf - 0.5) * aspect.min(1.6);
                let ny = y as f32 / hf - 0.5;
                let dist = (nx * nx + ny * ny).sqrt();
                let glow = (1.0 - (dist / 0.72).clamp(0.0, 1.0)).powi(2);
                r += glow * 26.0;
                g += glow * 32.0;
                b += glow * 48.0;
            }

            img.put_pixel(
                x,
                y,
                Rgba([
                    r.round().clamp(0.0, 255.0) as u8,
                    g.round().clamp(0.0, 255.0) as u8,
                    b.round().clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
}

fn draw_cover_image(dst: &mut RgbaImage, src: &RgbaImage) {
    let (dw, dh) = dst.dimensions();
    let (sw, sh) = src.dimensions();
    if sw == 0 || sh == 0 {
        return;
    }

    let scale = (dw as f32 / sw as f32).max(dh as f32 / sh as f32);
    let draw_w = sw as f32 * scale;
    let draw_h = sh as f32 * scale;
    let off_x = (dw as f32 - draw_w) * 0.5;
    let off_y = (dh as f32 - draw_h) * 0.5;

    for y in 0..dh {
        for x in 0..dw {
            let sx = ((x as f32 - off_x) / scale).clamp(0.0, (sw - 1) as f32);
            let sy = ((y as f32 - off_y) / scale).clamp(0.0, (sh - 1) as f32);
            let px = sample_rgba_bilinear(src, sx, sy);
            dst.put_pixel(
                x,
                y,
                Rgba([
                    px[0].round().clamp(0.0, 255.0) as u8,
                    px[1].round().clamp(0.0, 255.0) as u8,
                    px[2].round().clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
}

fn composite_logo_layer(canvas: &mut RgbaImage, layer: &RenderedLayer) {
    for (dst, src) in canvas.pixels_mut().zip(layer.pixels.iter()) {
        let sa = src[3].clamp(0.0, 1.0);
        if sa <= 1e-4 {
            continue;
        }
        let sr = linear_to_srgb_f(src[0]);
        let sg = linear_to_srgb_f(src[1]);
        let sb = linear_to_srgb_f(src[2]);

        let da = dst[3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);

        // Premultiplied-friendly over blend so bloom halos look soft even over transparent alpha.
        let dr = dst[0] as f32;
        let dg = dst[1] as f32;
        let db = dst[2] as f32;

        let out_r = (sr * 255.0 + dr * (1.0 - sa)).clamp(0.0, 255.0);
        let out_g = (sg * 255.0 + dg * (1.0 - sa)).clamp(0.0, 255.0);
        let out_b = (sb * 255.0 + db * (1.0 - sa)).clamp(0.0, 255.0);

        *dst = Rgba([
            out_r.round() as u8,
            out_g.round() as u8,
            out_b.round() as u8,
            (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
        ]);
    }
}

fn composite_hands(canvas: &mut RgbaImage, config: &RenderConfig, hands: &HandLibrary, t: f32) {
    let Some((left_img, right_img)) = hands.resolve_pair(config.hands.preset) else {
        return;
    };

    let (w, h) = canvas.dimensions();
    let wf = w as f32;
    let hf = h as f32;
    let hand_scale = config.hands.scale.clamp(0.3, 2.0);
    let target_w = (wf * 0.31).min(hf * 0.56) * hand_scale;

    let bob_phase = t.rem_euclid(1.0) * TAU + FRAC_PI_2;
    let bob_y = bob_phase.sin() * config.hands.bob_amplitude * hf;
    let spread_px = config.hands.spread_x * wf * 0.18;
    let base_center_y = hf * (0.52 + config.hands.offset_y) + bob_y;

    // Left hand anchored flush to left edge, pointing inward.
    let (lw, lh) = left_img.dimensions();
    if lw > 0 && lh > 0 {
        let draw_w = target_w;
        let draw_h = target_w * (lh as f32 / lw as f32);
        let x0 = spread_px;
        let y0 = base_center_y - draw_h * 0.5;
        blit_overlay_bilinear(canvas, left_img, x0, y0, draw_w, draw_h);
    }

    // Right hand anchored flush to right edge, pointing inward.
    let (rw, rh) = right_img.dimensions();
    if rw > 0 && rh > 0 {
        let draw_w = target_w;
        let draw_h = target_w * (rh as f32 / rw as f32);
        let x0 = wf - draw_w - spread_px;
        let y0 = base_center_y - draw_h * 0.5;
        blit_overlay_bilinear(canvas, right_img, x0, y0, draw_w, draw_h);
    }
}

fn blit_overlay_bilinear(
    canvas: &mut RgbaImage,
    overlay: &RgbaImage,
    dst_x: f32,
    dst_y: f32,
    dst_w: f32,
    dst_h: f32,
) {
    let (cw, ch) = canvas.dimensions();
    let (ow, oh) = overlay.dimensions();
    if dst_w <= 1.0 || dst_h <= 1.0 || ow == 0 || oh == 0 {
        return;
    }

    let min_x = dst_x.floor().max(0.0) as u32;
    let max_x = (dst_x + dst_w).ceil().min(cw as f32) as u32;
    let min_y = dst_y.floor().max(0.0) as u32;
    let max_y = (dst_y + dst_h).ceil().min(ch as f32) as u32;

    let scale_x = (ow as f32 - 1.0) / dst_w;
    let scale_y = (oh as f32 - 1.0) / dst_h;

    for y in min_y..max_y {
        let sy = ((y as f32 + 0.5 - dst_y) * scale_y).clamp(0.0, (oh - 1) as f32);
        for x in min_x..max_x {
            let sx = ((x as f32 + 0.5 - dst_x) * scale_x).clamp(0.0, (ow - 1) as f32);
            let src = sample_rgba_bilinear(overlay, sx, sy);
            let sa = (src[3] / 255.0).clamp(0.0, 1.0);
            if sa <= 1e-4 {
                continue;
            }

            let dst = canvas.get_pixel_mut(x, y);
            let da = dst[3] as f32 / 255.0;
            let inv_sa = 1.0 - sa;
            let out_a = sa + da * inv_sa;

            let out_r = src[0] * sa + dst[0] as f32 * inv_sa;
            let out_g = src[1] * sa + dst[1] as f32 * inv_sa;
            let out_b = src[2] * sa + dst[2] as f32 * inv_sa;

            *dst = Rgba([
                out_r.round().clamp(0.0, 255.0) as u8,
                out_g.round().clamp(0.0, 255.0) as u8,
                out_b.round().clamp(0.0, 255.0) as u8,
                (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
            ]);
        }
    }
}

fn sample_rgba_bilinear(img: &RgbaImage, x: f32, y: f32) -> [f32; 4] {
    let (w, h) = img.dimensions();
    let x0 = x.floor().clamp(0.0, (w - 1) as f32) as u32;
    let y0 = y.floor().clamp(0.0, (h - 1) as f32) as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = (x - x0 as f32).clamp(0.0, 1.0);
    let fy = (y - y0 as f32).clamp(0.0, 1.0);

    let p00 = img.get_pixel(x0, y0).0;
    let p10 = img.get_pixel(x1, y0).0;
    let p01 = img.get_pixel(x0, y1).0;
    let p11 = img.get_pixel(x1, y1).0;

    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = p00[c] as f32 + (p10[c] as f32 - p00[c] as f32) * fx;
        let bot = p01[c] as f32 + (p11[c] as f32 - p01[c] as f32) * fx;
        out[c] = top + (bot - top) * fy;
    }
    out
}

#[inline]
fn linear_to_srgb_f(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}
