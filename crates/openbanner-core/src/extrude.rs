use std::f32::consts::FRAC_1_SQRT_2;

use glam::{Vec2, Vec3};

use crate::contour::PolygonWithHoles;
use crate::error::{OpenBannerError, Result};
use crate::scene::ExtrusionConfig;

/// Vertex in the extruded 3D logo mesh.
#[derive(Debug, Clone, Copy)]
pub struct MeshVertex {
    /// Local 3D position in normalized `[-1.0, 1.0]` logo space.
    pub position: Vec3,
    /// Unit surface normal in local space.
    pub normal: Vec3,
}

/// Indexed triangle mesh representing the 3D extruded logo.
#[derive(Debug, Clone)]
pub struct LogoMesh {
    /// Mesh vertices.
    pub vertices: Vec<MeshVertex>,
    /// Triangle index triples (`[i0, i1, i2]`).
    pub indices: Vec<[u32; 3]>,
}

/// Extrudes normalized 2D polygons (with holes) into a closed, beveled 3D triangle mesh.
pub fn extrude_logo_mesh(
    polygons: &[PolygonWithHoles],
    config: &ExtrusionConfig,
) -> Result<LogoMesh> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let half_depth = (config.depth * 0.5).max(0.01);
    let bevel_xy = config.bevel_size.clamp(0.0, half_depth * 0.8);
    let bevel_z = (bevel_xy * 0.85).min(half_depth * 0.45);

    for poly in polygons {
        extrude_single_polygon(poly, half_depth, bevel_xy, bevel_z, &mut vertices, &mut indices)?;
    }

    if indices.is_empty() {
        return Err(OpenBannerError::EmptyLogo);
    }

    Ok(LogoMesh { vertices, indices })
}

fn extrude_single_polygon(
    poly: &PolygonWithHoles,
    half_depth: f32,
    bevel_xy: f32,
    bevel_z: f32,
    vertices: &mut Vec<MeshVertex>,
    indices: &mut Vec<[u32; 3]>,
) -> Result<()> {
    // Build flat coordinate array and hole indices for earcutr.
    let mut coords = Vec::with_capacity((poly.outer.len() + poly.holes.iter().map(|h| h.len()).sum::<usize>()) * 2);
    let mut hole_indices = Vec::with_capacity(poly.holes.len());

    let mut all_pts: Vec<Vec2> = Vec::new();
    for p in &poly.outer {
        coords.push(p.x as f64);
        coords.push(p.y as f64);
        all_pts.push(*p);
    }
    for hole in &poly.holes {
        hole_indices.push(all_pts.len());
        for p in hole {
            coords.push(p.x as f64);
            coords.push(p.y as f64);
            all_pts.push(*p);
        }
    }

    let tri_indices = earcutr::earcut(&coords, &hole_indices, 2)
        .map_err(|e| OpenBannerError::Triangulation(format!("{e:?}")))?;

    // Front cap (+Z, subtle convex dome normal for sweeping liquid-chrome reflections)
    let front_base = vertices.len() as u32;
    for p in &all_pts {
        vertices.push(MeshVertex {
            position: Vec3::new(p.x, p.y, half_depth),
            normal: Vec3::new(p.x * 0.20, p.y * 0.20, 1.0).normalize(),
        });
    }
    let back_base = (vertices.len()) as u32;
    for p in &all_pts {
        vertices.push(MeshVertex {
            position: Vec3::new(p.x, p.y, -half_depth),
            normal: Vec3::new(p.x * 0.20, p.y * 0.20, -1.0).normalize(),
        });
    }

    for tri in tri_indices.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        let pa = all_pts[a];
        let pb = all_pts[b];
        let pc = all_pts[c];
        let area2 = (pb.x - pa.x) * (pc.y - pa.y) - (pb.y - pa.y) * (pc.x - pa.x);
        let (f0, f1, f2) = if area2 >= 0.0 {
            (a as u32, b as u32, c as u32)
        } else {
            (a as u32, c as u32, b as u32)
        };
        indices.push([front_base + f0, front_base + f1, front_base + f2]);
        indices.push([back_base + f0, back_base + f2, back_base + f1]);
    }

    // Build beveled side walls for outer contour and each hole contour.
    add_beveled_wall(&poly.outer, half_depth, bevel_xy, bevel_z, vertices, indices);
    for hole in &poly.holes {
        add_beveled_wall(hole, half_depth, bevel_xy, bevel_z, vertices, indices);
    }

    Ok(())
}

