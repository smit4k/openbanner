use std::f32::consts::{PI, TAU};

use glam::{Mat3, Mat4, Vec3, Vec4};

use crate::extrude::LogoMesh;
use crate::scene::{LightingConfig, MaterialPreset, RenderConfig};

/// Linear-space RGBA framebuffer produced by the 3D rasterizer (before final sRGB compositing).
pub struct RenderedLayer {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Premultiplied linear HDR-ish / tone-mapped RGBA pixels (`[r, g, b, a]`).
    pub pixels: Vec<[f32; 4]>,
}

struct MaterialParams {
    base_color: Vec3,
    metallic: f32,
    roughness: f32,
}

/// Renders the extruded 3D logo mesh at loop progress `t` in `[0.0, 1.0)`.
pub fn render_logo_3d(
    mesh: &LogoMesh,
    config: &RenderConfig,
    width: u32,
    height: u32,
    t: f32,
) -> RenderedLayer {
    let ss = config.supersample.clamp(1, 2) as u32;
    let rw = width * ss;
    let rh = height * ss;

    let mut hdr_buf = vec![[0.0f32; 4]; (rw * rh) as usize];
    let mut depth_buf = vec![f32::INFINITY; (rw * rh) as usize];

    let mat = resolve_material(config);
    let cam_pos = Vec3::new(0.0, 0.0, 4.1);
    let aspect = rw as f32 / rh as f32;
    let fov_rad = 38.0f32.to_radians();
    let proj = Mat4::perspective_rh(fov_rad, aspect, 0.1, 25.0);
    let view = Mat4::look_at_rh(cam_pos, Vec3::ZERO, Vec3::Y);

    let phase = t.rem_euclid(1.0) * TAU;
    let yaw = phase * config.animation.spin_direction;
    let wobble = (phase * 2.0).sin() * config.animation.wobble_deg.to_radians();
    let pitch = config.animation.tilt_x_deg.to_radians() + wobble;
    let roll = config.animation.tilt_z_deg.to_radians();
    let float_y = phase.sin() * config.animation.float_amplitude;

    let scale = config.logo_scale.clamp(0.2, 1.8) * aspect.min(1.0);
    let model = Mat4::from_translation(Vec3::new(0.0, float_y, 0.0))
        * Mat4::from_rotation_z(roll)
        * Mat4::from_rotation_x(pitch)
        * Mat4::from_rotation_y(yaw)
        * Mat4::from_scale(Vec3::splat(scale));

    let normal_mat = Mat3::from_mat4(model).inverse().transpose();
    let view_proj = proj * view;

    // Transform all vertices once per frame.
    let mut world_pos = Vec::with_capacity(mesh.vertices.len());
    let mut world_norm = Vec::with_capacity(mesh.vertices.len());
    let mut clip_pos = Vec::with_capacity(mesh.vertices.len());

    let half_w = rw as f32 * 0.5;
    let half_h = rh as f32 * 0.5;

    for v in &mesh.vertices {
        let wp4 = model * Vec4::new(v.position.x, v.position.y, v.position.z, 1.0);
        let wp = wp4.truncate();
        let wn = (normal_mat * v.normal).normalize_or_zero();
        let cp = view_proj * wp4;

        world_pos.push(wp);
        world_norm.push(wn);
        clip_pos.push(cp);
    }

    let (key_dir, rim_dir) = compute_light_dirs(&config.lighting);

    for &[i0, i1, i2] in &mesh.indices {
        let c0 = clip_pos[i0 as usize];
        let c1 = clip_pos[i1 as usize];
        let c2 = clip_pos[i2 as usize];

        if c0.w <= 0.05 || c1.w <= 0.05 || c2.w <= 0.05 {
            continue;
        }

        let inv_w0 = 1.0 / c0.w;
        let inv_w1 = 1.0 / c1.w;
        let inv_w2 = 1.0 / c2.w;

        let sx0 = (c0.x * inv_w0 + 1.0) * half_w;
        let sy0 = (1.0 - c0.y * inv_w0) * half_h;
        let sz0 = c0.z * inv_w0;

        let sx1 = (c1.x * inv_w1 + 1.0) * half_w;
        let sy1 = (1.0 - c1.y * inv_w1) * half_h;
        let sz1 = c1.z * inv_w1;

        let sx2 = (c2.x * inv_w2 + 1.0) * half_w;
        let sy2 = (1.0 - c2.y * inv_w2) * half_h;
        let sz2 = c2.z * inv_w2;

        // Screen-space Y-down CCW has negative signed area; cull backfaces.
        let area = (sx1 - sx0) * (sy2 - sy0) - (sy1 - sy0) * (sx2 - sx0);
        if area >= -1e-4 {
            continue;
        }
        let inv_area = 1.0 / area;

        let min_x = sx0.min(sx1).min(sx2).floor().max(0.0) as i32;
        let max_x = sx0.max(sx1).max(sx2).ceil().min((rw - 1) as f32) as i32;
        let min_y = sy0.min(sy1).min(sy2).floor().max(0.0) as i32;
        let max_y = sy0.max(sy1).max(sy2).ceil().min((rh - 1) as f32) as i32;

        if min_x > max_x || min_y > max_y {
            continue;
        }

        let wp0 = world_pos[i0 as usize] * inv_w0;
        let wp1 = world_pos[i1 as usize] * inv_w1;
        let wp2 = world_pos[i2 as usize] * inv_w2;

        let wn0 = world_norm[i0 as usize] * inv_w0;
        let wn1 = world_norm[i1 as usize] * inv_w1;
        let wn2 = world_norm[i2 as usize] * inv_w2;

        // Edge coefficients for incremental stepping (note negative area -> flip signs).
        let e0_dx = (sy1 - sy2) * inv_area;
        let e0_dy = (sx2 - sx1) * inv_area;
        let e1_dx = (sy2 - sy0) * inv_area;
        let e1_dy = (sx0 - sx2) * inv_area;
        let e2_dx = (sy0 - sy1) * inv_area;
        let e2_dy = (sx1 - sx0) * inv_area;

        let start_px = min_x as f32 + 0.5;
        let start_py = min_y as f32 + 0.5;

        let mut row_b0 =
            ((sx2 - sx1) * (start_py - sy1) - (sy2 - sy1) * (start_px - sx1)) * inv_area;
        let mut row_b1 =
            ((sx0 - sx2) * (start_py - sy2) - (sy0 - sy2) * (start_px - sx2)) * inv_area;
        let mut row_b2 =
            ((sx1 - sx0) * (start_py - sy0) - (sy1 - sy0) * (start_px - sx0)) * inv_area;

        for y in min_y..=max_y {
            let mut b0 = row_b0;
            let mut b1 = row_b1;
            let mut b2 = row_b2;
            let row_offset = (y as u32 * rw) as usize;

            for x in min_x..=max_x {
                if b0 >= -1e-5 && b1 >= -1e-5 && b2 >= -1e-5 {
                    let z = b0 * sz0 + b1 * sz1 + b2 * sz2;
                    let idx = row_offset + x as usize;
                    if z < depth_buf[idx] {
                        depth_buf[idx] = z;

                        let w_rec = 1.0 / (b0 * inv_w0 + b1 * inv_w1 + b2 * inv_w2);
                        let p = (wp0 * b0 + wp1 * b1 + wp2 * b2) * w_rec;
                        let n = ((wn0 * b0 + wn1 * b1 + wn2 * b2) * w_rec).normalize_or_zero();

                        let shaded = shade_material_pbr(
                            p,
                            n,
                            cam_pos,
                            &mat,
                            &config.lighting,
                            key_dir,
                            rim_dir,
                        );
                        hdr_buf[idx] = [shaded.x, shaded.y, shaded.z, 1.0];
                    }
                }

                b0 += e0_dx;
                b1 += e1_dx;
                b2 += e2_dx;
            }

            row_b0 += e0_dy;
            row_b1 += e1_dy;
            row_b2 += e2_dy;
        }
    }

    if config.lighting.bloom_enabled && config.lighting.bloom_intensity > 0.001 {
        apply_bloom(&mut hdr_buf, rw, rh, config.lighting.bloom_intensity);
    }

    // Tone-map HDR values into [0, 1] linear display space and downsample if supersampled.
    let final_pixels = if ss > 1 {
        downsample_and_tonemap(&hdr_buf, rw, rh, ss)
    } else {
        hdr_buf
            .into_iter()
            .map(|px| [aces_filmic(px[0]), aces_filmic(px[1]), aces_filmic(px[2]), px[3]])
            .collect()
    };

    RenderedLayer {
        width,
        height,
        pixels: final_pixels,
    }
}

