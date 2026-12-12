//! Built-in spherical shader presets showcasing L2 Code-as-Light.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderPreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub code: &'static str,
    pub default_params: [f32; 8],
}

pub const SHADER_PRESETS: &[ShaderPreset] = &[
    ShaderPreset {
        id: "aurora-borealis",
        display_name: "Aurora Borealis",
        description: "Flowing polar ribbons with seamless 3D turbulence",
        code: r#"let warp = fbm3(dir * 2.2 + vec3(0.0, t * 0.25, t * 0.12));
let band = smoothstep(0.65, 0.05, abs(y - 0.35 + (warp - 0.5) * 0.95));
let curtain = sin(az * 3.0 + warp * 8.0 + t * 0.9) * 0.5 + 0.5;
let hue = mix(0.44, 0.78, curtain * 0.6 + (1.0 - band) * 0.4);
let glow = band * (0.45 + 0.55 * curtain) * (1.0 + rms * 1.4);
let sky = vec3(0.005, 0.012, 0.035);
sky + hsv(hue, 0.85, 0.95) * glow"#,
        default_params: [1.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    ShaderPreset {
        id: "solar-plasma",
        display_name: "Solar Plasma",
        description: "Convective star surface with erupting magnetic flares",
        code: r#"let p = dir * (2.8 + p0 * 1.5);
let n1 = fbm3(p + vec3(t * 0.35, -t * 0.2, t * 0.15));
let n2 = fbm3(p * 1.8 - vec3(t * 0.4, t * 0.3, 0.0) + vec3(n1));
let heat = clamp(n1 * 0.65 + n2 * 0.65 + bass * 0.4, 0.0, 1.35);
let cool = vec3(0.28, 0.015, 0.004);
let hot = vec3(1.0, 0.36, 0.03);
let core = vec3(1.0, 0.92, 0.65);
mix(mix(cool, hot, smoothstep(0.25, 0.75, heat)), core, smoothstep(0.78, 1.15, heat))"#,
        default_params: [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    ShaderPreset {
        id: "ocean-calm",
        display_name: "Ocean Calm",
        description: "Meditative deep-sea bioluminescent currents",
        code: r#"let drift = fbm3(dir * 2.0 + vec3(t * 0.16, t * 0.08, -t * 0.12));
let caustic = pow(smoothstep(0.35, 0.88, drift), 2.0);
let depth = smoothstep(-0.7, 0.9, y);
let deep = vec3(0.004, 0.025, 0.09);
let crest = vec3(0.05, 0.68, 0.92);
mix(deep, crest, depth * 0.45 + caustic * 0.75)"#,
        default_params: [0.0; 8],
    },
    ShaderPreset {
        id: "thinking-vortex",
        display_name: "Thinking Vortex",
        description: "Swirling cognitive orbital bands for AI reasoning states",
        code: r#"let swirl = az + y * 3.8 - t * (1.8 + p0 * 2.0);
let wave = pow(0.5 + 0.5 * sin(swirl * 2.0), 3.0);
let cap = smoothstep(-0.2, 0.85, y);
let pulse = 0.65 + 0.35 * sin(t * 3.2);
let c1 = vec3(0.04, 0.25, 1.0);
let c2 = vec3(0.45, 0.12, 1.0);
let c = mix(c1, c2, 0.5 + 0.5 * sin(az - t));
c * wave * cap * pulse + vec3(0.01, 0.03, 0.08)"#,
        default_params: [0.4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    ShaderPreset {
        id: "earth-daynight",
        display_name: "Earth Day/Night",
        description:
            "Procedural rotating planet with oceans, continents, clouds, and city twilight",
        code: r#"let rot = dir.x * cos(t * 0.25) - dir.z * sin(t * 0.25);
let rotz = dir.x * sin(t * 0.25) + dir.z * cos(t * 0.25);
let p = vec3(rot, y, rotz);
let continent = fbm3(p * 2.6 + vec3(1.4, -0.8, 2.1));
let land = smoothstep(0.51, 0.56, continent);
let clouds = smoothstep(0.56, 0.76, fbm3(p * 3.8 + vec3(t * 0.12, 0.0, 0.0)));
let polar = smoothstep(0.76, 0.92, abs(y));
let terrain = mix(vec3(0.02, 0.14, 0.52), vec3(0.06, 0.36, 0.11), land);
let surface = mix(terrain, vec3(0.85, 0.92, 1.0), max(polar, clouds * 0.65));
let sun = smoothstep(-0.25, 0.35, dir.x * 0.85 + dir.z * 0.45);
let night = vec3(0.005, 0.01, 0.03) + vec3(1.0, 0.58, 0.15) * land * smoothstep(0.58, 0.72, fbm3(p * 11.0)) * 0.45;
mix(night, surface, sun)"#,
        default_params: [0.0; 8],
    },
    ShaderPreset {
        id: "audio-nebula",
        display_name: "Audio Nebula",
        description: "Voice & music reactive cosmic nebula",
        code: r#"let energy = clamp(rms * 1.8 + speech * 1.4, 0.08, 1.8);
let n = fbm3(dir * 2.5 + vec3(0.0, t * 0.3, t * 0.2));
let core = smoothstep(0.25, 0.88, n + energy * 0.28);
let hue = fract(0.62 + n * 0.28 + mid * 0.2 + t * 0.03);
let burst = onset * smoothstep(0.4, 0.0, abs(y)) * 0.7;
hsv(hue, 0.88, 0.95) * core * energy + vec3(0.9, 0.95, 1.0) * burst"#,
        default_params: [0.0; 8],
    },
];

pub fn find_shader_preset(id: &str) -> Option<&'static ShaderPreset> {
    SHADER_PRESETS.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::SphereGeometry;
    use crate::signals::SignalSnapshot;
    use crate::sources::shader::{compile_shader, render_shader};
    use std::path::PathBuf;
    use std::time::Instant;

    #[test]
    fn all_shader_presets_compile_and_render_fast() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let geom = SphereGeometry::load(&dir, "geodesic-2v-60", 0.0).unwrap();
        let signals = SignalSnapshot {
            rms: 0.4,
            low: 0.5,
            mid: 0.3,
            onset: 0.6,
            speech_level: 0.4,
            ..Default::default()
        };
        let mut out = vec![[0.0f32; 4]; geom.led_count];

        for preset in SHADER_PRESETS {
            let compiled = compile_shader(preset.code)
                .unwrap_or_else(|e| panic!("preset {} failed to compile: {e:#}", preset.id));
            let t0 = Instant::now();
            render_shader(
                &compiled,
                &preset.default_params,
                &geom,
                &signals,
                1.5,
                &mut out,
            );
            let elapsed = t0.elapsed();
            assert!(
                elapsed.as_secs_f32() < 0.02,
                "preset {} took {:?} (>20ms)",
                preset.id,
                elapsed
            );
            let sum: f32 = out.iter().map(|p| p[0] + p[1] + p[2]).sum();
            assert!(sum > 1.0, "preset {} rendered dark ({sum})", preset.id);
            assert!(out.iter().all(|p| p.iter().all(|c| c.is_finite())));
        }
    }
}
