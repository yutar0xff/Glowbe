//! Spherical scrolling text source (supports transparent overlay onto shaders/avatar).

use std::f32::consts::PI;

use fontdue::layout::{CoordinateSystem, Layout, LayoutSettings, TextStyle};
use fontdue::Font;
use serde::{Deserialize, Serialize};

use crate::color::{lerp_rgb, parse_hex_linear};
use crate::geometry::{dot3, SphereGeometry};
use crate::orientation::{roll_tangent_basis, tangent_east_north, unit_dir_from_yaw_pitch_deg};

const RIBBON_HEIGHT_PX: usize = 64;
const RIBBON_PAD_Y_PX: f32 = 6.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextConfig {
    pub content: String,
    #[serde(default = "default_size")]
    pub text_size_deg: f32,
    #[serde(default = "default_speed")]
    pub speed_deg_per_sec: f32,
    #[serde(default)]
    pub yaw_deg: f32,
    #[serde(default = "default_pitch")]
    pub pitch_deg: f32,
    #[serde(default)]
    pub roll_deg: f32,
    #[serde(default)]
    pub fade_start_deg: f32,
    #[serde(default = "default_fade_end")]
    pub fade_end_deg: f32,
    #[serde(default = "default_thickness")]
    pub thickness: f32,
    #[serde(default = "default_loop_interval")]
    pub loop_interval_sec: f32,
    #[serde(default = "default_bg")]
    pub bg_color: String,
    #[serde(default)]
    pub bg_alpha: f32,
    #[serde(default = "default_fg")]
    pub text_color: String,
}

fn default_size() -> f32 {
    120.0
}
fn default_speed() -> f32 {
    140.0
}
fn default_pitch() -> f32 {
    15.0
}
fn default_fade_end() -> f32 {
    110.0
}
fn default_thickness() -> f32 {
    1.0
}
fn default_loop_interval() -> f32 {
    1.5
}
fn default_bg() -> String {
    "#000000".into()
}
fn default_fg() -> String {
    "#38bdf8".into()
}

impl Default for TextConfig {
    fn default() -> Self {
        Self {
            content: "Hello Glowbe v2".into(),
            text_size_deg: default_size(),
            speed_deg_per_sec: default_speed(),
            yaw_deg: 0.0,
            pitch_deg: default_pitch(),
            roll_deg: 0.0,
            fade_start_deg: 0.0,
            fade_end_deg: default_fade_end(),
            thickness: default_thickness(),
            loop_interval_sec: default_loop_interval(),
            bg_color: default_bg(),
            bg_alpha: 0.0,
            text_color: default_fg(),
        }
    }
}

struct RibbonData {
    width_px: usize,
    height_px: usize,
    cov: Vec<u8>,
}

#[derive(Default)]
pub struct TextRenderState {
    cached_content: String,
    cached_thickness: f32,
    ribbon: Option<RibbonData>,
    cached_key: Option<(String, u32, u32, u32, u32)>,
    samples: Vec<(f32, f32)>,
    elapsed: f32,
}