fn resolve_material(config: &RenderConfig) -> MaterialParams {
    let r = config.roughness.clamp(0.03, 0.75);
    match config.material {
        MaterialPreset::GlossyPlastic => {
            let linear = Vec3::new(
                srgb_to_linear(config.custom_color[0]),
                srgb_to_linear(config.custom_color[1]),
                srgb_to_linear(config.custom_color[2]),
            );
            MaterialParams {
                base_color: linear,
                metallic: 0.0,
                roughness: r,
            }
        }
        MaterialPreset::LiquidChrome => MaterialParams {
            base_color: Vec3::new(0.91, 0.94, 0.98),
            metallic: 1.0,
            roughness: r,
        },
        MaterialPreset::Gold => MaterialParams {
            base_color: Vec3::new(1.0, 0.77, 0.31),
            metallic: 1.0,
            roughness: r.max(0.05),
        },
        MaterialPreset::RoseGold => MaterialParams {
            base_color: Vec3::new(0.96, 0.65, 0.58),
            metallic: 1.0,
            roughness: r.max(0.05),
        },
        MaterialPreset::Obsidian => MaterialParams {
            base_color: Vec3::new(0.09, 0.10, 0.14),
            metallic: 0.94,
            roughness: r.max(0.04),
        },
        MaterialPreset::CustomChrome => {
            let linear = Vec3::new(
                srgb_to_linear(config.custom_color[0]),
                srgb_to_linear(config.custom_color[1]),
                srgb_to_linear(config.custom_color[2]),
            );
            // Keep a minimal reflectance floor so pure-black logos still catch chrome studio light.
            MaterialParams {
                base_color: linear.max(Vec3::splat(0.06)),
                metallic: 1.0,
                roughness: r,
            }
        }
    }
}

