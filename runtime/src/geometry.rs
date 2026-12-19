//! Immutable spherical LED geometry built once per (layout_id, front_yaw_deg).
//!
//! Coordinate convention (right-handed, Y-up):
//! - `+X` = device front (equirect `u = 0.5`)
//! - `+Y` = north pole (`v = 0.0`)
//! - `-Z` = +90 deg yaw about +Y (left when facing +X? No: right-hand thumb +Y curls +X -> -Z)

use std::f32::consts::PI;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};

use crate::layouts;
use crate::orientation::apply_yaw_deg_u;
use crate::sphere::unit_dir_from_equirect_uv_y_up;

#[derive(Debug, Clone)]
pub struct SphereGeometry {
    pub layout_id: String,
    pub layout_hash: Option<u32>,
    pub led_count: usize,
    pub front_yaw_deg: f32,
    /// Unit direction vectors (Y-up, RH) with `front_yaw_deg` already applied.
    pub dirs: Vec<[f32; 3]>,
    /// Equirectangular `(u, v)` in `[0, 1)` × `[0, 1]` with `front_yaw_deg` applied.
    pub uvs: Vec<[f32; 2]>,
    /// `(azimuth_rad in [-pi, pi], elevation_rad in [-pi/2, pi/2])`.
    /// `azimuth = 0` is front (`+X`), positive azimuth follows RH +Y yaw (`+X -> -Z`).
    pub az_el: Vec<[f32; 2]>,
    /// Median nearest-neighbor angular spacing (rad). Used for resolution-adaptive AA.
    pub angular_pitch_rad: f32,
    pub visible_min_el_deg: f32,
    pub visible_max_el_deg: f32,
}

impl SphereGeometry {
    pub fn load(compiled_dir: &Path, layout_id: &str, front_yaw_deg: f32) -> Result<Arc<Self>> {
        let ledmap = layouts::load_layout_uv(compiled_dir, layout_id)
            .with_context(|| format!("load layout uv for {layout_id}"))?;
        let layout_hash = layouts::read_layout_hash(compiled_dir, layout_id);
        let led_count = ledmap.led_count;
        let mut uvs = vec![[0.5f32, 0.5f32]; led_count];
        for p in ledmap.leds {
            if p.i < led_count {
                let u = apply_yaw_deg_u(p.u, front_yaw_deg);
                let v = p.v.clamp(0.0, 1.0);
                uvs[p.i] = [u, v];
            }
        }
        Ok(Arc::new(Self::from_uvs(
            layout_id.to_string(),
            layout_hash,
            front_yaw_deg,
            uvs,
        )))
    }

    pub fn from_uvs(
        layout_id: String,
        layout_hash: Option<u32>,
        front_yaw_deg: f32,
        uvs: Vec<[f32; 2]>,
    ) -> Self {
        let led_count = uvs.len();
        let mut dirs = Vec::with_capacity(led_count);
        let mut az_el = Vec::with_capacity(led_count);
        let mut min_el = f32::INFINITY;
        let mut max_el = f32::NEG_INFINITY;

        for &[u, v] in &uvs {
            let d = unit_dir_from_equirect_uv_y_up(u, v);
            dirs.push(d);
            let el = d[1].clamp(-1.0, 1.0).asin();
            // Positive yaw is RH about +Y (+X -> -Z), so az = -atan2(z, x)
            let az = -d[2].atan2(d[0]);
            az_el.push([az, el]);
            min_el = min_el.min(el);
            max_el = max_el.max(el);
        }

        let angular_pitch_rad = compute_median_nearest_angle(&dirs);
        let visible_min_el_deg = if min_el.is_finite() {
            min_el.to_degrees()
        } else {
            -90.0
        };
        let visible_max_el_deg = if max_el.is_finite() {
            max_el.to_degrees()
        } else {
            90.0
        };

        Self {
            layout_id,
            layout_hash,
            led_count,
            front_yaw_deg,
            dirs,
            uvs,
            az_el,
            angular_pitch_rad,
            visible_min_el_deg,
            visible_max_el_deg,
        }
    }

