//! Semantic Agent Facade (L4): translates AI operational states, emotions, gaze,
//! notifications, and spontaneous creations into layered scenes and cues.

use serde::{Deserialize, Serialize};

use crate::scene::cue::{CueAction, CueSpec, CueStep};
use crate::scene::layer::{
    BlendMode, DisconnectPolicy, EnvelopeSpec, LayerUpsert, LeaseSpec, SignalBinding,
};
use crate::sources::avatar::{AvatarBehavior, AvatarConfig, AvatarEmotion, AvatarPalette};
use crate::sources::canvas::{CanvasConfig, CanvasPrimitive};
use crate::sources::fx::{FxKind, FxPulseSpec};
use crate::sources::shader::ShaderConfig;
use crate::sources::shader_presets::find_shader_preset;
use crate::sources::solid::{GradientConfig, SolidConfig};
use crate::sources::text::TextConfig;
use crate::sources::LayerSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AgentStateKind {
    #[default]
    Idle,
    Listening,
    Thinking,
    Working,
    Speaking,
    Waiting,
    Success,
    Warning,
    Error,
    Sleeping,
}

impl AgentStateKind {
    pub const ALL: [Self; 10] = [
        Self::Idle,
        Self::Listening,
        Self::Thinking,
        Self::Working,
        Self::Speaking,
        Self::Waiting,
        Self::Success,
        Self::Warning,
        Self::Error,
        Self::Sleeping,
    ];

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "idle" => Some(Self::Idle),
            "listening" | "listen" => Some(Self::Listening),
            "thinking" | "think" => Some(Self::Thinking),
            "working" | "busy" => Some(Self::Working),
            "speaking" | "speak" | "talking" => Some(Self::Speaking),
            "waiting" | "wait" | "approval" => Some(Self::Waiting),
            "success" | "done" | "ok" => Some(Self::Success),
            "warning" | "warn" => Some(Self::Warning),
            "error" | "fail" | "failed" => Some(Self::Error),
            "sleeping" | "sleep" | "off" => Some(Self::Sleeping),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Listening => "listening",
            Self::Thinking => "thinking",
            Self::Working => "working",
            Self::Speaking => "speaking",
            Self::Waiting => "waiting",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Sleeping => "sleeping",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AgentTheme {
    #[default]
    Agent,
    Orb,
}

impl AgentTheme {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "agent" | "avatar" | "face" => Some(Self::Agent),
            "orb" | "minimal" | "ambient" => Some(Self::Orb),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Orb => "orb",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NotifyLevel {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl NotifyLevel {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "info" => Some(Self::Info),
            "success" | "ok" => Some(Self::Success),
            "warning" | "warn" => Some(Self::Warning),
            "error" | "err" => Some(Self::Error),
            _ => None,
        }
    }