fn compute_light_dirs(lighting: &LightingConfig) -> (Vec3, Vec3) {
    let az = lighting.azimuth_deg.to_radians();
    let el = lighting.elevation_deg.to_radians();
    let key = Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize();
    let rim = Vec3::new(-key.x * 0.85, 0.45, -0.75).normalize();
    (key, rim)
}

fn shade_material_pbr(
    world_pos: Vec3,
    normal: Vec3,
    cam_pos: Vec3,
    mat: &MaterialParams,
    lighting: &LightingConfig,
    key_dir: Vec3,
    rim_dir: Vec3,
) -> Vec3 {
    let n = normal.normalize_or_zero();
    let v = (cam_pos - world_pos).normalize_or_zero();
    let n_dot_v = n.dot(v).clamp(0.001, 1.0);

    // Reflect vector for studio chrome environment sampling.
    let refl = (n * (2.0 * n.dot(v)) - v).normalize_or_zero();

    // Schlick Fresnel: conductors use base_color as F0.
    let f0 = Vec3::splat(0.04).lerp(mat.base_color, mat.metallic);
    let fresnel = f0 + (Vec3::ONE - f0) * (1.0 - n_dot_v).powi(5);

    let env_rot = lighting.env_rotation_deg.to_radians();
    let env_spec = if mat.metallic < 0.5 {
        sample_plastic_env(refl, mat.roughness, env_rot)
    } else {
        sample_studio_env(refl, mat.roughness, env_rot)
    } * lighting.env_intensity;
    let env_diff = sample_studio_env(n, 0.85, env_rot) * lighting.env_intensity;

    let diffuse_tint = mat.base_color * (1.0 - mat.metallic);
    let mut color = diffuse_tint * env_diff * 0.45 + env_spec * fresnel;

    // Key & rim directional GGX-like specular + subtle wrap diffuse.
    let key_col = Vec3::from_array(lighting.key_color) * lighting.key_intensity;
    let rim_col = Vec3::from_array(lighting.rim_color) * lighting.rim_intensity;

    color += eval_directional_light(n, v, key_dir, key_col, mat, fresnel);
    color += eval_directional_light(n, v, rim_dir, rim_col, mat, fresnel);

    // Subtle edge grazing rim highlight so silhouettes pop against dark studio backgrounds.
    let edge_glow = (1.0 - n_dot_v).powf(3.0) * 0.22;
    color += mat.base_color * edge_glow * lighting.env_intensity;

    color
}

