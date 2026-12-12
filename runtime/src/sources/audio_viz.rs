//! Audio visualizer layer source reading directly from SignalBus (supporting alpha overlays).

use serde::{Deserialize, Serialize};

use crate::audio::{
    render_visualizer, AudioVisualizerPalette, AudioVisualizerParams, AudioVisualizerPattern,
    RenderInput, VisualizerSceneState,
};
use crate::color::srgb_u8_to_linear;
use crate::geometry::SphereGeometry;
use crate::signals::SignalSnapshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioVizConfig {
    #[serde(default)]
    pub pattern: AudioVisualizerPattern,
    #[serde(default)]
    pub palette: AudioVisualizerPalette,
    #[serde(default = "default_one")]
    pub intensity: f32,
    #[serde(default = "default_one")]
    pub motion: f32,
    #[serde(default = "default_persistence")]
    pub persistence: f32,
    #[serde(default = "default_gamma")]
    pub gamma: f32,
    #[serde(default)]
    pub transparent_bg: bool,
}

fn default_one() -> f32 {
    1.0
}
fn default_persistence() -> f32 {
    0.55
}
fn default_gamma() -> f32 {
    1.75
}

impl Default for AudioVizConfig {
    fn default() -> Self {
        Self {
            pattern: AudioVisualizerPattern::default(),
            palette: AudioVisualizerPalette::default(),
            intensity: 1.0,
            motion: 1.0,
            persistence: 0.55,
            gamma: 1.75,
            transparent_bg: false,
        }
    }
}

#[derive(Default)]
pub struct AudioVizState {
    scene: VisualizerSceneState,
    rgb_scratch: Vec<u8>,
    uv_scratch: Vec<(f32, f32)>,
}

pub fn render_audio_viz(
    cfg: &AudioVizConfig,
    state: &mut AudioVizState,
    geom: &SphereGeometry,
    signals: &SignalSnapshot,
    time_sec: f32,
    out: &mut [[f32; 4]],
) {
    let expected = geom.led_count * 3;
    if state.rgb_scratch.len() != expected {
        state.rgb_scratch.resize(expected, 0);
    }
    if state.uv_scratch.len() != geom.led_count {
        state.uv_scratch = geom.uvs.iter().map(|&[u, v]| (u, v)).collect();
    }

    let mut params = AudioVisualizerParams {
        pattern: cfg.pattern,
        palette: cfg.palette,
        intensity: cfg.intensity,
        motion: cfg.motion,
        persistence: cfg.persistence,
        gamma: cfg.gamma,
        attack: 0.35,
        release: 0.12,
    };
    params.clamp_mut();

    render_visualizer(
        &mut state.rgb_scratch,
        &RenderInput {
            params: &params,
            rms: signals.rms,
            low: signals.low,
            mid: signals.mid,
            high: signals.high,
            centroid: signals.centroid,
            flux: signals.flux,
            onset: signals.onset,
            bands: &signals.bands,
            uv: &state.uv_scratch,
            time_sec,
        },
        &mut state.scene,
    );

    for (i, dst) in out.iter_mut().enumerate() {
        let o = i * 3;
        let r = srgb_u8_to_linear(state.rgb_scratch[o]);
        let g = srgb_u8_to_linear(state.rgb_scratch[o + 1]);
        let b = srgb_u8_to_linear(state.rgb_scratch[o + 2]);
        let alpha = if cfg.transparent_bg {
            (r.max(g).max(b) * 1.8).clamp(0.0, 1.0)
        } else {
            1.0
        };
        *dst = [r, g, b, alpha];
    }
}
