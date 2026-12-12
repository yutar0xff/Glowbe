//! Crisp 3D orthographic & equirectangular PNG snapshot renderer for Web, REST, CLI, and MCP.

use std::io::Cursor;

use anyhow::{Context, Result};
use image::{ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::geometry::SphereGeometry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SnapshotView {
    #[default]
    Front,
    Equirect,
}

impl SnapshotView {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "equirect" | "uv" | "flat" => Self::Equirect,
            _ => Self::Front,
        }
    }
}

pub fn render_snapshot_png(
    geom: &SphereGeometry,
    srgb: &[u8],
    view: SnapshotView,
    yaw_offset_deg: f32,
) -> Result<Vec<u8>> {
    let img = match view {
        SnapshotView::Front => render_front_3d(geom, srgb, yaw_offset_deg),
        SnapshotView::Equirect => render_equirect(geom, srgb),
    };
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .context("encode snapshot png")?;
    Ok(bytes)
}

fn render_front_3d(geom: &SphereGeometry, srgb: &[u8], yaw_offset_deg: f32) -> RgbaImage {
    let size = 320u32;
    let mut img = RgbaImage::from_pixel(size, size, Rgba([10, 13, 20, 255]));
    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.5;
    let globe_r = size as f32 * 0.42;

    // Draw dark physical globe silhouette & subtle rim
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= globe_r + 1.5 {
                let norm = (dist / globe_r).clamp(0.0, 1.0);
                let rim = ((norm - 0.90) / 0.10).clamp(0.0, 1.0);
                let shade = 1.0 - norm * norm * 0.35;
                let base_r = (18.0 * shade + 18.0 * rim) as u8;
                let base_g = (22.0 * shade + 24.0 * rim) as u8;
                let base_b = (32.0 * shade + 36.0 * rim) as u8;
                let edge_a = (globe_r + 1.5 - dist).clamp(0.0, 1.0);
                let px = img.get_pixel_mut(x, y);
                px[0] = lerp_u8(px[0], base_r, edge_a);
                px[1] = lerp_u8(px[1], base_g, edge_a);
                px[2] = lerp_u8(px[2], base_b, edge_a);
            }
        }
    }

    let (sy, cy_rot) = yaw_offset_deg.to_radians().sin_cos();
    let mut visible: Vec<(f32, f32, f32, [u8; 3])> = Vec::with_capacity(geom.led_count);
    for (i, &d) in geom.dirs.iter().enumerate() {
        let o = i * 3;
        if o + 2 >= srgb.len() {
            break;
        }
        // Rotate about +Y by -yaw_offset so positive yaw_offset rotates viewer around globe
        let rx = d[0] * cy_rot + d[2] * sy;
        let ry = d[1];
        let rz = -d[0] * sy + d[2] * cy_rot;
        if rx < -0.08 {
            continue;
        }
        // Camera at +X looking at origin, +Y up, +Z right (consistent with Web 3D Canvas)
        let sx = cx + rz * globe_r;
        let sy_px = cy - ry * globe_r;
        visible.push((rx, sx, sy_px, [srgb[o], srgb[o + 1], srgb[o + 2]]));
    }

    visible.sort_by(|a, b| a.0.total_cmp(&b.0));

    let dot_r = (geom.angular_pitch_rad * globe_r * 0.42).clamp(3.2, 11.0);
    let halo_r = dot_r * 1.9;
    let r_ceil = halo_r.ceil() as i32;

    for (depth, sx, sy_px, col) in visible {
        let depth_fade = ((depth + 0.08) / 0.16).clamp(0.25, 1.0);
        let x0 = (sx.floor() as i32 - r_ceil).max(0);
        let x1 = (sx.ceil() as i32 + r_ceil).min(size as i32 - 1);
        let y0 = (sy_px.floor() as i32 - r_ceil).max(0);
        let y1 = (sy_px.ceil() as i32 + r_ceil).min(size as i32 - 1);

        let cr = col[0] as f32 * depth_fade;
        let cg = col[1] as f32 * depth_fade;
        let cb = col[2] as f32 * depth_fade;
        let luma = (cr + cg + cb) / (3.0 * 255.0);

        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 - sx;
                let dy = py as f32 - sy_px;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > halo_r {
                    continue;
                }
                let core = ((dot_r + 0.8 - dist) / 1.4).clamp(0.0, 1.0);
                let halo = ((-dist * dist) / (2.0 * (dot_r * 0.85).powi(2))).exp() * 0.35 * luma;
                let dst = img.get_pixel_mut(px as u32, py as u32);
                if core > 0.0 {
                    dst[0] = lerp_u8(dst[0], cr.round().clamp(0.0, 255.0) as u8, core);
                    dst[1] = lerp_u8(dst[1], cg.round().clamp(0.0, 255.0) as u8, core);
                    dst[2] = lerp_u8(dst[2], cb.round().clamp(0.0, 255.0) as u8, core);
                }
                if halo > 0.002 {
                    dst[0] = (dst[0] as f32 + cr * halo).min(255.0) as u8;
                    dst[1] = (dst[1] as f32 + cg * halo).min(255.0) as u8;
                    dst[2] = (dst[2] as f32 + cb * halo).min(255.0) as u8;
                }
            }
        }
    }

    img
}

fn render_equirect(geom: &SphereGeometry, srgb: &[u8]) -> RgbaImage {
    let w = 256u32;
    let h = 128u32;
    let mut img = RgbaImage::from_pixel(w, h, Rgba([10, 13, 20, 255]));
    let r = if geom.led_count > 500 { 2.5f32 } else { 4.2f32 };
    let rc = r.ceil() as i32;

    for (i, &[u, v]) in geom.uvs.iter().enumerate() {
        let o = i * 3;
        if o + 2 >= srgb.len() {
            break;
        }
        let sx = u * (w as f32 - 1.0);
        let sy = v * (h as f32 - 1.0);
        let col = [srgb[o], srgb[o + 1], srgb[o + 2]];
        for dy in -rc..=rc {
            let py = sy.round() as i32 + dy;
            if py < 0 || py >= h as i32 {
                continue;
            }
            for dx in -rc..=rc {
                let px = (sx.round() as i32 + dx).rem_euclid(w as i32);
                let dist = ((dx as f32).powi(2) + (dy as f32).powi(2)).sqrt();
                let cov = ((r + 0.5 - dist) / 1.2).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let dst = img.get_pixel_mut(px as u32, py as u32);
                    dst[0] = lerp_u8(dst[0], col[0], cov);
                    dst[1] = lerp_u8(dst[1], col[1], cov);
                    dst[2] = lerp_u8(dst[2], col[2], cov);
                }
            }
        }
    }
    img
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8
}