fn eval_directional_light(
    n: Vec3,
    v: Vec3,
    l: Vec3,
    light_col: Vec3,
    mat: &MaterialParams,
    fresnel: Vec3,
) -> Vec3 {
    let n_dot_l = n.dot(l).max(0.0);
    if n_dot_l <= 0.0 {
        return Vec3::ZERO;
    }

    let h = (v + l).normalize_or_zero();
    let n_dot_h = n.dot(h).max(0.0);
    let n_dot_v = n.dot(v).clamp(0.001, 1.0);

    let alpha = (mat.roughness * mat.roughness).max(0.002);
    let a2 = alpha * alpha;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    let d = a2 / (PI * denom * denom + 1e-6);

    let k = (mat.roughness + 1.0).powi(2) * 0.125;
    let g_v = n_dot_v / (n_dot_v * (1.0 - k) + k);
    let g_l = n_dot_l / (n_dot_l * (1.0 - k) + k);
    let g = g_v * g_l;

    let spec = fresnel * (d * g / (4.0 * n_dot_v * n_dot_l + 1e-4)).min(12.0);
    let diff = mat.base_color * (1.0 - mat.metallic) * (1.0 / PI);

    (diff + spec) * light_col * n_dot_l
}

/// Procedural high-contrast studio reflection environment tailored for liquid chrome.
fn sample_studio_env(dir: Vec3, roughness: f32, env_rot_rad: f32) -> Vec3 {
    let (s, c) = env_rot_rad.sin_cos();
    let d = Vec3::new(dir.x * c - dir.z * s, dir.y, dir.x * s + dir.z * c);

    // High-contrast dark studio void + crisp sky tint for mirror-like chrome contrast.
    let sky_t = smoothstep(-0.35, 0.55, d.y);
    let floor_col = Vec3::new(0.025, 0.03, 0.045);
    let sky_col = Vec3::new(0.11, 0.14, 0.20);
    let mut env = floor_col.lerp(sky_col, sky_t);

    // Classic chrome horizon band: dark strip right below horizon, crisp silver reflection above.
    let blur = roughness.clamp(0.03, 0.9) * 0.30;
    let horizon_band =
        smoothstep(-0.05 - blur, 0.02 + blur, d.y) * (1.0 - smoothstep(0.12, 0.24 + blur, d.y));
    env += Vec3::new(1.65, 1.72, 1.85) * horizon_band * (1.05 - roughness * 0.55);

    // Diagonal overhead main softbox strip.
    let softbox1 = smoothstep(0.46 - blur, 0.70 + blur, d.y * 0.8 + d.x * 0.45 + d.z * 0.3);
    env += Vec3::new(2.7, 2.75, 2.85) * softbox1 * (1.05 - roughness * 0.6);

    // Secondary cool cyan-tinted side strip light.
    let side_angle = d.x * -0.82 + d.z * 0.57;
    let softbox2 = smoothstep(0.64 - blur, 0.86 + blur, side_angle)
        * smoothstep(-0.4, 0.1, d.y)
        * (1.0 - smoothstep(0.45, 0.8, d.y));
    env += Vec3::new(1.05, 1.50, 2.10) * softbox2 * (1.0 - roughness * 0.5);

    // Warm subtle rim kicker on opposite lower flank.
    let warm_angle = d.x * 0.7 + d.z * -0.71;
    let softbox3 = smoothstep(0.68 - blur, 0.90 + blur, warm_angle)
        * (1.0 - smoothstep(-0.1, 0.35, d.y));
    env += Vec3::new(1.30, 1.02, 0.78) * softbox3 * (1.0 - roughness * 0.5);

    env
}