    /// Build a 3x3 rotation matrix from `(yaw_deg, pitch_deg, roll_deg)` in Y-up RH frame.
    /// Applies roll around +X (front), then pitch around +Z? Let's keep clean Euler:
    /// rotates world direction `d` into layer-local space when transforming a layer.
    pub fn layer_rotation_matrix(yaw_deg: f32, pitch_deg: f32, roll_deg: f32) -> [[f32; 3]; 3] {
        // Build layer basis: forward = yaw/pitch, up = orthogonalized +Y rolled by roll_deg.
        let forward = crate::orientation::unit_dir_from_yaw_pitch_deg(yaw_deg, pitch_deg);
        let world_up = [0.0f32, 1.0, 0.0];
        let mut up = if forward[1].abs() > 0.999 {
            [0.0, 0.0, -1.0]
        } else {
            let dot = dot3(world_up, forward);
            normalize3([
                world_up[0] - dot * forward[0],
                world_up[1] - dot * forward[1],
                world_up[2] - dot * forward[2],
            ])
        };
        let right = normalize3(cross3(up, forward));
        up = normalize3(cross3(forward, right));

        // Apply roll about `forward`
        let (sr, cr) = roll_deg.to_radians().sin_cos();
        let right_r = [
            right[0] * cr + up[0] * sr,
            right[1] * cr + up[1] * sr,
            right[2] * cr + up[2] * sr,
        ];
        let up_r = [
            -right[0] * sr + up[0] * cr,
            -right[1] * sr + up[1] * cr,
            -right[2] * sr + up[2] * cr,
        ];

        // Basis rows map world dir d -> local (d·forward, d·up_r, -d·right_r)
        // so that when yaw=pitch=roll=0: forward=(1,0,0), up=(0,1,0), right=(0,0,-1) -> identity!
        [forward, up_r, [-right_r[0], -right_r[1], -right_r[2]]]
    }

    #[inline]
    pub fn apply_rot(mat: &[[f32; 3]; 3], d: [f32; 3]) -> [f32; 3] {
        [
            mat[0][0] * d[0] + mat[0][1] * d[1] + mat[0][2] * d[2],
            mat[1][0] * d[0] + mat[1][1] * d[1] + mat[1][2] * d[2],
            mat[2][0] * d[0] + mat[2][1] * d[1] + mat[2][2] * d[2],
        ]
    }
}

fn compute_median_nearest_angle(dirs: &[[f32; 3]]) -> f32 {
    if dirs.len() < 2 {
        return 0.12;
    }
    let mut nearest = Vec::with_capacity(dirs.len());
    for (i, &a) in dirs.iter().enumerate() {
        let mut max_dot = -1.0f32;
        for (j, &b) in dirs.iter().enumerate() {
            if i == j {
                continue;
            }
            let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            if dot > max_dot {
                max_dot = dot;
            }
        }
        let ang = max_dot.clamp(-1.0, 1.0).acos();
        if ang > 1e-4 {
            nearest.push(ang);
        }
    }
    if nearest.is_empty() {
        return 0.12;
    }
    nearest.sort_by(f32::total_cmp);
    nearest[nearest.len() / 2].clamp(0.02, PI * 0.25)
}

#[inline]
pub fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
pub fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
    [v[0] / l, v[1] / l, v[2] / l]
}

#[inline]
pub fn angle_between(a: [f32; 3], b: [f32; 3]) -> f32 {
    dot3(a, b).clamp(-1.0, 1.0).acos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn loads_60_and_15_panel_geometries_with_expected_pitch() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let g60 = SphereGeometry::load(&dir, "geodesic-2v-60", 0.0).unwrap();
        assert_eq!(g60.led_count, 1260);
        assert!(
            g60.angular_pitch_rad > 0.05 && g60.angular_pitch_rad < 0.12,
            "60panels pitch={}",
            g60.angular_pitch_rad
        );
        let g15 = SphereGeometry::load(&dir, "icosahedron-15", 0.0).unwrap();
        assert_eq!(g15.led_count, 225);
        assert!(g15.angular_pitch_rad > g60.angular_pitch_rad);
    }

    #[test]
    fn identity_rotation_matrix_preserves_dir() {
        let m = SphereGeometry::layer_rotation_matrix(0.0, 0.0, 0.0);
        let d = [0.6, 0.8, 0.0];
        let out = SphereGeometry::apply_rot(&m, d);
        assert!((out[0] - d[0]).abs() < 1e-5);
        assert!((out[1] - d[1]).abs() < 1e-5);
        assert!((out[2] - d[2]).abs() < 1e-5);
    }
}