    pub fn color_hex(self) -> &'static str {
        match self {
            Self::Info => "#38bdf8",
            Self::Success => "#22c55e",
            Self::Warning => "#f59e0b",
            Self::Error => "#ef4444",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetAgentStateArgs {
    pub state: AgentStateKind,
    #[serde(default)]
    pub theme: Option<AgentTheme>,
    #[serde(default)]
    pub palette: Option<AvatarPalette>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub progress: Option<f32>,
    #[serde(default)]
    pub ttl_ms: Option<u64>,
}

pub fn build_agent_state_cue(args: &SetAgentStateArgs, owner: &str) -> CueSpec {
    let theme = args.theme.unwrap_or(AgentTheme::Agent);
    let mut steps = vec![
        CueStep {
            at_ms: 0,
            action: CueAction::RemoveLayer {
                id: "shader.lab".into(),
                fade_out_ms: Some(250),
            },
        },
        CueStep {
            at_ms: 0,
            action: CueAction::RemoveLayer {
                id: "shader".into(),
                fade_out_ms: Some(250),
            },
        },
        CueStep {
            at_ms: 0,
            action: CueAction::RemoveLayer {
                id: "media.player".into(),
                fade_out_ms: Some(250),
            },
        },
    ];
    let owner = owner.to_string();

    match theme {
        AgentTheme::Agent => {
            let (emotion, default_pal, aura_int, look_pitch) = match args.state {
                AgentStateKind::Idle => (AvatarEmotion::Neutral, AvatarPalette::Cobalt, 0.20, 0.0),
                AgentStateKind::Listening => {
                    (AvatarEmotion::Neutral, AvatarPalette::Mint, 0.55, 4.0)
                }
                AgentStateKind::Thinking => {
                    (AvatarEmotion::Neutral, AvatarPalette::Violet, 0.70, 8.0)
                }
                AgentStateKind::Working => {
                    (AvatarEmotion::Neutral, AvatarPalette::Cobalt, 0.65, -2.0)
                }
                AgentStateKind::Speaking => {
                    (AvatarEmotion::Happy, AvatarPalette::Cobalt, 0.75, 2.0)
                }
                AgentStateKind::Waiting => {
                    (AvatarEmotion::Neutral, AvatarPalette::Amber, 0.45, 3.0)
                }
                AgentStateKind::Success => (AvatarEmotion::Excited, AvatarPalette::Mint, 0.90, 5.0),
                AgentStateKind::Warning => {
                    (AvatarEmotion::Suspicious, AvatarPalette::Amber, 0.75, 0.0)
                }
                AgentStateKind::Error => (AvatarEmotion::Scared, AvatarPalette::Ember, 0.95, -4.0),
                AgentStateKind::Sleeping => {
                    (AvatarEmotion::Sleepy, AvatarPalette::Obsidian, 0.05, -8.0)
                }
            };
            let palette = args.palette.unwrap_or(default_pal);
            let behavior = match args.state {
                AgentStateKind::Thinking => AvatarBehavior::ThinkTilt,
                AgentStateKind::Error => AvatarBehavior::GlitchJump,
                AgentStateKind::Success => AvatarBehavior::VictoryOrbit,
                _ => AvatarBehavior::Normal,
            };

            let avatar_cfg = AvatarConfig {
                emotion,
                palette,
                behavior,
                look_pitch_deg: look_pitch,
                aura_intensity: aura_int,
                auto_blink: args.state != AgentStateKind::Sleeping,
                auto_gaze: matches!(
                    args.state,
                    AgentStateKind::Idle | AgentStateKind::Listening | AgentStateKind::Thinking
                ),
                ..Default::default()
            };

            steps.push(CueStep {
                at_ms: 0,
                action: CueAction::UpsertLayer(LayerUpsert {
                    id: "agent.base".into(),
                    z: 0,
                    owner: owner.clone(),
                    enabled: true,
                    opacity: 1.0,
                    blend: BlendMode::Normal,
                    transform: Default::default(),
                    lease: LeaseSpec {
                        ttl_ms: args.ttl_ms,
                        on_disconnect: DisconnectPolicy::Keep,
                    },
                    envelope: EnvelopeSpec {
                        fade_in_ms: 220,
                        fade_out_ms: 350,
                    },
                    bindings: vec![
                        SignalBinding {
                            target: "avatar.visemeOpen".into(),
                            signal: "speech.level".into(),
                            in_min: 0.0,
                            in_max: 1.0,
                            out_min: 0.0,
                            out_max: 0.95,
                            clamp: true,
                        },
                        SignalBinding {
                            target: "avatar.auraIntensity".into(),
                            signal: "audio.rms".into(),
                            in_min: 0.0,
                            in_max: 1.0,
                            out_min: aura_int,
                            out_max: (aura_int + 0.8).min(1.5),
                            clamp: true,
                        },
                    ],
                    source: LayerSource::Avatar(avatar_cfg),
                }),
            });

            // Continuous 360-deg crown halo for Thinking / Working / Waiting (or explicit progress arc)
            if matches!(
                args.state,
                AgentStateKind::Thinking | AgentStateKind::Working | AgentStateKind::Waiting
            ) {
                let status_source = build_status_ring_source(args.state, args.progress);
                steps.push(CueStep {
                    at_ms: 0,
                    action: CueAction::UpsertLayer(LayerUpsert {
                        id: "agent.status_ring".into(),
                        z: 20,
                        owner: owner.clone(),
                        enabled: true,
                        opacity: 0.90,
                        blend: BlendMode::Add,
                        transform: Default::default(),
                        lease: LeaseSpec {
                            ttl_ms: args.ttl_ms,
                            on_disconnect: DisconnectPolicy::Keep,
                        },
                        envelope: EnvelopeSpec {
                            fade_in_ms: 200,
                            fade_out_ms: 300,
                        },
                        bindings: vec![],
                        source: status_source,
                    }),
                });
            } else {
                steps.push(CueStep {
                    at_ms: 0,
                    action: CueAction::RemoveLayer {
                        id: "agent.status_ring".into(),
                        fade_out_ms: Some(200),
                    },
                });
            }

            // Continuous periodic sonar pulse while Listening
            if args.state == AgentStateKind::Listening {
                steps.push(CueStep {
                    at_ms: 0,
                    action: CueAction::UpsertLayer(LayerUpsert {
                        id: "agent.listening_fx".into(),
                        z: 25,
                        owner: owner.clone(),
                        enabled: true,
                        opacity: 0.85,
                        blend: BlendMode::Add,
                        transform: Default::default(),
                        lease: LeaseSpec {
                            ttl_ms: args.ttl_ms,
                            on_disconnect: DisconnectPolicy::Keep,
                        },
                        envelope: EnvelopeSpec {
                            fade_in_ms: 140,
                            fade_out_ms: 300,
                        },
                        bindings: vec![],
                        source: build_listening_fx_source(),
                    }),
                });
            } else {
                steps.push(CueStep {
                    at_ms: 0,
                    action: CueAction::RemoveLayer {
                        id: "agent.listening_fx".into(),
                        fade_out_ms: Some(250),
                    },
                });
            }

            // Trigger celebratory / alert pulse on transitions
            match args.state {
                AgentStateKind::Success => {
                    steps.push(CueStep {
                        at_ms: 0,
                        action: CueAction::TriggerFx {
                            layer_id: "fx".into(),
                            z: 400,
                            pulse: FxPulseSpec {
                                kind: FxKind::Ring,
                                yaw_deg: 0.0,
                                pitch_deg: 90.0,
                                color: "#22c55e".into(),
                                amplitude: 1.2,
                                speed: 1.3,
                                duration_ms: 900,
                                sigma_deg: 18.0,
                            },
                        },
                    });
                    // Second celebration burst right as the face lands back at front in Proud pose
                    steps.push(CueStep {
                        at_ms: 1380,
                        action: CueAction::TriggerFx {
                            layer_id: "fx".into(),
                            z: 400,
                            pulse: FxPulseSpec {
                                kind: FxKind::Ring,
                                yaw_deg: 0.0,
                                pitch_deg: 26.0,
                                color: "#fde047".into(),
                                amplitude: 1.15,
                                speed: 1.5,
                                duration_ms: 850,
                                sigma_deg: 16.0,
                            },
                        },
                    });
                }
                AgentStateKind::Error => steps.push(CueStep {
                    at_ms: 0,
                    action: CueAction::TriggerFx {
                        layer_id: "fx".into(),
                        z: 400,
                        pulse: FxPulseSpec {
                            kind: FxKind::Ring,
                            yaw_deg: 0.0,
                            pitch_deg: 0.0,
                            color: "#ef4444".into(),
                            amplitude: 1.4,
                            speed: 1.6,
                            duration_ms: 800,
                            sigma_deg: 20.0,
                        },
                    },
                }),
                _ => {}
            }
        }
        AgentTheme::Orb => {
            steps.push(CueStep {
                at_ms: 0,
                action: CueAction::RemoveLayer {
                    id: "agent.status_ring".into(),
                    fade_out_ms: Some(150),
                },
            });
            steps.push(CueStep {
                at_ms: 0,
                action: CueAction::RemoveLayer {
                    id: "agent.listening_fx".into(),
                    fade_out_ms: Some(150),
                },
            });
            let source = match args.state {
                AgentStateKind::Idle => LayerSource::Gradient(GradientConfig {
                    top_color: "#0ea5e9".into(),
                    mid_color: Some("#0f172a".into()),
                    bottom_color: "#020617".into(),
                    axis_pitch_deg: 90.0,
                    axis_yaw_deg: 0.0,
                }),
                AgentStateKind::Listening => LayerSource::Shader(ShaderConfig {
                    code: find_shader_preset("ocean-calm").unwrap().code.into(),
                    params: [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                }),
                AgentStateKind::Thinking | AgentStateKind::Working => {
                    LayerSource::Shader(ShaderConfig {
                        code: find_shader_preset("thinking-vortex").unwrap().code.into(),
                        params: [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    })
                }
                AgentStateKind::Speaking => LayerSource::Shader(ShaderConfig {
                    code: find_shader_preset("audio-nebula").unwrap().code.into(),
                    params: [0.0; 8],
                }),
                AgentStateKind::Waiting => LayerSource::Solid(SolidConfig {
                    color: "#d97706".into(),
                    alpha: 0.7,
                }),
                AgentStateKind::Success => LayerSource::Shader(ShaderConfig {
                    code: find_shader_preset("aurora-borealis").unwrap().code.into(),
                    params: [0.0; 8],
                }),
                AgentStateKind::Warning | AgentStateKind::Error => {
                    LayerSource::Shader(ShaderConfig {
                        code: find_shader_preset("solar-plasma").unwrap().code.into(),
                        params: [0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    })
                }
                AgentStateKind::Sleeping => LayerSource::Solid(SolidConfig {
                    color: "#02040a".into(),
                    alpha: 1.0,
                }),
            };
            steps.push(CueStep {
                at_ms: 0,
                action: CueAction::UpsertLayer(LayerUpsert {
                    id: "agent.base".into(),
                    z: 0,
                    owner: owner.clone(),
                    enabled: true,
                    opacity: 1.0,
                    blend: BlendMode::Normal,
                    transform: Default::default(),
                    lease: LeaseSpec {
                        ttl_ms: args.ttl_ms,
                        on_disconnect: DisconnectPolicy::Keep,
                    },
                    envelope: EnvelopeSpec {
                        fade_in_ms: 280,
                        fade_out_ms: 350,
                    },
                    bindings: vec![],
                    source,
                }),
            });
        }
    }

    if let Some(ref msg) = args.message {
        let trimmed = msg.trim();
        if !trimmed.is_empty() {
            steps.push(CueStep {
                at_ms: 0,
                action: CueAction::UpsertLayer(LayerUpsert {
                    id: "agent.message".into(),
                    z: 300,
                    owner,
                    enabled: true,
                    opacity: 1.0,
                    blend: BlendMode::Normal,
                    transform: Default::default(),
                    lease: LeaseSpec {
                        ttl_ms: Some(args.ttl_ms.unwrap_or(6000)),
                        on_disconnect: DisconnectPolicy::Keep,
                    },
                    envelope: EnvelopeSpec {
                        fade_in_ms: 150,
                        fade_out_ms: 400,
                    },
                    bindings: vec![],
                    source: LayerSource::Text(TextConfig {
                        content: trimmed.to_string(),
                        bg_alpha: 0.0,
                        text_color: "#f8fafc".into(),
                        ..Default::default()
                    }),
                }),
            });
        }
    }

    CueSpec {
        id: Some("agent.state".into()),
        steps,
    }
}

pub fn build_express_cue(
    emotion: AvatarEmotion,
    palette: Option<AvatarPalette>,
    look_yaw_deg: Option<f32>,
    look_pitch_deg: Option<f32>,
    _owner: &str,
) -> CueSpec {
    CueSpec {
        id: Some("agent.express".into()),
        steps: vec![
            CueStep {
                at_ms: 0,
                action: CueAction::RemoveLayer {
                    id: "shader.lab".into(),
                    fade_out_ms: Some(250),
                },
            },
            CueStep {
                at_ms: 0,
                action: CueAction::RemoveLayer {
                    id: "shader".into(),
                    fade_out_ms: Some(250),
                },
            },
            CueStep {
                at_ms: 0,
                action: CueAction::RemoveLayer {
                    id: "media.player".into(),
                    fade_out_ms: Some(250),
                },
            },
            CueStep {
                at_ms: 0,
                action: CueAction::SetAvatar {
                    layer_id: "agent.base".into(),
                    emotion: Some(emotion),
                    palette,
                    look_yaw_deg,
                    look_pitch_deg,
                    viseme_open: None,
                    viseme_width: None,
                    blink: false,
                },
            },
        ],
    }
}

pub fn build_notify_cue(
    message: Option<&str>,
    level: NotifyLevel,
    ttl_ms: u64,
    owner: &str,
) -> CueSpec {
    let color = level.color_hex().to_string();
    let mut steps = vec![CueStep {
        at_ms: 0,
        action: CueAction::TriggerFx {
            layer_id: "fx".into(),
            z: 400,
            pulse: FxPulseSpec {
                kind: FxKind::Ring,
                yaw_deg: 0.0,
                pitch_deg: 90.0,
                color: color.clone(),
                amplitude: 1.25,
                speed: 1.25,
                duration_ms: 900,
                sigma_deg: 18.0,
            },
        },
    }];

    if let Some(msg) = message.map(str::trim).filter(|s| !s.is_empty()) {
        steps.push(CueStep {
            at_ms: 160,
            action: CueAction::UpsertLayer(LayerUpsert {
                id: "agent.notify".into(),
                z: 300,
                owner: owner.to_string(),
                enabled: true,
                opacity: 1.0,
                blend: BlendMode::Normal,
                transform: Default::default(),
                lease: LeaseSpec {
                    ttl_ms: Some(ttl_ms.clamp(500, 60_000)),
                    on_disconnect: DisconnectPolicy::Keep,
                },
                envelope: EnvelopeSpec {
                    fade_in_ms: 140,
                    fade_out_ms: 450,
                },
                bindings: vec![],
                source: LayerSource::Text(TextConfig {
                    content: msg.to_string(),
                    bg_color: "#020617".into(),
                    bg_alpha: 0.55,
                    text_color: color,
                    text_size_deg: 105.0,
                    speed_deg_per_sec: 145.0,
                    ..Default::default()
                }),
            }),
        });
    }

    CueSpec {
        id: Some("agent.notify".into()),
        steps,
    }
}

struct SpinnerStyle {
    rgb: [f32; 3],
    speed: f32,
    wobble: f32,
    arc_base: f32,
    arc_amp: f32,
    track: f32,
}

fn build_status_ring_source(state: AgentStateKind, progress: Option<f32>) -> LayerSource {
    if let Some(prog) = progress {
        let ring_col = match state {
            AgentStateKind::Thinking => "#a855f7",
            AgentStateKind::Working => "#38bdf8",
            _ => "#f59e0b",
        };
        return LayerSource::Canvas(CanvasConfig {
            background: None,
            background_alpha: 0.0,
            primitives: vec![CanvasPrimitive::ProgressRing {
                pitch_deg: 64.0,
                progress: prog,
                thickness_deg: 8.0,
                active_color: ring_col.into(),
                track_color: Some("#334155".into()),
                start_yaw_deg: 0.0,
            }],
        });
    }

    let style = match state {
        AgentStateKind::Thinking => SpinnerStyle {
            rgb: [0.48, 0.16, 1.00],
            speed: 0.72,
            wobble: 0.14,
            arc_base: 0.34,
            arc_amp: 0.14,
            track: 0.08,
        },
        AgentStateKind::Working => SpinnerStyle {
            rgb: [0.04, 0.64, 1.00],
            speed: 1.05,
            wobble: 0.06,
            arc_base: 0.36,
            arc_amp: 0.08,
            track: 0.08,
        },
        _ => SpinnerStyle {
            rgb: [1.00, 0.50, 0.04],
            speed: 0.42,
            wobble: 0.04,
            arc_base: 0.28,
            arc_amp: 0.06,
            track: 0.09,
        },
    };
    let [r, g, b] = style.rgb;
    let code = format!(
        "let band = smoothstep(0.16, 0.02, abs(el - 1.12));\n\
         let spin = t * {speed:.3} + {wobble:.3} * sin(t * 2.2);\n\
         let p = az / tau + spin;\n\
         let delta = p - floor(p);\n\
         let arc_len = {arc_base:.3} + {arc_amp:.3} * sin(t * 2.2);\n\
         let arc = smoothstep(0.0, 0.035, delta) * smoothstep(arc_len, 0.035, delta);\n\
         let head = smoothstep(0.0, 0.030, delta) * smoothstep(0.12, 0.030, delta);\n\
         let col = mix(vec3({r:.3}, {g:.3}, {b:.3}), vec3(1.0, 1.0, 1.0), head * 0.50);\n\
         col * band * ({track:.3} + 1.15 * arc)",
        speed = style.speed,
        wobble = style.wobble,
        arc_base = style.arc_base,
        arc_amp = style.arc_amp,
        track = style.track,
    );
    // Material-style orbiting comet arc with bright leading head and faint guide track.
    LayerSource::Shader(ShaderConfig {
        code,
        params: [0.0; 8],
    })
}

fn build_listening_fx_source() -> LayerSource {
    // Periodic dual sonar rings sweeping downward from north pole every ~1.9s while listening.
    LayerSource::Shader(ShaderConfig {
        code: "let ph1 = t * 0.526 - floor(t * 0.526);\n\
               let ph2_in = t * 0.526 + 0.5;\n\
               let ph2 = ph2_in - floor(ph2_in);\n\
               let ang = (pi * 0.5 - el) / pi;\n\
               let d1 = ang - ph1 * 1.12;\n\
               let d2 = ang - ph2 * 1.12;\n\
               let r1 = exp(-(d1 * d1) / 0.0055) * smoothstep(0.0, 0.08, ph1) * smoothstep(1.05, 0.55, ph1);\n\
               let r2 = exp(-(d2 * d2) / 0.0055) * smoothstep(0.0, 0.08, ph2) * smoothstep(1.05, 0.55, ph2) * 0.55;\n\
               let gain = 0.68 + min(rms * 0.75, 0.60);\n\
               vec3(0.08, 0.92, 0.78) * (r1 + r2) * gain"
            .into(),
        params: [0.0; 8],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::SphereGeometry;
    use crate::signals::SignalSnapshot;
    use crate::sources::shader::{compile_shader, render_shader};
    use std::path::PathBuf;

    #[test]
    fn status_ring_spinner_compiles_and_rotates_for_thinking_working_waiting() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let geom = SphereGeometry::load(&dir, "geodesic-2v-60", 0.0).unwrap();
        let signals = SignalSnapshot::default();
        let mut buf0 = vec![[0.0f32; 4]; geom.led_count];
        let mut buf1 = vec![[0.0f32; 4]; geom.led_count];

        for state in [
            AgentStateKind::Thinking,
            AgentStateKind::Working,
            AgentStateKind::Waiting,
        ] {
            let cue = build_agent_state_cue(
                &SetAgentStateArgs {
                    state,
                    theme: Some(AgentTheme::Agent),
                    palette: None,
                    message: None,
                    progress: None,
                    ttl_ms: None,
                },
                "test",
            );
            let shader_cfg = cue
                .steps
                .iter()
                .find_map(|s| match &s.action {
                    CueAction::UpsertLayer(l) if l.id == "agent.status_ring" => match &l.source {
                        LayerSource::Shader(cfg) => Some(cfg),
                        _ => None,
                    },
                    _ => None,
                })
                .expect("agent.status_ring shader layer present");

            let compiled = compile_shader(&shader_cfg.code).expect("ring shader compiles");
            render_shader(
                &compiled,
                &shader_cfg.params,
                &geom,
                &signals,
                0.0,
                &mut buf0,
            );
            render_shader(
                &compiled,
                &shader_cfg.params,
                &geom,
                &signals,
                0.35,
                &mut buf1,
            );

            let lum = |p: &[f32; 4]| p[0] + p[1] + p[2];
            let (idx0, peak0) = buf0
                .iter()
                .enumerate()
                .max_by(|a, b| lum(a.1).total_cmp(&lum(b.1)))
                .unwrap();
            let (idx1, peak1) = buf1
                .iter()
                .enumerate()
                .max_by(|a, b| lum(a.1).total_cmp(&lum(b.1)))
                .unwrap();

            assert!(lum(peak0) > 0.5, "{state:?} peak0 too dim: {}", lum(peak0));
            assert!(lum(peak1) > 0.5, "{state:?} peak1 too dim: {}", lum(peak1));

            let mut crown_lums: Vec<f32> = geom
                .az_el
                .iter()
                .enumerate()
                .filter(|(_, [_, el])| (*el - 1.12).abs() < 0.14)
                .map(|(i, _)| lum(&buf0[i]))
                .collect();
            crown_lums.sort_by(f32::total_cmp);
            let median_crown = crown_lums[crown_lums.len() / 2];
            assert!(
                lum(peak0) > median_crown * 3.0,
                "{state:?} ring lacks localized spinner contrast: peak={}, median={}",
                lum(peak0),
                median_crown
            );
            assert_ne!(idx0, idx1, "{state:?} spinner did not rotate over time");
        }
    }

    #[test]
    fn listening_fx_pulses_periodically_and_idle_removes_it() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let geom = SphereGeometry::load(&dir, "geodesic-2v-60", 0.0).unwrap();
        let signals = SignalSnapshot::default();
        let mut buf0 = vec![[0.0f32; 4]; geom.led_count];
        let mut buf1 = vec![[0.0f32; 4]; geom.led_count];

        let listen_cue = build_agent_state_cue(
            &SetAgentStateArgs {
                state: AgentStateKind::Listening,
                theme: Some(AgentTheme::Agent),
                palette: None,
                message: None,
                progress: None,
                ttl_ms: None,
            },
            "test",
        );
        let shader_cfg = listen_cue
            .steps
            .iter()
            .find_map(|s| match &s.action {
                CueAction::UpsertLayer(l) if l.id == "agent.listening_fx" => match &l.source {
                    LayerSource::Shader(cfg) => Some(cfg),
                    _ => None,
                },
                _ => None,
            })
            .expect("agent.listening_fx layer present");

        let compiled = compile_shader(&shader_cfg.code).expect("listening fx shader compiles");
        render_shader(
            &compiled,
            &shader_cfg.params,
            &geom,
            &signals,
            0.25,
            &mut buf0,
        );
        render_shader(
            &compiled,
            &shader_cfg.params,
            &geom,
            &signals,
            1.15,
            &mut buf1,
        );
        let lum = |p: &[f32; 4]| p[0] + p[1] + p[2];
        let sum0: f32 = buf0.iter().map(lum).sum();
        let sum1: f32 = buf1.iter().map(lum).sum();
        assert!(sum0 > 5.0 && sum1 > 5.0);
        let diff: f32 = buf0
            .iter()
            .zip(buf1.iter())
            .map(|(a, b)| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs())
            .sum();
        assert!(diff > 5.0, "listening sonar did not animate: diff={diff}");

        let idle_cue = build_agent_state_cue(
            &SetAgentStateArgs {
                state: AgentStateKind::Idle,
                theme: Some(AgentTheme::Agent),
                palette: None,
                message: None,
                progress: None,
                ttl_ms: None,
            },
            "test",
        );
        assert!(idle_cue.steps.iter().any(|s| matches!(
            &s.action,
            CueAction::RemoveLayer { id, .. } if id == "agent.listening_fx"
        )));
    }

    #[test]
    fn agent_states_assign_behaviors_and_success_celebration_fx() {
        let cue_behavior = |state: AgentStateKind| {
            let cue = build_agent_state_cue(
                &SetAgentStateArgs {
                    state,
                    theme: Some(AgentTheme::Agent),
                    palette: None,
                    message: None,
                    progress: None,
                    ttl_ms: None,
                },
                "test",
            );
            let beh = cue
                .steps
                .iter()
                .find_map(|s| match &s.action {
                    CueAction::UpsertLayer(l) if l.id == "agent.base" => match &l.source {
                        LayerSource::Avatar(cfg) => Some(cfg.behavior),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap();
            (beh, cue)
        };

        assert_eq!(
            cue_behavior(AgentStateKind::Thinking).0,
            AvatarBehavior::ThinkTilt
        );
        assert_eq!(
            cue_behavior(AgentStateKind::Error).0,
            AvatarBehavior::GlitchJump
        );
        let (ok_beh, ok_cue) = cue_behavior(AgentStateKind::Success);
        assert_eq!(ok_beh, AvatarBehavior::VictoryOrbit);
        assert!(ok_cue
            .steps
            .iter()
            .any(|s| { s.at_ms >= 1300 && matches!(&s.action, CueAction::TriggerFx { .. }) }));
    }
}