pub fn render_text(
    cfg: &TextConfig,
    state: &mut TextRenderState,
    font: Option<&Font>,
    geom: &SphereGeometry,
    dt: f32,
    out: &mut [[f32; 4]],
) {
    state.elapsed += dt;
    let bg_lin = parse_hex_linear(&cfg.bg_color).unwrap_or([0.0, 0.0, 0.0]);
    let fg_lin = parse_hex_linear(&cfg.text_color).unwrap_or([0.2, 0.55, 1.0]);
    let bg_a = cfg.bg_alpha.clamp(0.0, 1.0);

    let Some(font) = font else {
        for px in out.iter_mut() {
            *px = [bg_lin[0], bg_lin[1], bg_lin[2], bg_a];
        }
        return;
    };

    let thickness = cfg.thickness.clamp(0.0, 6.0);
    if state.ribbon.is_none()
        || state.cached_content != cfg.content
        || state.cached_thickness.to_bits() != thickness.to_bits()
    {
        state.ribbon = Some(build_ribbon(font, &cfg.content, thickness));
        state.cached_content = cfg.content.clone();
        state.cached_thickness = thickness;
    }
    let Some(ref ribbon) = state.ribbon else {
        return;
    };
    if ribbon.width_px == 0 || ribbon.height_px == 0 {
        for px in out.iter_mut() {
            *px = [bg_lin[0], bg_lin[1], bg_lin[2], bg_a];
        }
        return;
    }

    let yaw = cfg.yaw_deg.clamp(-180.0, 180.0);
    let pitch = cfg.pitch_deg.clamp(-80.0, 80.0);
    let roll = cfg.roll_deg.clamp(-180.0, 180.0);
    let key = (
        geom.layout_id.clone(),
        geom.front_yaw_deg.to_bits(),
        yaw.to_bits(),
        pitch.to_bits(),
        roll.to_bits(),
    );
    if state.cached_key.as_ref() != Some(&key) || state.samples.len() != geom.led_count {
        let c = unit_dir_from_yaw_pitch_deg(yaw, pitch);
        let (e0, n0) = tangent_east_north(c);
        let (east, north) = roll_tangent_basis(e0, n0, roll);
        state.samples = geom
            .dirs
            .iter()
            .map(|&d| {
                let x = dot3(d, east);
                let y = dot3(d, north);
                let z = dot3(d, c);
                let s = (x.atan2(z) / (2.0 * PI) + 0.5).rem_euclid(1.0);
                let t_deg = y.clamp(-1.0, 1.0).asin().to_degrees();
                (s, t_deg)
            })
            .collect();
        state.cached_key = Some(key);
    }

    let text_size_deg = cfg.text_size_deg.clamp(10.0, 180.0);
    let speed = cfg.speed_deg_per_sec.clamp(-360.0, 360.0);
    let fade_start = cfg.fade_start_deg.clamp(0.0, 180.0);
    let fade_end = cfg.fade_end_deg.clamp(0.0, 180.0);
    let loop_interval = cfg.loop_interval_sec.clamp(0.0, 30.0);

    let px_per_deg = ribbon.height_px as f32 / text_size_deg;
    let text_deg = ribbon.width_px as f32 / px_per_deg;
    let gap_deg = loop_interval * speed.abs();
    let period_deg = (text_deg + gap_deg).max(360.0);
    let initial_scroll = if speed >= 0.0 {
        (period_deg - 230.0).rem_euclid(period_deg)
    } else {
        0.0
    };
    let scroll_deg = initial_scroll + state.elapsed * speed;
    let half_band = 0.5 * text_size_deg;

    for (i, &(s, t_deg)) in state.samples.iter().enumerate() {
        let mut cov = 0.0f32;
        if t_deg.abs() <= half_band {
            let a_deg = (s * 360.0 + scroll_deg).rem_euclid(period_deg);
            let px = a_deg * px_per_deg;
            if px < ribbon.width_px as f32 {
                let y = (0.5 - t_deg / text_size_deg) * (ribbon.height_px as f32 - 1.0);
                cov = sample_ribbon_bilinear(ribbon, px, y);
            }
        }
        let d_seam = s.min(1.0 - s) * 360.0;
        let seam_fade = if fade_end <= fade_start {
            if d_seam >= fade_start {
                1.0
            } else {
                0.0
            }
        } else {
            smoothstep(fade_start, fade_end, d_seam)
        };
        let eff_cov = (cov * seam_fade).clamp(0.0, 1.0);
        let rgb = lerp_rgb(bg_lin, fg_lin, eff_cov);
        let alpha = (bg_a + (1.0 - bg_a) * eff_cov).clamp(0.0, 1.0);
        out[i] = [rgb[0], rgb[1], rgb[2], alpha];
    }
}

fn build_ribbon(font: &Font, content: &str, thickness: f32) -> RibbonData {
    let content = content.trim();
    if content.is_empty() {
        return RibbonData {
            width_px: 0,
            height_px: RIBBON_HEIGHT_PX,
            cov: Vec::new(),
        };
    }
    let height_px = RIBBON_HEIGHT_PX;
    let usable = (height_px as f32 - 2.0 * RIBBON_PAD_Y_PX).max(1.0);
    let ref_px = 100.0f32;
    let line_ratio = font
        .horizontal_line_metrics(ref_px)
        .map(|m| m.new_line_size / ref_px)
        .filter(|r| *r > 0.0)
        .unwrap_or(1.35);
    let glyph_px = (usable / line_ratio).max(1.0);
    let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
    layout.reset(&LayoutSettings {
        x: 0.0,
        y: RIBBON_PAD_Y_PX,
        ..LayoutSettings::default()
    });
    layout.append(&[font], &TextStyle::new(content, glyph_px, 0));

    let glyphs = layout.glyphs();
    let mut width = 0f32;
    for g in glyphs {
        width = width.max(g.x + g.width as f32);
    }
    let width_px = (width.ceil() as usize).max(1);
    let mut cov = vec![0u8; width_px * height_px];
    for g in glyphs {
        if g.width == 0 || g.height == 0 {
            continue;
        }
        let (_, bitmap) = font.rasterize_config(g.key);
        for gy in 0..g.height {
            for gx in 0..g.width {
                let a = bitmap[gy * g.width + gx];
                if a == 0 {
                    continue;
                }
                let px = g.x as isize + gx as isize;
                let py = g.y as isize + gy as isize;
                if px < 0 || py < 0 || px as usize >= width_px || py as usize >= height_px {
                    continue;
                }
                let i = py as usize * width_px + px as usize;
                cov[i] = cov[i].max(a);
            }
        }
    }
    let cov = apply_thickness(cov, width_px, height_px, thickness);
    RibbonData {
        width_px,
        height_px,
        cov,
    }
}