fn sample_plastic_env(dir: Vec3, roughness: f32, env_rot_rad: f32) -> Vec3 {
    let (s, c) = env_rot_rad.sin_cos();
    let d = Vec3::new(dir.x * c - dir.z * s, dir.y, dir.x * s + dir.z * c);
    let blur = roughness.clamp(0.03, 0.9) * 0.45;

    let frontal_softbox = smoothstep(0.68 - blur, 0.86 + blur, d.z);
    let overhead_softbox = smoothstep(0.16 - blur, 0.38 + blur, d.y)
        * (1.0 - smoothstep(0.58 - blur, 0.78 + blur, d.y));
    let side_softbox = smoothstep(0.68 - blur, 0.88 + blur, d.x.abs());
    let sharpness = 1.0 - roughness.clamp(0.03, 0.9) * 0.45;

    Vec3::splat(0.06)
        + Vec3::new(7.8, 7.7, 7.5) * frontal_softbox * sharpness
        + Vec3::new(3.2, 3.35, 3.5) * overhead_softbox * sharpness
        + Vec3::new(2.1, 2.3, 2.6) * side_softbox * sharpness
}

fn apply_bloom(buf: &mut [[f32; 4]], width: u32, height: u32, intensity: f32) {
    let len = (width * height) as usize;
    let mut bright = vec![[0.0f32; 3]; len];

    for (dst, src) in bright.iter_mut().zip(buf.iter()) {
        if src[3] > 0.0 {
            let lum = src[0] * 0.2126 + src[1] * 0.7152 + src[2] * 0.0722;
            if lum > 0.95 {
                let scale = (lum - 0.95) / lum.max(1e-4);
                *dst = [src[0] * scale, src[1] * scale, src[2] * scale];
            }
        }
    }

    let radius = ((height as f32 * 0.011).round() as i32).clamp(2, 10);
    let mut temp = vec![[0.0f32; 3]; len];

    // Two separable box-blur iterations approximate a smooth Gaussian glow without streaks.
    for _ in 0..2 {
        separable_box_blur(&bright, &mut temp, width, height, radius, true);
        separable_box_blur(&temp, &mut bright, width, height, radius, false);
    }

    for (dst, glow) in buf.iter_mut().zip(bright.iter()) {
        let gr = glow[0] * intensity;
        let gg = glow[1] * intensity;
        let gb = glow[2] * intensity;
        dst[0] += gr;
        dst[1] += gg;
        dst[2] += gb;
        let glow_alpha = (gr.max(gg).max(gb) * 0.65).clamp(0.0, 1.0);
        dst[3] = dst[3].max(glow_alpha);
    }
}

