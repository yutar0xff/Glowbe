//! Geodesic one-shot FX source (ripples, spots, flashes) that automatically retires finished pulses.

use std::f32::consts::PI;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::color::parse_hex_linear;
use crate::geometry::{angle_between, SphereGeometry};
use crate::orientation::unit_dir_from_yaw_pitch_deg;

const MAX_PULSES: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FxStateConfig {
    /// Automatically remove this layer once all pulses expire.
    #[serde(default = "default_auto_remove")]
    pub auto_remove: bool,
}

fn default_auto_remove() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FxKind {
    #[default]
    Ring,
    Spot,
    Flash,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FxPulseSpec {
    #[serde(default)]
    pub kind: FxKind,
    #[serde(default)]
    pub yaw_deg: f32,
    #[serde(default)]
    pub pitch_deg: f32,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_amp")]
    pub amplitude: f32,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default = "default_duration")]
    pub duration_ms: u64,
    #[serde(default = "default_sigma")]
    pub sigma_deg: f32,
}

fn default_color() -> String {
    "#38bdf8".into()
}
fn default_amp() -> f32 {
    1.1
}
fn default_speed() -> f32 {
    1.0
}
fn default_duration() -> u64 {
    600
}
fn default_sigma() -> f32 {
    16.0
}

#[derive(Debug, Clone)]
pub struct ActivePulse {
    pub kind: FxKind,
    pub center: [f32; 3],
    pub color_lin: [f32; 3],
    pub amplitude: f32,
    pub speed: f32,
    pub sigma_rad: f32,
    pub started: Instant,
    pub lifetime_s: f32,
}

#[derive(Debug, Clone, Default)]
pub struct FxState {
    pub pulses: Vec<ActivePulse>,
}

impl FxState {
    pub fn push(&mut self, spec: &FxPulseSpec, now: Instant) {
        let color_lin = parse_hex_linear(&spec.color).unwrap_or([0.2, 0.7, 1.0]);
        let speed = spec.speed.clamp(0.15, 10.0);
        let lifetime_s = match spec.kind {
            FxKind::Ring => {
                let c = 2.6 * speed;
                (PI / c + 0.43 * 4.5).clamp(0.35, 12.0)
            }
            FxKind::Spot | FxKind::Flash => (spec.duration_ms as f32 / 1000.0).clamp(0.08, 10.0),
        };
        let pulse = ActivePulse {
            kind: spec.kind,
            center: unit_dir_from_yaw_pitch_deg(spec.yaw_deg, spec.pitch_deg),
            color_lin,
            amplitude: spec.amplitude.clamp(0.0, 4.0),
            speed,
            sigma_rad: spec.sigma_deg.clamp(2.0, 80.0).to_radians(),
            started: now,
            lifetime_s,
        };
        self.pulses.push(pulse);
        while self.pulses.len() > MAX_PULSES {
            self.pulses.remove(0);
        }
    }

    pub fn retain_active(&mut self, now: Instant) -> bool {
        self.pulses
            .retain(|p| now.saturating_duration_since(p.started).as_secs_f32() < p.lifetime_s);
        !self.pulses.is_empty()
    }
}

pub fn render_fx(state: &mut FxState, geom: &SphereGeometry, now: Instant, out: &mut [[f32; 4]]) {
    out.fill([0.0, 0.0, 0.0, 0.0]);
    state.retain_active(now);
    if state.pulses.is_empty() {
        return;
    }

    let edge_w = (geom.angular_pitch_rad * 0.75).clamp(0.045, 0.14);

    for pulse in &state.pulses {
        let elapsed = now.saturating_duration_since(pulse.started).as_secs_f32();
        if elapsed < 0.0 || elapsed >= pulse.lifetime_s {
            continue;
        }
        match pulse.kind {
            FxKind::Ring => {
                let c = 2.6 * pulse.speed;
                let tau = 0.40;
                let crest_t = (edge_w / c).max(1e-3) * 1.25;
                for (i, &d) in geom.dirs.iter().enumerate() {
                    let theta = angle_between(pulse.center, d);
                    let arrival = theta / c;
                    let local = elapsed - arrival;
                    if local < -0.01 {
                        continue;
                    }
                    let wake = smooth01((local + 0.009) / 0.009);
                    let crest = (-((local / crest_t).powi(2))).exp();
                    let trail = if local > 0.0 {
                        let behind_rad = c * local;
                        let trail_geom = (-((behind_rad / (edge_w * 3.0)).powi(2))).exp();
                        (-local / tau).exp() * trail_geom
                    } else {
                        0.0
                    };
                    let w = crest.max(trail) * pulse.amplitude * wake;
                    if w > 1e-4 {
                        out[i][0] += pulse.color_lin[0] * w;
                        out[i][1] += pulse.color_lin[1] * w;
                        out[i][2] += pulse.color_lin[2] * w;
                        out[i][3] = (out[i][3] + w).clamp(0.0, 1.0);
                    }
                }
            }
            FxKind::Spot => {
                let t_norm = (elapsed / pulse.lifetime_s).clamp(0.0, 1.0);
                let decay = (1.0 - t_norm) * (1.0 - t_norm);
                let inv_2s2 = 1.0 / (2.0 * pulse.sigma_rad * pulse.sigma_rad);
                for (i, &d) in geom.dirs.iter().enumerate() {
                    let theta = angle_between(pulse.center, d);
                    let w = (-theta * theta * inv_2s2).exp() * pulse.amplitude * decay;
                    if w > 1e-4 {
                        out[i][0] += pulse.color_lin[0] * w;
                        out[i][1] += pulse.color_lin[1] * w;
                        out[i][2] += pulse.color_lin[2] * w;
                        out[i][3] = (out[i][3] + w).clamp(0.0, 1.0);
                    }
                }
            }
            FxKind::Flash => {
                let t_norm = (elapsed / pulse.lifetime_s).clamp(0.0, 1.0);
                let env = (1.0 - t_norm).powi(2);
                let w = pulse.amplitude * env;
                if w > 1e-4 {
                    for px in out.iter_mut() {
                        px[0] += pulse.color_lin[0] * w;
                        px[1] += pulse.color_lin[1] * w;
                        px[2] += pulse.color_lin[2] * w;
                        px[3] = (px[3] + w).clamp(0.0, 1.0);
                    }
                }
            }
        }
    }
}

#[inline]
fn smooth01(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
