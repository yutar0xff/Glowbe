//! Unified LayerSource enum dispatching to all spherical rendering backends.

pub mod audio_viz;
pub mod avatar;
pub mod canvas;
pub mod fx;
pub mod shader;
pub mod shader_presets;
pub mod solid;
pub mod stream;
pub mod text;

use std::sync::Arc;
use std::time::Instant;

use fontdue::Font;
use serde::{Deserialize, Serialize};

use crate::geometry::SphereGeometry;
use crate::signals::SignalSnapshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LayerSource {
    Solid(solid::SolidConfig),
    Gradient(solid::GradientConfig),
    Avatar(avatar::AvatarConfig),
    Shader(shader::ShaderConfig),
    Canvas(canvas::CanvasConfig),
    Text(text::TextConfig),
    AudioViz(audio_viz::AudioVizConfig),
    Stream(stream::StreamConfig),
    Fx(fx::FxStateConfig),
}

/// Wrapper in `fx` config so serialized Fx layers stay clean and extensible.
impl LayerSource {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Solid(_) => "solid",
            Self::Gradient(_) => "gradient",
            Self::Avatar(_) => "avatar",
            Self::Shader(_) => "shader",
            Self::Canvas(_) => "canvas",
            Self::Text(_) => "text",
            Self::AudioViz(_) => "audioViz",
            Self::Stream(_) => "stream",
            Self::Fx(_) => "fx",
        }
    }
}

#[derive(Default)]
pub enum SourceRuntimeState {
    #[default]
    None,
    Avatar(avatar::AvatarState),
    Shader {
        code: String,
        compiled: Option<shader::CompiledShader>,
        error: Option<String>,
    },
    Text(text::TextRenderState),
    AudioViz(audio_viz::AudioVizState),
    Fx(fx::FxState),
}

pub struct RenderCtx<'a> {
    pub geom: &'a SphereGeometry,
    pub signals: &'a SignalSnapshot,
    pub stream_hub: &'a Arc<stream::StreamHub>,
    pub font: Option<&'a Font>,
    pub now: Instant,
    pub time_sec: f32,
    pub dt: f32,
}

pub fn sync_runtime_state(src: &LayerSource, state: &mut SourceRuntimeState) -> Result<(), String> {
    match src {
        LayerSource::Avatar(cfg) => {
            if let SourceRuntimeState::Avatar(st) = state {
                if cfg.behavior == avatar::AvatarBehavior::VictoryOrbit {
                    st.restart_behavior();
                }
            } else {
                *state = SourceRuntimeState::Avatar(avatar::AvatarState::default());
            }
        }
        LayerSource::Shader(cfg) => {
            let needs_compile = match state {
                SourceRuntimeState::Shader { code, .. } => code != &cfg.code,
                _ => true,
            };
            if needs_compile {
                let effective_code = shader_presets::find_shader_preset(cfg.code.trim())
                    .map(|p| p.code)
                    .unwrap_or(cfg.code.as_str());
                match shader::compile_shader(effective_code) {
                    Ok(compiled) => {
                        *state = SourceRuntimeState::Shader {
                            code: cfg.code.clone(),
                            compiled: Some(compiled),
                            error: None,
                        };
                    }
                    Err(e) => {
                        let msg = format!("{e:#}");
                        *state = SourceRuntimeState::Shader {
                            code: cfg.code.clone(),
                            compiled: None,
                            error: Some(msg.clone()),
                        };
                        return Err(msg);
                    }
                }
            }
        }
        LayerSource::Text(_) => {
            if !matches!(state, SourceRuntimeState::Text(_)) {
                *state = SourceRuntimeState::Text(text::TextRenderState::default());
            }
        }
        LayerSource::AudioViz(_) => {
            if !matches!(state, SourceRuntimeState::AudioViz(_)) {
                *state = SourceRuntimeState::AudioViz(audio_viz::AudioVizState::default());
            }
        }
        LayerSource::Fx(_) if !matches!(state, SourceRuntimeState::Fx(_)) => {
            *state = SourceRuntimeState::Fx(fx::FxState::default());
        }
        _ => {}
    }
    Ok(())
}

pub fn render_source(
    src: &LayerSource,
    state: &mut SourceRuntimeState,
    ctx: &RenderCtx<'_>,
    out: &mut [[f32; 4]],
) {
    match src {
        LayerSource::Solid(cfg) => solid::render_solid(cfg, out),
        LayerSource::Gradient(cfg) => solid::render_gradient(cfg, ctx.geom, out),
        LayerSource::Avatar(cfg) => {
            if !matches!(state, SourceRuntimeState::Avatar(_)) {
                *state = SourceRuntimeState::Avatar(avatar::AvatarState::default());
            }
            if let SourceRuntimeState::Avatar(st) = state {
                avatar::render_avatar(cfg, st, ctx.geom, ctx.signals, ctx.time_sec, ctx.dt, out);
            }
        }
        LayerSource::Shader(cfg) => {
            let _ = sync_runtime_state(src, state);
            if let SourceRuntimeState::Shader {
                compiled: Some(ref comp),
                ..
            } = state
            {
                shader::render_shader(comp, &cfg.params, ctx.geom, ctx.signals, ctx.time_sec, out);
            } else {
                out.fill([0.0, 0.0, 0.0, 0.0]);
            }
        }
        LayerSource::Canvas(cfg) => canvas::render_canvas(cfg, ctx.geom, out),
        LayerSource::Text(cfg) => {
            if !matches!(state, SourceRuntimeState::Text(_)) {
                *state = SourceRuntimeState::Text(text::TextRenderState::default());
            }
            if let SourceRuntimeState::Text(st) = state {
                text::render_text(cfg, st, ctx.font, ctx.geom, ctx.dt, out);
            }
        }
        LayerSource::AudioViz(cfg) => {
            if !matches!(state, SourceRuntimeState::AudioViz(_)) {
                *state = SourceRuntimeState::AudioViz(audio_viz::AudioVizState::default());
            }
            if let SourceRuntimeState::AudioViz(st) = state {
                audio_viz::render_audio_viz(cfg, st, ctx.geom, ctx.signals, ctx.time_sec, out);
            }
        }
        LayerSource::Stream(cfg) => {
            stream::render_stream(cfg, ctx.stream_hub, ctx.geom, ctx.now, out)
        }
        LayerSource::Fx(_) => {
            if let SourceRuntimeState::Fx(st) = state {
                fx::render_fx(st, ctx.geom, ctx.now, out);
            } else {
                out.fill([0.0, 0.0, 0.0, 0.0]);
            }
        }
    }
}
