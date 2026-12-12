//! Semantic Agent Facade (L4): translates AI operational states, emotions, gaze,
//! notifications, and spontaneous creations into layered scenes and cues.

use serde::{Deserialize, Serialize};

use crate::scene::cue::{CueAction, CueSpec, CueStep};
use crate::scene::layer::{
    BlendMode, DisconnectPolicy, EnvelopeSpec, LayerUpsert, LeaseSpec, SignalBinding,
};
use crate::sources::avatar::{AvatarConfig, AvatarEmotion, AvatarPalette};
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
                    (AvatarEmotion::Attentive, AvatarPalette::Mint, 0.55, 4.0)
                }
                AgentStateKind::Thinking => {
                    (AvatarEmotion::Curious, AvatarPalette::Violet, 0.70, 8.0)
                }
                AgentStateKind::Working => {
                    (AvatarEmotion::Attentive, AvatarPalette::Cobalt, 0.65, -2.0)
                }
                AgentStateKind::Speaking => {
                    (AvatarEmotion::Happy, AvatarPalette::Cobalt, 0.75, 2.0)
                }
                AgentStateKind::Waiting => (
                    AvatarEmotion::ExpectantOrProud(),
                    AvatarPalette::Amber,
                    0.45,
                    3.0,
                ),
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

            let avatar_cfg = AvatarConfig {
                emotion,
                palette,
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
                let status_source = if let Some(prog) = args.progress {
                    let ring_col = match args.state {
                        AgentStateKind::Thinking => "#a855f7",
                        AgentStateKind::Working => "#38bdf8",
                        _ => "#f59e0b",
                    };
                    LayerSource::Canvas(CanvasConfig {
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
                    })
                } else {
                    let (r, g, b) = match args.state {
                        AgentStateKind::Thinking => (0.42, 0.14, 1.0),
                        AgentStateKind::Working => (0.04, 0.58, 1.0),
                        _ => (1.0, 0.48, 0.03),
                    };
                    LayerSource::Shader(ShaderConfig {
                        code: format!(
                            "let band = smoothstep(0.16, 0.0, abs(el - 1.12));\n\
                             let wave = 0.42 + 0.58 * (0.5 + 0.5 * sin(az * 2.0 - t * 3.8));\n\
                             vec3({r:.3}, {g:.3}, {b:.3}) * band * wave"
                        ),
                        params: [0.0; 8],
                    })
                };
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

            // Trigger celebratory / alert pulse on transitions
            match args.state {
                AgentStateKind::Success => steps.push(CueStep {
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
                }),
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
                AgentStateKind::Listening => steps.push(CueStep {
                    at_ms: 0,
                    action: CueAction::TriggerFx {
                        layer_id: "fx".into(),
                        z: 400,
                        pulse: FxPulseSpec {
                            kind: FxKind::Ring,
                            yaw_deg: 0.0,
                            pitch_deg: 90.0,
                            color: "#2dd4bf".into(),
                            amplitude: 0.9,
                            speed: 1.2,
                            duration_ms: 700,
                            sigma_deg: 15.0,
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

trait ExpectantHelper {
    #[allow(non_snake_case)]
    fn ExpectantOrProud() -> AvatarEmotion;
}

impl ExpectantHelper for AvatarEmotion {
    fn ExpectantOrProud() -> AvatarEmotion {
        AvatarEmotion::Curious
    }
}