/// Builds a 4-ring beveled side strip along a closed loop.
///
/// Both CCW outer loops and CW hole loops have the solid interior on the left of each
/// directed edge `p[i] -> p[i+1]`, so `(dy, -dx)` always points outward away from solid.
fn add_beveled_wall(
    loop_pts: &[Vec2],
    half_depth: f32,
    bevel_xy: f32,
    bevel_z: f32,
    vertices: &mut Vec<MeshVertex>,
    indices: &mut Vec<[u32; 3]>,
) {
    let n = loop_pts.len();
    if n < 3 {
        return;
    }

    // Precompute outward unit edge normals and vertex miter offsets.
    let mut edge_normals = Vec::with_capacity(n);
    let mut edge_lengths = Vec::with_capacity(n);
    for i in 0..n {
        let d = loop_pts[(i + 1) % n] - loop_pts[i];
        let len = d.length().max(1e-6);
        edge_lengths.push(len);
        edge_normals.push(Vec2::new(d.y / len, -d.x / len));
    }

    let mut miter_dirs = Vec::with_capacity(n);
    let mut miter_scales = Vec::with_capacity(n);
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let n0 = edge_normals[prev];
        let n1 = edge_normals[i];
        let avg = n0 + n1;
        let avg_len = avg.length();
        if avg_len < 1e-4 {
            miter_dirs.push(n1);
            miter_scales.push(1.0);
        } else {
            let dir = avg / avg_len;
            let denom = dir.dot(n1).max(0.45);
            // Clamp miter expansion so sharp spikes don't shoot out.
            let max_local = edge_lengths[prev].min(edge_lengths[i]) * 0.45 / bevel_xy.max(1e-4);
            let scale = (1.0 / denom).min(1.6).min(max_local.max(0.5));
            miter_dirs.push(dir);
            miter_scales.push(scale);
        }
    }

    // Emit beveled wall segments per edge so sharp corners keep crisp side normals
    // while bevel chamfers blend smoothly across the rim.
    for i in 0..n {
        let j = (i + 1) % n;
        let p0 = loop_pts[i];
        let p1 = loop_pts[j];

        let off0 = miter_dirs[i] * (bevel_xy * miter_scales[i]);
        let off1 = miter_dirs[j] * (bevel_xy * miter_scales[j]);
        let en = edge_normals[i];

        // Use smooth vertex normal if adjacent edges form a gentle curve, crisp edge normal on corners.
        let prev_i = (i + n - 1) % n;
        let next_j = (j + 1) % n;
        let n0 = if edge_normals[prev_i].dot(en) > 0.72 {
            miter_dirs[i]
        } else {
            en
        };
        let n1 = if edge_normals[next_j].dot(en) > 0.72 {
            miter_dirs[j]
        } else {
            en
        };

        if bevel_xy > 1e-4 && bevel_z > 1e-4 {
            let z_top = half_depth;
            let z_bev_top = half_depth - bevel_z;
            let z_bev_bot = -half_depth + bevel_z;
            let z_bot = -half_depth;

            let n_bev_top0 =
                Vec3::new(n0.x * FRAC_1_SQRT_2, n0.y * FRAC_1_SQRT_2, FRAC_1_SQRT_2).normalize();
            let n_bev_top1 =
                Vec3::new(n1.x * FRAC_1_SQRT_2, n1.y * FRAC_1_SQRT_2, FRAC_1_SQRT_2).normalize();
            let n_side0 = Vec3::new(n0.x, n0.y, 0.0);
            let n_side1 = Vec3::new(n1.x, n1.y, 0.0);
            let n_bev_bot0 =
                Vec3::new(n0.x * FRAC_1_SQRT_2, n0.y * FRAC_1_SQRT_2, -FRAC_1_SQRT_2).normalize();
            let n_bev_bot1 =
                Vec3::new(n1.x * FRAC_1_SQRT_2, n1.y * FRAC_1_SQRT_2, -FRAC_1_SQRT_2).normalize();

            // Front bevel band
            push_wall_quad(
                vertices,
                indices,
                Vec3::new(p0.x, p0.y, z_top),
                Vec3::new(p1.x, p1.y, z_top),
                Vec3::new(p0.x + off0.x, p0.y + off0.y, z_bev_top),
                Vec3::new(p1.x + off1.x, p1.y + off1.y, z_bev_top),
                n_bev_top0,
                n_bev_top1,
                n_bev_top0,
                n_bev_top1,
            );

            // Center vertical side wall
            push_wall_quad(
                vertices,
                indices,
                Vec3::new(p0.x + off0.x, p0.y + off0.y, z_bev_top),
                Vec3::new(p1.x + off1.x, p1.y + off1.y, z_bev_top),
                Vec3::new(p0.x + off0.x, p0.y + off0.y, z_bev_bot),
                Vec3::new(p1.x + off1.x, p1.y + off1.y, z_bev_bot),
                n_side0,
                n_side1,
                n_side0,
                n_side1,
            );

            // Back bevel band
            push_wall_quad(
                vertices,
                indices,
                Vec3::new(p0.x + off0.x, p0.y + off0.y, z_bev_bot),
                Vec3::new(p1.x + off1.x, p1.y + off1.y, z_bev_bot),
                Vec3::new(p0.x, p0.y, z_bot),
                Vec3::new(p1.x, p1.y, z_bot),
                n_bev_bot0,
                n_bev_bot1,
                n_bev_bot0,
                n_bev_bot1,
            );
        } else {
            let n_side0 = Vec3::new(n0.x, n0.y, 0.0);
            let n_side1 = Vec3::new(n1.x, n1.y, 0.0);
            push_wall_quad(
                vertices,
                indices,
                Vec3::new(p0.x, p0.y, half_depth),
                Vec3::new(p1.x, p1.y, half_depth),
                Vec3::new(p0.x, p0.y, -half_depth),
                Vec3::new(p1.x, p1.y, -half_depth),
                n_side0,
                n_side1,
                n_side0,
                n_side1,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_wall_quad(
    vertices: &mut Vec<MeshVertex>,
    indices: &mut Vec<[u32; 3]>,
    tl: Vec3,
    tr: Vec3,
    bl: Vec3,
    br: Vec3,
    ntl: Vec3,
    ntr: Vec3,
    nbl: Vec3,
    nbr: Vec3,
) {
    let base = vertices.len() as u32;
    vertices.push(MeshVertex { position: tl, normal: ntl });
    vertices.push(MeshVertex { position: tr, normal: ntr });
    vertices.push(MeshVertex { position: br, normal: nbr });
    vertices.push(MeshVertex { position: bl, normal: nbl });
    // Outward winding: tl -> bl -> br, tl -> br -> tr
    indices.push([base, base + 3, base + 2]);
    indices.push([base, base + 2, base + 1]);
}
