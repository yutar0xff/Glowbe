//! Declarative Spherical Vector / SDF Canvas source (L3).
//!
//! Designed for AI agents, dashboards, gauges, timers, compasses, and custom UI on the globe.

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::color::{lerp_rgb, parse_hex_linear};
use crate::geometry::{angle_between, cross3, dot3, normalize3, SphereGeometry};
use crate::orientation::unit_dir_from_yaw_pitch_deg;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CanvasConfig {
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub background_alpha: f32,
    #[serde(default)]
    pub primitives: Vec<CanvasPrimitive>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CanvasPrimitive {
    Dot {
        yaw_deg: f32,
        pitch_deg: f32,
        radius_deg: f32,
        color: String,
        #[serde(default)]
        alpha: Option<f32>,
        #[serde(default)]
        softness_deg: Option<f32>,
    },
    Ring {
        yaw_deg: f32,
        pitch_deg: f32,
        radius_deg: f32,
        thickness_deg: f32,
        color: String,
        #[serde(default)]
        alpha: Option<f32>,
        #[serde(default)]
        start_angle_deg: Option<f32>,
        #[serde(default)]
        arc_deg: Option<f32>,
    },
    Polyline {
        /// `[yaw_deg, pitch_deg]` vertices
        points: Vec<[f32; 2]>,
        thickness_deg: f32,
        color: String,
        #[serde(default)]
        closed: bool,
        #[serde(default)]
        alpha: Option<f32>,
    },
    FillBand {
        min_pitch_deg: f32,
        max_pitch_deg: f32,
        color: String,
        #[serde(default)]
        alpha: Option<f32>,
        #[serde(default)]
        softness_deg: Option<f32>,
    },
    ProgressRing {
        pitch_deg: f32,
        /// 0..1 progress around the latitude ring
        progress: f32,
        thickness_deg: f32,
        active_color: String,
        #[serde(default)]
        track_color: Option<String>,
        #[serde(default)]
        start_yaw_deg: f32,
    },
    GradientCap {
        yaw_deg: f32,
        pitch_deg: f32,
        radius_deg: f32,
        inner_color: String,
        outer_color: String,
        #[serde(default)]
        alpha: Option<f32>,
    },
}

pub fn render_canvas(cfg: &CanvasConfig, geom: &SphereGeometry, out: &mut [[f32; 4]]) {
    let bg_rgb = cfg
        .background
        .as_deref()
        .and_then(parse_hex_linear)
        .unwrap_or([0.0, 0.0, 0.0]);
    let bg_a = if cfg.background.is_some() {
        if cfg.background_alpha > 0.0 {
            cfg.background_alpha.clamp(0.0, 1.0)
        } else {
            1.0
        }
    } else {
        0.0
    };

    for px in out.iter_mut() {
        *px = [bg_rgb[0] * bg_a, bg_rgb[1] * bg_a, bg_rgb[2] * bg_a, bg_a];
    }

    let min_aa = geom.angular_pitch_rad * 0.85;

    for prim in &cfg.primitives {
        match prim {
            CanvasPrimitive::Dot {
                yaw_deg,
                pitch_deg,
                radius_deg,
                color,
                alpha,
                softness_deg,
            } => {
                let col = parse_hex_linear(color).unwrap_or([1.0, 1.0, 1.0]);
                let a_max = alpha.unwrap_or(1.0).clamp(0.0, 1.0);
                let center = unit_dir_from_yaw_pitch_deg(*yaw_deg, *pitch_deg);
                let r = radius_deg.max(0.5).to_radians();
                let soft = softness_deg
                    .map(|s| s.to_radians())
                    .unwrap_or(min_aa)
                    .max(min_aa);
                for (i, &d) in geom.dirs.iter().enumerate() {
                    let ang = angle_between(d, center);
                    let cov = smoothstep(r + soft, (r - soft).max(0.0), ang) * a_max;
                    blend_premul(&mut out[i], col, cov);
                }
            }
            CanvasPrimitive::Ring {
                yaw_deg,
                pitch_deg,
                radius_deg,
                thickness_deg,
                color,
                alpha,
                start_angle_deg,
                arc_deg,
            } => {
                let col = parse_hex_linear(color).unwrap_or([1.0, 1.0, 1.0]);
                let a_max = alpha.unwrap_or(1.0).clamp(0.0, 1.0);
                let center = unit_dir_from_yaw_pitch_deg(*yaw_deg, *pitch_deg);
                let r = radius_deg.max(1.0).to_radians();
                let half_t = (thickness_deg.to_radians() * 0.5).max(min_aa * 0.65);
                let arc_full = arc_deg.unwrap_or(360.0).clamp(0.0, 360.0);
                let (e, n) = crate::orientation::tangent_east_north(center);
                let start_rad = start_angle_deg.unwrap_or(0.0).to_radians();
                let arc_rad = arc_full.to_radians();

                for (i, &d) in geom.dirs.iter().enumerate() {
                    let ang = angle_between(d, center);
                    let dist = (ang - r).abs() - half_t;
                    let mut cov = smoothstep(min_aa, -min_aa * 0.4, dist);
                    if arc_full < 359.5 && cov > 0.001 {
                        let theta = dot3(d, n).atan2(dot3(d, e));
                        let rel = (theta - start_rad).rem_euclid(TAU);
                        let end_fade = smoothstep(arc_rad + min_aa, arc_rad - min_aa, rel)
                            * smoothstep(-min_aa, min_aa, rel);
                        cov *= end_fade;
                    }
                    blend_premul(&mut out[i], col, cov * a_max);
                }
            }
            CanvasPrimitive::Polyline {
                points,
                thickness_deg,
                color,
                closed,
                alpha,
            } => {
                if points.len() < 2 {
                    continue;
                }
                let col = parse_hex_linear(color).unwrap_or([1.0, 1.0, 1.0]);
                let a_max = alpha.unwrap_or(1.0).clamp(0.0, 1.0);
                let half_t = (thickness_deg.to_radians() * 0.5).max(min_aa * 0.65);
                let dirs_pts: Vec<[f32; 3]> = points
                    .iter()
                    .map(|p| unit_dir_from_yaw_pitch_deg(p[0], p[1]))
                    .collect();
                let seg_count = if *closed {
                    dirs_pts.len()
                } else {
                    dirs_pts.len() - 1
                };
                for (i, &d) in geom.dirs.iter().enumerate() {
                    let mut best = f32::INFINITY;
                    for s in 0..seg_count {
                        let a = dirs_pts[s];
                        let b = dirs_pts[(s + 1) % dirs_pts.len()];
                        best = best.min(great_circle_segment_distance(d, a, b));
                    }
                    let cov = smoothstep(half_t + min_aa, half_t - min_aa * 0.5, best) * a_max;
                    blend_premul(&mut out[i], col, cov);
                }
            }
            CanvasPrimitive::FillBand {
                min_pitch_deg,
                max_pitch_deg,
                color,
                alpha,
                softness_deg,
            } => {
                let col = parse_hex_linear(color).unwrap_or([1.0, 1.0, 1.0]);
                let a_max = alpha.unwrap_or(1.0).clamp(0.0, 1.0);
                let lo = min_pitch_deg.min(*max_pitch_deg).to_radians();
                let hi = min_pitch_deg.max(*max_pitch_deg).to_radians();
                let soft = softness_deg
                    .map(|s| s.to_radians())
                    .unwrap_or(min_aa)
                    .max(min_aa);
                for (i, &[_, el]) in geom.az_el.iter().enumerate() {
                    let cov = smoothstep(lo - soft, lo + soft, el)
                        * smoothstep(hi + soft, hi - soft, el)
                        * a_max;
                    blend_premul(&mut out[i], col, cov);
                }
            }
            CanvasPrimitive::ProgressRing {
                pitch_deg,
                progress,
                thickness_deg,
                active_color,
                track_color,
                start_yaw_deg,
            } => {
                let active_col = parse_hex_linear(active_color).unwrap_or([0.2, 0.8, 1.0]);
                let track_col = track_color
                    .as_deref()
                    .and_then(parse_hex_linear)
                    .unwrap_or([0.05, 0.08, 0.14]);
                let target_el = pitch_deg.clamp(-88.0, 88.0).to_radians();
                let half_t = (thickness_deg.to_radians() * 0.5).max(min_aa * 0.65);
                let prog = progress.clamp(0.0, 1.0);
                let start_rad = start_yaw_deg.to_radians();

                for (i, &[az, el]) in geom.az_el.iter().enumerate() {
                    let band = smoothstep(
                        half_t + min_aa,
                        (half_t - min_aa * 0.5).max(0.0),
                        (el - target_el).abs(),
                    );
                    if band <= 0.001 {
                        continue;
                    }
                    let rel = ((az - start_rad) / TAU).rem_euclid(1.0);
                    let active_mask = if prog >= 0.999 {
                        1.0
                    } else if prog <= 0.001 {
                        0.0
                    } else {
                        smoothstep(prog + 0.02, prog - 0.02, rel)
                    };
                    let col = lerp_rgb(track_col, active_col, active_mask);
                    blend_premul(&mut out[i], col, band);
                }
            }
            CanvasPrimitive::GradientCap {
                yaw_deg,
                pitch_deg,
                radius_deg,
                inner_color,
                outer_color,
                alpha,
            } => {
                let inner = parse_hex_linear(inner_color).unwrap_or([1.0, 1.0, 1.0]);
                let outer = parse_hex_linear(outer_color).unwrap_or([0.0, 0.0, 0.0]);
                let a_max = alpha.unwrap_or(1.0).clamp(0.0, 1.0);
                let center = unit_dir_from_yaw_pitch_deg(*yaw_deg, *pitch_deg);
                let r = radius_deg.max(1.0).to_radians();
                for (i, &d) in geom.dirs.iter().enumerate() {
                    let ang = angle_between(d, center);
                    if ang > r + min_aa {
                        continue;
                    }
                    let t = (ang / r).clamp(0.0, 1.0);
                    let col = lerp_rgb(inner, outer, t);
                    let cov = smoothstep(r + min_aa, r - min_aa, ang) * a_max;
                    blend_premul(&mut out[i], col, cov);
                }
            }
        }
    }
}

fn great_circle_segment_distance(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab_dot = dot3(a, b).clamp(-1.0, 1.0);
    if ab_dot > 0.9999 {
        return angle_between(p, a);
    }
    let normal = normalize3(cross3(a, b));
    let plane_dist = dot3(p, normal).abs().asin();
    let proj = normalize3([
        p[0] - dot3(p, normal) * normal[0],
        p[1] - dot3(p, normal) * normal[1],
        p[2] - dot3(p, normal) * normal[2],
    ]);
    let seg_ang = ab_dot.acos();
    let ang_a = angle_between(proj, a);
    let ang_b = angle_between(proj, b);
    if ang_a <= seg_ang + 1e-4 && ang_b <= seg_ang + 1e-4 {
        plane_dist
    } else {
        angle_between(p, a).min(angle_between(p, b))
    }
}

#[inline]
fn blend_premul(dst: &mut [f32; 4], src_rgb: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 1e-5 {
        return;
    }
    let inv = 1.0 - a;
    dst[0] = dst[0] * inv + src_rgb[0] * a;
    dst[1] = dst[1] * inv + src_rgb[1] * a;
    dst[2] = dst[2] * inv + src_rgb[2] * a;
    dst[3] = (dst[3] * inv + a).clamp(0.0, 1.0);
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
