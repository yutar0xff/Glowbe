//! Solid color and spherical gradient layer sources.

use crate::color::{lerp_rgb, parse_hex_linear};
use crate::geometry::SphereGeometry;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SolidConfig {
    /// Hex color e.g. "#0f172a"
    pub color: String,
    #[serde(default = "default_alpha")]
    pub alpha: f32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientConfig {
    /// North / top color (hex)
    pub top_color: String,
    /// Equator / mid color (optional; if omitted, 2-stop blend)
    #[serde(default)]
    pub mid_color: Option<String>,
    /// South / bottom color (hex)
    pub bottom_color: String,
    /// Axis pitch (deg, 90 = vertical Y-axis)
    #[serde(default = "default_axis_pitch")]
    pub axis_pitch_deg: f32,
    #[serde(default)]
    pub axis_yaw_deg: f32,
}

fn default_alpha() -> f32 {
    1.0
}

fn default_axis_pitch() -> f32 {
    90.0
}

pub fn render_solid(cfg: &SolidConfig, out: &mut [[f32; 4]]) {
    let rgb = parse_hex_linear(&cfg.color).unwrap_or([0.0, 0.0, 0.0]);
    let a = cfg.alpha.clamp(0.0, 1.0);
    for px in out.iter_mut() {
        *px = [rgb[0], rgb[1], rgb[2], a];
    }
}

pub fn render_gradient(cfg: &GradientConfig, geom: &SphereGeometry, out: &mut [[f32; 4]]) {
    let top = parse_hex_linear(&cfg.top_color).unwrap_or([0.05, 0.15, 0.4]);
    let bot = parse_hex_linear(&cfg.bottom_color).unwrap_or([0.01, 0.02, 0.06]);
    let mid = cfg.mid_color.as_deref().and_then(parse_hex_linear);
    let axis =
        crate::orientation::unit_dir_from_yaw_pitch_deg(cfg.axis_yaw_deg, cfg.axis_pitch_deg);

    for (i, d) in geom.dirs.iter().enumerate() {
        let dot = (d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2]).clamp(-1.0, 1.0);
        // t = 0 at bottom (-axis), 1 at top (+axis)
        let t = 0.5 + 0.5 * dot;
        let rgb = match mid {
            Some(m) => {
                if t < 0.5 {
                    lerp_rgb(bot, m, t * 2.0)
                } else {
                    lerp_rgb(m, top, (t - 0.5) * 2.0)
                }
            }
            None => lerp_rgb(bot, top, t),
        };
        out[i] = [rgb[0], rgb[1], rgb[2], 1.0];
    }
}