fn apply_thickness(cov: Vec<u8>, w: usize, h: usize, thickness: f32) -> Vec<u8> {
    if thickness <= 0.0 || w == 0 || h == 0 {
        return cov;
    }
    let r0 = thickness.floor() as usize;
    let frac = thickness - r0 as f32;
    if frac <= 1e-3 {
        return dilate(&cov, w, h, r0);
    }
    let a = dilate(&cov, w, h, r0);
    let b = dilate(&cov, w, h, r0 + 1);
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| {
            (f32::from(x) + (f32::from(y) - f32::from(x)) * frac)
                .round()
                .clamp(0.0, 255.0) as u8
        })
        .collect()
}

fn dilate(src: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    if r == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0u8; w * h];
    for y in 0..h {
        let row = &src[y * w..y * w + w];
        let out = &mut tmp[y * w..y * w + w];
        for (x, o) in out.iter_mut().enumerate() {
            let x0 = x.saturating_sub(r);
            let x1 = (x + r).min(w - 1);
            *o = row[x0..=x1].iter().copied().max().unwrap_or(0);
        }
    }
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(r);
        let y1 = (y + r).min(h - 1);
        for x in 0..w {
            let mut m = 0u8;
            for yi in y0..=y1 {
                m = m.max(tmp[yi * w + x]);
            }
            out[y * w + x] = m;
        }
    }
    out
}

fn sample_ribbon_bilinear(ribbon: &RibbonData, x: f32, y: f32) -> f32 {
    let w = ribbon.width_px;
    let h = ribbon.height_px;
    if w == 0 || h == 0 {
        return 0.0;
    }
    let x = x.clamp(0.0, w as f32 - 1.0);
    let y = y.clamp(0.0, h as f32 - 1.0);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let at = |xi: usize, yi: usize| f32::from(ribbon.cov[yi * w + xi]) / 255.0;
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bot = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bot * fy
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn positive_speed_scrolls_right_to_left() {
        let font_bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../assets/text/NotoSansJP.ttf"
        ))
        .expect("font");
        let font = Font::from_bytes(font_bytes, fontdue::FontSettings::default()).expect("parse");
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let geom = SphereGeometry::load(&dir, "geodesic-2v-60", 0.0).expect("geom");
        let cfg = TextConfig {
            content: "GLOWBE".into(),
            text_size_deg: 60.0,
            speed_deg_per_sec: 90.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            fade_start_deg: 0.0,
            fade_end_deg: 0.0,
            thickness: 1.0,
            loop_interval_sec: 0.0,
            bg_color: "#000000".into(),
            bg_alpha: 0.0,
            text_color: "#ffffff".into(),
        };
        let mut state = TextRenderState::default();
        let mut out0 = vec![[0.0; 4]; geom.led_count];
        render_text(&cfg, &mut state, Some(&font), &geom, 0.1, &mut out0);

        let mean_u = |frame: &[[f32; 4]]| {
            let mut sum_w = 0.0f32;
            let mut sum_uw = 0.0f32;
            for (i, px) in frame.iter().enumerate() {
                let w = px[3];
                if w > 0.1 {
                    sum_w += w;
                    sum_uw += geom.uvs[i][0] * w;
                }
            }
            (sum_w, sum_uw / sum_w.max(1e-6))
        };

        let (w0, u0) = mean_u(&out0);
        let mut out1 = vec![[0.0; 4]; geom.led_count];
        render_text(&cfg, &mut state, Some(&font), &geom, 0.35, &mut out1);
        let (w1, u1) = mean_u(&out1);
        assert!(w0 > 0.0 && w1 > 0.0);
        assert!(u1 < u0, "expected right-to-left scroll (u1={u1} < u0={u0})");
    }
}
