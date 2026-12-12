//! Live external frame stream source (L1) — accepts equirectangular / planar RGB888 frames
//! and projects them in real time via `Equirect`, `Window`, `Wrap`, or `Dome` spherical modes.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::color::{lerp_rgb, srgb_u8_to_linear};
use crate::equirect;
use crate::geometry::{dot3, SphereGeometry};
use crate::orientation::{apply_yaw_deg_u, tangent_east_north, unit_dir_from_yaw_pitch_deg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ProjectionMode {
    #[default]
    Equirect,
    Window,
    Wrap,
    Dome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamConfig {
    /// Stream channel id (default `"default"`). Multiple live streams can coexist.
    #[serde(default = "default_channel")]
    pub channel: String,
    /// Optional fade-out duration when no new frames arrive within `stale_ms`.
    #[serde(default)]
    pub stale_ms: Option<u64>,
    #[serde(default)]
    pub projection: ProjectionMode,
    #[serde(default = "default_one")]
    pub scale: f32,
    #[serde(default)]
    pub yaw_deg: f32,
    #[serde(default)]
    pub pitch_deg: f32,
    #[serde(default = "default_true")]
    pub ambient_fill: bool,
    #[serde(default)]
    pub mirror: bool,
    #[serde(default = "default_one")]
    pub gamma: f32,
    #[serde(default = "default_one")]
    pub brightness: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
}

fn default_channel() -> String {
    "default".into()
}

fn default_one() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            channel: default_channel(),
            stale_ms: None,
            projection: ProjectionMode::Equirect,
            scale: 1.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            ambient_fill: true,
            mirror: false,
            gamma: 1.0,
            brightness: 1.0,
            saturation: 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum StreamFramePayload {
    EquirectRgb {
        width: u32,
        height: u32,
        rgb: Vec<u8>,
    },
    RawLedRgb {
        rgb: Vec<u8>,
    },
}

#[derive(Debug, Clone)]
pub struct StreamSlotFrame {
    pub payload: StreamFramePayload,
    pub updated_at: Instant,
}

/// Shared conflating (latest-frame-wins) registry of external live frame streams.
#[derive(Default)]
pub struct StreamHub {
    channels: RwLock<HashMap<String, Arc<RwLock<Option<StreamSlotFrame>>>>>,
}

impl StreamHub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn channel_slot(&self, channel: &str) -> Arc<RwLock<Option<StreamSlotFrame>>> {
        if let Ok(g) = self.channels.read() {
            if let Some(slot) = g.get(channel) {
                return Arc::clone(slot);
            }
        }
        if let Ok(mut g) = self.channels.write() {
            return Arc::clone(
                g.entry(channel.to_string())
                    .or_insert_with(|| Arc::new(RwLock::new(None))),
            );
        }
        Arc::new(RwLock::new(None))
    }

    pub fn push_equirect(&self, channel: &str, width: u32, height: u32, rgb: Vec<u8>) {
        if width == 0 || height == 0 || rgb.len() != (width * height * 3) as usize {
            return;
        }
        let slot = self.channel_slot(channel);
        if let Ok(mut g) = slot.write() {
            *g = Some(StreamSlotFrame {
                payload: StreamFramePayload::EquirectRgb { width, height, rgb },
                updated_at: Instant::now(),
            });
        };
    }

    pub fn push_raw_leds(&self, channel: &str, rgb: Vec<u8>) {
        let slot = self.channel_slot(channel);
        if let Ok(mut g) = slot.write() {
            *g = Some(StreamSlotFrame {
                payload: StreamFramePayload::RawLedRgb { rgb },
                updated_at: Instant::now(),
            });
        };
    }

    pub fn latest(&self, channel: &str) -> Option<StreamSlotFrame> {
        let slot = self.channel_slot(channel);
        slot.read().ok().and_then(|g| g.clone())
    }
}

pub fn render_stream(
    cfg: &StreamConfig,
    hub: &StreamHub,
    geom: &SphereGeometry,
    now: Instant,
    out: &mut [[f32; 4]],
) {
    let Some(frame) = hub.latest(&cfg.channel) else {
        out.fill([0.0, 0.0, 0.0, 0.0]);
        return;
    };
    let mut alpha = 1.0f32;
    if let Some(stale_ms) = cfg.stale_ms {
        let age_ms = now.saturating_duration_since(frame.updated_at).as_millis() as u64;
        if age_ms > stale_ms {
            let fade = 1.0 - ((age_ms - stale_ms) as f32 / 400.0).clamp(0.0, 1.0);
            alpha = fade;
        }
    }
    if alpha <= 1e-4 {
        out.fill([0.0, 0.0, 0.0, 0.0]);
        return;
    }

    match &frame.payload {
        StreamFramePayload::RawLedRgb { rgb } => {
            for (i, dst) in out.iter_mut().enumerate() {
                let o = i * 3;
                if o + 2 < rgb.len() {
                    *dst = [
                        srgb_u8_to_linear(rgb[o]),
                        srgb_u8_to_linear(rgb[o + 1]),
                        srgb_u8_to_linear(rgb[o + 2]),
                        alpha,
                    ];
                } else {
                    *dst = [0.0, 0.0, 0.0, 0.0];
                }
            }
        }
        StreamFramePayload::EquirectRgb { width, height, rgb } => {
            let scale = cfg.scale.clamp(0.15, 3.0);
            let amb = if cfg.ambient_fill {
                sample_ambient_linear(rgb, *width, *height)
            } else {
                [0.0, 0.0, 0.0]
            };
            match cfg.projection {
                ProjectionMode::Equirect => {
                    for (i, &[u, v]) in geom.uvs.iter().enumerate() {
                        let uu = apply_yaw_deg_u(u, -cfg.yaw_deg);
                        let vv = ((v - 0.5) / scale + 0.5).clamp(0.0, 1.0);
                        let [r, g, b] = equirect::sample_bilinear_rgb(rgb, *width, *height, uu, vv);
                        out[i] = [
                            srgb_u8_to_linear(r),
                            srgb_u8_to_linear(g),
                            srgb_u8_to_linear(b),
                            alpha,
                        ];
                    }
                }
                ProjectionMode::Window => {
                    let aspect = (*width as f32 / (*height).max(1) as f32).clamp(0.25, 4.0);
                    let forward = unit_dir_from_yaw_pitch_deg(cfg.yaw_deg, cfg.pitch_deg + 16.0);
                    let (east, north) = tangent_east_north(forward);
                    let half_h = 0.82 * scale;
                    let half_w = half_h * aspect;
                    let feather = 0.05;

                    for (i, &d) in geom.dirs.iter().enumerate() {
                        let fwd = dot3(d, forward);
                        if fwd <= -0.15 {
                            let bg = if cfg.ambient_fill {
                                let fade = (0.38 + 0.22 * fwd).max(0.08);
                                [amb[0] * fade, amb[1] * fade, amb[2] * fade]
                            } else {
                                [0.0, 0.0, 0.0]
                            };
                            out[i] = [bg[0], bg[1], bg[2], alpha];
                            continue;
                        }
                        let denom = (1.0 + fwd).max(0.25);
                        let sx = (2.0 / denom) * dot3(d, east);
                        let sy = (2.0 / denom) * dot3(d, north);
                        let iu = 0.5 + sx / (2.0 * half_w);
                        let iv = 0.5 - sy / (2.0 * half_h);

                        let mx = smoothstep_range(iu, 0.0, 1.0, feather);
                        let my = smoothstep_range(iv, 0.0, 1.0, feather);
                        let mask = mx * my;
                        if mask <= 0.001 {
                            let bg = if cfg.ambient_fill {
                                let dist = ((iu - 0.5).abs().max((iv - 0.5).abs()) - 0.5).max(0.0);
                                let fade = (0.32 * (-dist * 1.4).exp()).max(0.05);
                                [amb[0] * fade, amb[1] * fade, amb[2] * fade]
                            } else {
                                [0.0, 0.0, 0.0]
                            };
                            out[i] = [bg[0], bg[1], bg[2], alpha];
                        } else {
                            let [r, g, b] = sample_clamped_rgb(rgb, *width, *height, iu, iv);
                            let fg = [
                                srgb_u8_to_linear(r),
                                srgb_u8_to_linear(g),
                                srgb_u8_to_linear(b),
                            ];
                            let bg = [amb[0] * 0.28, amb[1] * 0.28, amb[2] * 0.28];
                            let col = lerp_rgb(bg, fg, mask);
                            out[i] = [col[0], col[1], col[2], alpha];
                        }
                    }
                }
                ProjectionMode::Wrap => {
                    let center_el = (24.0 + cfg.pitch_deg).clamp(-60.0, 80.0).to_radians();
                    let span_rad = (104.0f32 / scale).to_radians();
                    let yaw_rad = cfg.yaw_deg.to_radians();
                    let feather = 0.06;

                    for (i, &[az, el]) in geom.az_el.iter().enumerate() {
                        let rel = (az + yaw_rad) / TAU;
                        let u_raw = (0.5 - rel).rem_euclid(1.0);
                        let iu = if cfg.mirror {
                            1.0 - (u_raw * 2.0 - 1.0).abs()
                        } else {
                            u_raw
                        };
                        let iv = 0.5 - (el - center_el) / span_rad;
                        let mask = smoothstep_range(iv, 0.0, 1.0, feather);
                        if mask <= 0.001 {
                            let fade = if cfg.ambient_fill { 0.20 } else { 0.0 };
                            out[i] = [amb[0] * fade, amb[1] * fade, amb[2] * fade, alpha];
                        } else {
                            let [r, g, b] = sample_clamped_rgb(rgb, *width, *height, iu, iv);
                            let fg = [
                                srgb_u8_to_linear(r),
                                srgb_u8_to_linear(g),
                                srgb_u8_to_linear(b),
                            ];
                            let bg_fade = if cfg.ambient_fill { 0.20 } else { 0.0 };
                            let col = lerp_rgb(
                                [amb[0] * bg_fade, amb[1] * bg_fade, amb[2] * bg_fade],
                                fg,
                                mask,
                            );
                            out[i] = [col[0], col[1], col[2], alpha];
                        }
                    }
                }
                ProjectionMode::Dome => {
                    let max_r_rad = (80.0 * scale).to_radians().max(0.2);
                    let yaw_rad = cfg.yaw_deg.to_radians();
                    let feather = 0.06;

                    for (i, &[az, el]) in geom.az_el.iter().enumerate() {
                        let theta = (PI * 0.5 - el).max(0.0);
                        let r = theta / max_r_rad;
                        let rot_az = az - yaw_rad;
                        let iu = 0.5 - r * 0.5 * rot_az.sin();
                        let iv = 0.5 + r * 0.5 * rot_az.cos();
                        let mask = if r <= 1.0 {
                            smoothstep_range(r, -1.0, 1.0, feather)
                        } else {
                            0.0
                        };
                        if mask <= 0.001 {
                            let fade = if cfg.ambient_fill { 0.18 } else { 0.0 };
                            out[i] = [amb[0] * fade, amb[1] * fade, amb[2] * fade, alpha];
                        } else {
                            let [rv, gv, bv] = sample_clamped_rgb(rgb, *width, *height, iu, iv);
                            let fg = [
                                srgb_u8_to_linear(rv),
                                srgb_u8_to_linear(gv),
                                srgb_u8_to_linear(bv),
                            ];
                            let bg_fade = if cfg.ambient_fill { 0.18 } else { 0.0 };
                            let col = lerp_rgb(
                                [amb[0] * bg_fade, amb[1] * bg_fade, amb[2] * bg_fade],
                                fg,
                                mask,
                            );
                            out[i] = [col[0], col[1], col[2], alpha];
                        }
                    }
                }
            }
        }
    }

    let gamma = cfg.gamma.clamp(0.35, 2.8);
    let brightness = cfg.brightness.clamp(0.15, 2.2);
    let saturation = cfg.saturation.clamp(0.0, 2.2);
    if (gamma - 1.0).abs() > 1e-3
        || (brightness - 1.0).abs() > 1e-3
        || (saturation - 1.0).abs() > 1e-3
    {
        for px in out.iter_mut() {
            if px[3] > 0.0 {
                let toned = apply_media_tone([px[0], px[1], px[2]], gamma, brightness, saturation);
                px[0] = toned[0];
                px[1] = toned[1];
                px[2] = toned[2];
            }
        }
    }
}

fn apply_media_tone(lin: [f32; 3], gamma: f32, brightness: f32, saturation: f32) -> [f32; 3] {
    let mut r = lin[0].max(0.0);
    let mut g = lin[1].max(0.0);
    let mut b = lin[2].max(0.0);
    if (gamma - 1.0).abs() > 1e-3 {
        r = r.powf(gamma);
        g = g.powf(gamma);
        b = b.powf(gamma);
    }
    if (saturation - 1.0).abs() > 1e-3 {
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        r = (luma + (r - luma) * saturation).max(0.0);
        g = (luma + (g - luma) * saturation).max(0.0);
        b = (luma + (b - luma) * saturation).max(0.0);
    }
    if (brightness - 1.0).abs() > 1e-3 {
        r *= brightness;
        g *= brightness;
        b *= brightness;
    }
    [r, g, b]
}

fn sample_clamped_rgb(frame: &[u8], width: u32, height: u32, u: f32, v: f32) -> [u8; 3] {
    if width == 0 || height == 0 || frame.len() < (width * height * 3) as usize {
        return [0, 0, 0];
    }
    let w = width as usize;
    let h = height as usize;
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let x = u * (w.saturating_sub(1)) as f32;
    let y = v * (h.saturating_sub(1)) as f32;

    let x0 = x.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y0 = y.floor() as usize;
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;

    let idx = |xx: usize, yy: usize| (yy * w + xx) * 3;
    let c00 = &frame[idx(x0, y0)..idx(x0, y0) + 3];
    let c10 = &frame[idx(x1, y0)..idx(x1, y0) + 3];
    let c01 = &frame[idx(x0, y1)..idx(x0, y1) + 3];
    let c11 = &frame[idx(x1, y1)..idx(x1, y1) + 3];

    let lerp2 = |a: u8, b: u8, c: u8, d: u8| {
        let top = a as f32 * (1.0 - tx) + b as f32 * tx;
        let bot = c as f32 * (1.0 - tx) + d as f32 * tx;
        (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8
    };
    [
        lerp2(c00[0], c10[0], c01[0], c11[0]),
        lerp2(c00[1], c10[1], c01[1], c11[1]),
        lerp2(c00[2], c10[2], c01[2], c11[2]),
    ]
}

fn sample_ambient_linear(frame: &[u8], width: u32, height: u32) -> [f32; 3] {
    if width == 0 || height == 0 || frame.len() < (width * height * 3) as usize {
        return [0.0, 0.0, 0.0];
    }
    let step_x = (width / 16).max(1) as usize;
    let step_y = (height / 12).max(1) as usize;
    let w = width as usize;
    let h = height as usize;
    let mut sum = [0.0f32; 3];
    let mut count = 0.0f32;
    for y in (0..h).step_by(step_y) {
        for x in (0..w).step_by(step_x) {
            let o = (y * w + x) * 3;
            sum[0] += srgb_u8_to_linear(frame[o]);
            sum[1] += srgb_u8_to_linear(frame[o + 1]);
            sum[2] += srgb_u8_to_linear(frame[o + 2]);
            count += 1.0;
        }
    }
    if count <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    [sum[0] / count, sum[1] / count, sum[2] / count]
}

fn smoothstep_range(x: f32, lo: f32, hi: f32, feather: f32) -> f32 {
    let f = feather.max(1e-4);
    let a = ((x - lo) / f).clamp(0.0, 1.0);
    let b = ((hi - x) / f).clamp(0.0, 1.0);
    let m = a.min(b);
    m * m * (3.0 - 2.0 * m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn all_four_projection_modes_render_cleanly() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let geom = SphereGeometry::load(&dir, "geodesic-2v-60", 0.0).unwrap();
        let hub = StreamHub::new();
        let mut frame = vec![0u8; 32 * 18 * 3];
        for px in frame.chunks_exact_mut(3) {
            px.copy_from_slice(&[64, 180, 255]);
        }
        hub.push_equirect("media", 32, 18, frame);
        let now = Instant::now();
        let mut out = vec![[0.0f32; 4]; geom.led_count];

        for mode in [
            ProjectionMode::Equirect,
            ProjectionMode::Window,
            ProjectionMode::Wrap,
            ProjectionMode::Dome,
        ] {
            let cfg = StreamConfig {
                channel: "media".into(),
                projection: mode,
                mirror: true,
                ambient_fill: true,
                ..Default::default()
            };
            render_stream(&cfg, &hub, &geom, now, &mut out);
            let sum: f32 = out.iter().map(|p| p[0] + p[1] + p[2]).sum();
            assert!(sum > 10.0, "mode {:?} produced too little energy", mode);
            assert!(out.iter().all(|p| p.iter().all(|c| c.is_finite())));
        }

        let dark_cfg = StreamConfig {
            channel: "media".into(),
            projection: ProjectionMode::Window,
            gamma: 2.0,
            brightness: 0.5,
            saturation: 0.5,
            ..Default::default()
        };
        render_stream(&dark_cfg, &hub, &geom, now, &mut out);
        let dark_sum: f32 = out.iter().map(|p| p[0] + p[1] + p[2]).sum();
        assert!(dark_sum > 1.0 && out.iter().all(|p| p.iter().all(|c| c.is_finite())));
    }
}