fn separable_box_blur(
    src: &[[f32; 3]],
    dst: &mut [[f32; 3]],
    width: u32,
    height: u32,
    radius: i32,
    horizontal: bool,
) {
    let w = width as i32;
    let h = height as i32;
    if horizontal {
        for y in 0..h {
            let row = (y * w) as usize;
            for x in 0..w {
                let x0 = (x - radius).max(0);
                let x1 = (x + radius).min(w - 1);
                let inv = 1.0 / (x1 - x0 + 1) as f32;
                let mut acc = [0.0f32; 3];
                for sx in x0..=x1 {
                    let c = src[row + sx as usize];
                    acc[0] += c[0];
                    acc[1] += c[1];
                    acc[2] += c[2];
                }
                dst[row + x as usize] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            }
        }
    } else {
        for y in 0..h {
            let y0 = (y - radius).max(0);
            let y1 = (y + radius).min(h - 1);
            let inv = 1.0 / (y1 - y0 + 1) as f32;
            for x in 0..w {
                let mut acc = [0.0f32; 3];
                for sy in y0..=y1 {
                    let c = src[(sy * w + x) as usize];
                    acc[0] += c[0];
                    acc[1] += c[1];
                    acc[2] += c[2];
                }
                dst[(y * w + x) as usize] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            }
        }
    }
}

fn downsample_and_tonemap(hdr: &[[f32; 4]], rw: u32, rh: u32, ss: u32) -> Vec<[f32; 4]> {
    let out_w = rw / ss;
    let out_h = rh / ss;
    let inv_n = 1.0 / ((ss * ss) as f32);
    let mut out = Vec::with_capacity((out_w * out_h) as usize);

    for y in 0..out_h {
        for x in 0..out_w {
            let mut sum = [0.0f32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = hdr[((y * ss + sy) * rw + (x * ss + sx)) as usize];
                    sum[0] += aces_filmic(px[0]);
                    sum[1] += aces_filmic(px[1]);
                    sum[2] += aces_filmic(px[2]);
                    sum[3] += px[3];
                }
            }
            out.push([
                sum[0] * inv_n,
                sum[1] * inv_n,
                sum[2] * inv_n,
                sum[3] * inv_n,
            ]);
        }
    }
    out
}

#[inline]
fn aces_filmic(x: f32) -> f32 {
    let x = x.max(0.0);
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn srgb_to_linear(c: u8) -> f32 {
    let s = c as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glossy_plastic_uses_logo_color_and_dielectric_highlights() {
        let config = RenderConfig {
            material: MaterialPreset::GlossyPlastic,
            custom_color: [255, 64, 0],
            roughness: 0.12,
            ..RenderConfig::default()
        };

        let material = resolve_material(&config);

        assert_eq!(
            material.base_color,
            Vec3::new(1.0, srgb_to_linear(64), 0.0)
        );
        assert_eq!(material.metallic, 0.0);
        assert_eq!(material.roughness, 0.12);
    }

    #[test]
    fn default_plastic_lighting_preserves_color_without_clipping() {
        let config = RenderConfig {
            material: MaterialPreset::GlossyPlastic,
            custom_color: [220, 150, 130],
            ..RenderConfig::default()
        };
        let material = resolve_material(&config);
        let (key_dir, rim_dir) = compute_light_dirs(&config.lighting);
        let shaded = shade_material_pbr(
            Vec3::ZERO,
            Vec3::Z,
            Vec3::new(0.0, 0.0, 4.1),
            &material,
            &config.lighting,
            key_dir,
            rim_dir,
        );
        let mapped = Vec3::new(
            aces_filmic(shaded.x),
            aces_filmic(shaded.y),
            aces_filmic(shaded.z),
        );

        assert!(mapped.x > mapped.y * 1.2);
        assert!(mapped.max_element() < 0.9);
    }

    #[test]
    fn glossy_plastic_studio_light_has_a_clear_frontal_softbox() {
        let front_reflection = sample_plastic_env(Vec3::Z, 0.12, 0.0);
        let side_reflection = sample_plastic_env(Vec3::X, 0.12, 0.0);

        assert!(front_reflection.max_element() > side_reflection.max_element() * 2.0);
    }
}
