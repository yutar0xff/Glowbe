//! Procedural spherical AI agent avatar renderer.
//!
//! Features:
//! - 16 continuous parametric emotions with asymmetric eye poses & head attitudes
//! - 2nd-order damped spring physics (natural overshoot & Disney eye-lead / head-follow)
//! - Autonomous life: phase-continuous breathing, randomized natural blinking, idle micro-gaze
//! - Resolution-adaptive SDF rendering with guaranteed crescent stroke visibility on sparse LED spheres
//! - Voice / viseme pill mouth synchronized via SignalBus or direct commands

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::color::{lerp_rgb, parse_hex_linear, srgb_rgb_to_linear};
use crate::geometry::{cross3, dot3, normalize3, SphereGeometry};
use crate::signals::SignalSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AvatarEmotion {
    #[default]
    Neutral,
    Attentive,
    Surprised,
    Excited,
    Happy,
    Laughing,
    Angry,
    Sad,
    Scared,
    Suspicious,
    Confused,
    Curious,
    Proud,
    Shy,
    Unimpressed,
    Sleepy,
}

impl AvatarEmotion {
    pub const ALL: [Self; 16] = [
        Self::Neutral,
        Self::Attentive,
        Self::Surprised,
        Self::Excited,
        Self::Happy,
        Self::Laughing,
        Self::Angry,
        Self::Sad,
        Self::Scared,
        Self::Suspicious,
        Self::Confused,
        Self::Curious,
        Self::Proud,
        Self::Shy,
        Self::Unimpressed,
        Self::Sleepy,
    ];

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "neutral" => Some(Self::Neutral),
            "attentive" | "alert" => Some(Self::Attentive),
            "surprised" | "shocked" => Some(Self::Surprised),
            "excited" | "joy" => Some(Self::Excited),
            "happy" | "smile" => Some(Self::Happy),
            "laughing" | "laugh" => Some(Self::Laughing),
            "angry" | "mad" => Some(Self::Angry),
            "sad" => Some(Self::Sad),
            "scared" | "fear" => Some(Self::Scared),
            "suspicious" | "skeptical" => Some(Self::Suspicious),
            "confused" => Some(Self::Confused),
            "curious" => Some(Self::Curious),
            "proud" | "smug" => Some(Self::Proud),
            "shy" | "bashful" => Some(Self::Shy),
            "unimpressed" | "bored" | "deadpan" => Some(Self::Unimpressed),
            "sleepy" | "tired" | "drowsy" => Some(Self::Sleepy),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Attentive => "attentive",
            Self::Surprised => "surprised",
            Self::Excited => "excited",
            Self::Happy => "happy",
            Self::Laughing => "laughing",
            Self::Angry => "angry",
            Self::Sad => "sad",
            Self::Scared => "scared",
            Self::Suspicious => "suspicious",
            Self::Confused => "confused",
            Self::Curious => "curious",
            Self::Proud => "proud",
            Self::Shy => "shy",
            Self::Unimpressed => "unimpressed",
            Self::Sleepy => "sleepy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AvatarPalette {
    #[default]
    Cobalt,
    Obsidian,
    Ember,
    Mint,
    Violet,
    Amber,
    Coral,
    Void,
    Mono,
    Neon,
}

impl AvatarPalette {
    pub const ALL: [Self; 10] = [
        Self::Cobalt,
        Self::Obsidian,
        Self::Ember,
        Self::Mint,
        Self::Violet,
        Self::Amber,
        Self::Coral,
        Self::Void,
        Self::Mono,
        Self::Neon,
    ];

    pub fn is_no_bg(self) -> bool {
        matches!(self, Self::Void | Self::Mono | Self::Neon)
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "cobalt" => Some(Self::Cobalt),
            "obsidian" => Some(Self::Obsidian),
            "ember" => Some(Self::Ember),
            "mint" => Some(Self::Mint),
            "violet" => Some(Self::Violet),
            "amber" => Some(Self::Amber),
            "coral" => Some(Self::Coral),
            "void" | "nobg" | "black" => Some(Self::Void),
            "mono" | "white" => Some(Self::Mono),
            "neon" => Some(Self::Neon),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cobalt => "cobalt",
            Self::Obsidian => "obsidian",
            Self::Ember => "ember",
            Self::Mint => "mint",
            Self::Violet => "violet",
            Self::Amber => "amber",
            Self::Coral => "coral",
            Self::Void => "void",
            Self::Mono => "mono",
            Self::Neon => "neon",
        }
    }

    /// Returns `(body_linear, eye_linear, aura_linear, cheek_linear)`
    pub fn colors(self) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
        match self {
            Self::Cobalt => (
                srgb_rgb_to_linear([8, 22, 58]),
                srgb_rgb_to_linear([210, 238, 255]),
                srgb_rgb_to_linear([36, 128, 255]),
                srgb_rgb_to_linear([255, 92, 138]),
            ),
            Self::Obsidian => (
                srgb_rgb_to_linear([10, 12, 18]),
                srgb_rgb_to_linear([236, 244, 255]),
                srgb_rgb_to_linear([80, 165, 255]),
                srgb_rgb_to_linear([255, 102, 148]),
            ),
            Self::Ember => (
                srgb_rgb_to_linear([46, 10, 14]),
                srgb_rgb_to_linear([255, 232, 210]),
                srgb_rgb_to_linear([255, 86, 48]),
                srgb_rgb_to_linear([255, 130, 80]),
            ),
            Self::Mint => (
                srgb_rgb_to_linear([6, 36, 34]),
                srgb_rgb_to_linear([215, 255, 245]),
                srgb_rgb_to_linear([32, 225, 175]),
                srgb_rgb_to_linear([255, 118, 152]),
            ),
            Self::Violet => (
                srgb_rgb_to_linear([26, 12, 56]),
                srgb_rgb_to_linear([242, 226, 255]),
                srgb_rgb_to_linear([176, 82, 255]),
                srgb_rgb_to_linear([255, 105, 168]),
            ),
            Self::Amber => (
                srgb_rgb_to_linear([44, 24, 4]),
                srgb_rgb_to_linear([255, 244, 212]),
                srgb_rgb_to_linear([255, 178, 32]),
                srgb_rgb_to_linear([255, 108, 72]),
            ),
            Self::Coral => (
                srgb_rgb_to_linear([48, 16, 26]),
                srgb_rgb_to_linear([255, 236, 242]),
                srgb_rgb_to_linear([255, 92, 128]),
                srgb_rgb_to_linear([255, 136, 162]),
            ),
            Self::Void => (
                [0.0, 0.0, 0.0],
                srgb_rgb_to_linear([185, 248, 255]),
                srgb_rgb_to_linear([0, 210, 255]),
                srgb_rgb_to_linear([255, 80, 140]),
            ),
            Self::Mono => (
                [0.0, 0.0, 0.0],
                srgb_rgb_to_linear([255, 255, 255]),
                srgb_rgb_to_linear([165, 195, 230]),
                srgb_rgb_to_linear([255, 95, 135]),
            ),
            Self::Neon => (
                [0.0, 0.0, 0.0],
                srgb_rgb_to_linear([115, 255, 220]),
                srgb_rgb_to_linear([255, 48, 196]),
                srgb_rgb_to_linear([255, 70, 130]),
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvatarConfig {
    #[serde(default)]
    pub emotion: AvatarEmotion,
    #[serde(default)]
    pub palette: AvatarPalette,
    #[serde(default)]
    pub body_color: Option<String>,
    #[serde(default)]
    pub eye_color: Option<String>,
    #[serde(default)]
    pub aura_color: Option<String>,
    #[serde(default = "default_face_pitch")]
    pub face_pitch_deg: f32,
    #[serde(default = "default_face_radius")]
    pub face_radius_deg: f32,
    #[serde(default)]
    pub look_yaw_deg: f32,
    #[serde(default)]
    pub look_pitch_deg: f32,
    #[serde(default = "default_true")]
    pub breathing: bool,
    #[serde(default = "default_true")]
    pub auto_blink: bool,
    #[serde(default = "default_true")]
    pub auto_gaze: bool,
    /// Spontaneous curiosity saccades & micro-expressions during idle
    #[serde(default = "default_true")]
    pub living_idle: bool,
    #[serde(default)]
    pub viseme_open: f32,
    #[serde(default = "default_viseme_width")]
    pub viseme_width: f32,
    #[serde(default)]
    pub aura_intensity: f32,
    /// Optional explicit left/right eye height scale override (for direct rigging)
    #[serde(default)]
    pub left_eye_scale: Option<[f32; 2]>,
    #[serde(default)]
    pub right_eye_scale: Option<[f32; 2]>,
    /// If true, renders transparent background around face features so it can overlay a Shader
    #[serde(default)]
    pub transparent_body: bool,
}

fn default_face_pitch() -> f32 {
    26.0
}

fn default_face_radius() -> f32 {
    68.0
}

fn default_true() -> bool {
    true
}

fn default_viseme_width() -> f32 {
    0.65
}

impl Default for AvatarConfig {
    fn default() -> Self {
        Self {
            emotion: AvatarEmotion::Neutral,
            palette: AvatarPalette::Cobalt,
            body_color: None,
            eye_color: None,
            aura_color: None,
            face_pitch_deg: default_face_pitch(),
            face_radius_deg: default_face_radius(),
            look_yaw_deg: 0.0,
            look_pitch_deg: 0.0,
            breathing: true,
            auto_blink: true,
            auto_gaze: true,
            living_idle: true,
            viseme_open: 0.0,
            viseme_width: default_viseme_width(),
            aura_intensity: 0.25,
            left_eye_scale: None,
            right_eye_scale: None,
            transparent_body: false,
        }
    }
}

/// Parametric eye shape in normalized face plane `[-1, 1]^2`.
#[derive(Debug, Clone, Copy)]
struct EyeParams {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    roundness: f32,
    /// Upper lid cut amount (0 = open, 1 = fully closed)
    upper_lid: f32,
    /// Upper lid tilt in radians (+ = inward angry `\ /`, - = outward sad `/ \`)
    upper_slant: f32,
    /// Lower lid push upward (0 = open, 1 = high cheek squint)
    lower_lid: f32,
    /// Crescent arc mode blend (0 = squircle eye, 1 = crisp crescent arc `^` or `u`)
    arc_blend: f32,
    /// Arc curvature (+1 = happy `^`, -1 = sleepy `u`, 0 = flat `-`)
    arc_curve: f32,
    /// Eye overall rotation (rad)
    tilt: f32,
    /// Brightness multiplier
    glow: f32,
    /// Optional dark pupil cutout radius scale (`0.0` = no cutout, `>0` = hollow/shocked pupil)
    pupil_scale: f32,
}

impl EyeParams {
    fn base(x: f32) -> Self {
        Self {
            x,
            y: 0.10,
            w: 0.21,
            h: 0.27,
            roundness: 0.62,
            upper_lid: 0.0,
            upper_slant: 0.0,
            lower_lid: 0.0,
            arc_blend: 0.0,
            arc_curve: 0.0,
            tilt: 0.0,
            glow: 1.0,
            pupil_scale: 0.0,
        }
    }

    fn mirror_right(mut self) -> Self {
        self.x = -self.x;
        self.upper_slant = -self.upper_slant;
        self.tilt = -self.tilt;
        self
    }

    fn lerp(a: Self, b: Self, t: f32) -> Self {
        let l = |u: f32, v: f32| u + (v - u) * t;
        Self {
            x: l(a.x, b.x),
            y: l(a.y, b.y),
            w: l(a.w, b.w),
            h: l(a.h, b.h),
            roundness: l(a.roundness, b.roundness),
            upper_lid: l(a.upper_lid, b.upper_lid),
            upper_slant: l(a.upper_slant, b.upper_slant),
            lower_lid: l(a.lower_lid, b.lower_lid),
            arc_blend: l(a.arc_blend, b.arc_blend),
            arc_curve: l(a.arc_curve, b.arc_curve),
            tilt: l(a.tilt, b.tilt),
            glow: l(a.glow, b.glow),
            pupil_scale: l(a.pupil_scale, b.pupil_scale),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct FacePose {
    left: EyeParams,
    right: EyeParams,
    head_yaw_deg: f32,
    head_pitch_deg: f32,
    head_roll_deg: f32,
    cheek_glow: f32,
    tremor_amp: f32,
    bounce_amp: f32,
    breath_period: f32,
    spring_omega: f32,
    spring_zeta: f32,
    /// Optional tint shift toward warm/alert hue (0..1)
    emotion_warmth: f32,
    /// Resting mouth curve: >0 smile, <0 frown, 0 flat bar (only when idle mouth active)
    mouth_curve: f32,
    mouth_open: f32,
    mouth_width: f32,
    /// Accent weights (0..1) smoothly morphed across emotions
    tear_weight: f32,
    sparkle_weight: f32,
    anger_weight: f32,
    sweat_weight: f32,
    blush_hatch_weight: f32,
    sleep_z_weight: f32,
    question_weight: f32,
}

fn pose_for_emotion(emotion: AvatarEmotion) -> FacePose {
    let std_l = EyeParams::base(-0.40);
    let std_r = EyeParams::base(0.40);
    let base = FacePose {
        left: std_l,
        right: std_r,
        head_yaw_deg: 0.0,
        head_pitch_deg: 0.0,
        head_roll_deg: 0.0,
        cheek_glow: 0.0,
        tremor_amp: 0.0,
        bounce_amp: 0.0,
        breath_period: 4.2,
        spring_omega: 14.0,
        spring_zeta: 0.78,
        emotion_warmth: 0.0,
        mouth_curve: 0.0,
        mouth_open: 0.0,
        mouth_width: 0.24,
        tear_weight: 0.0,
        sparkle_weight: 0.0,
        anger_weight: 0.0,
        sweat_weight: 0.0,
        blush_hatch_weight: 0.0,
        sleep_z_weight: 0.0,
        question_weight: 0.0,
    };

    match emotion {
        AvatarEmotion::Neutral => base,
        AvatarEmotion::Attentive => FacePose {
            left: EyeParams {
                w: 0.22,
                h: 0.31,
                roundness: 0.74,
                glow: 1.12,
                ..std_l
            },
            right: EyeParams {
                w: 0.22,
                h: 0.31,
                roundness: 0.74,
                glow: 1.12,
                ..std_r
            },
            head_pitch_deg: 4.0,
            spring_omega: 18.0,
            spring_zeta: 0.72,
            ..base
        },
        AvatarEmotion::Surprised => FacePose {
            left: EyeParams {
                x: -0.41,
                y: 0.14,
                w: 0.25,
                h: 0.35,
                roundness: 0.96,
                glow: 1.22,
                pupil_scale: 0.30,
                ..std_l
            },
            right: EyeParams {
                x: 0.41,
                y: 0.14,
                w: 0.25,
                h: 0.35,
                roundness: 0.96,
                glow: 1.22,
                pupil_scale: 0.30,
                ..std_r
            },
            head_pitch_deg: 7.0,
            mouth_open: 0.48,
            mouth_width: 0.16,
            spring_omega: 23.0,
            spring_zeta: 0.55,
            ..base
        },
        AvatarEmotion::Excited => FacePose {
            left: EyeParams {
                y: 0.15,
                w: 0.24,
                h: 0.33,
                roundness: 0.85,
                lower_lid: 0.28,
                glow: 1.25,
                ..std_l
            },
            right: EyeParams {
                y: 0.15,
                w: 0.24,
                h: 0.33,
                roundness: 0.85,
                lower_lid: 0.28,
                glow: 1.25,
                ..std_r
            },
            cheek_glow: 0.65,
            bounce_amp: 0.045,
            breath_period: 2.5,
            mouth_curve: 0.85,
            mouth_open: 0.32,
            mouth_width: 0.30,
            sparkle_weight: 1.0,
            spring_omega: 20.0,
            spring_zeta: 0.58,
            ..base
        },
        AvatarEmotion::Happy => FacePose {
            left: EyeParams {
                y: 0.13,
                w: 0.26,
                h: 0.23,
                arc_blend: 1.0,
                arc_curve: 1.05,
                glow: 1.18,
                ..std_l
            },
            right: EyeParams {
                y: 0.13,
                w: 0.26,
                h: 0.23,
                arc_blend: 1.0,
                arc_curve: 1.05,
                glow: 1.18,
                ..std_r
            },
            cheek_glow: 0.78,
            bounce_amp: 0.018,
            mouth_curve: 0.75,
            mouth_width: 0.26,
            spring_omega: 15.0,
            spring_zeta: 0.70,
            ..base
        },
        AvatarEmotion::Laughing => FacePose {
            left: EyeParams {
                y: 0.17,
                w: 0.27,
                h: 0.27,
                arc_blend: 1.0,
                arc_curve: 1.30,
                glow: 1.28,
                ..std_l
            },
            right: EyeParams {
                y: 0.17,
                w: 0.27,
                h: 0.27,
                arc_blend: 1.0,
                arc_curve: 1.30,
                glow: 1.28,
                ..std_r
            },
            cheek_glow: 0.95,
            bounce_amp: 0.060,
            head_roll_deg: -5.0,
            breath_period: 2.1,
            mouth_curve: 0.90,
            mouth_open: 0.62,
            mouth_width: 0.34,
            spring_omega: 19.0,
            spring_zeta: 0.56,
            ..base
        },
        AvatarEmotion::Angry => {
            let l = EyeParams {
                x: -0.39,
                y: 0.08,
                w: 0.23,
                h: 0.25,
                roundness: 0.32,
                upper_lid: 0.45,
                upper_slant: 0.54, // inward downward `\ /`
                lower_lid: 0.20,
                glow: 1.22,
                ..std_l
            };
            FacePose {
                left: l,
                right: l.mirror_right(),
                head_pitch_deg: -7.0,
                tremor_amp: 0.018,
                breath_period: 2.6,
                spring_omega: 20.0,
                spring_zeta: 0.70,
                emotion_warmth: 0.68,
                mouth_curve: -0.70,
                mouth_width: 0.24,
                anger_weight: 1.0,
                ..base
            }
        }
        AvatarEmotion::Sad => {
            let l = EyeParams {
                x: -0.41,
                y: 0.03,
                w: 0.22,
                h: 0.24,
                roundness: 0.80,
                upper_lid: 0.38,
                upper_slant: -0.48, // outward droop `/ \`
                lower_lid: 0.10,
                glow: 0.78,
                ..std_l
            };
            FacePose {
                left: l,
                right: l.mirror_right(),
                head_pitch_deg: -11.0,
                breath_period: 5.5,
                spring_omega: 9.0,
                spring_zeta: 0.92,
                mouth_curve: -0.68,
                mouth_width: 0.20,
                tear_weight: 1.0,
                ..base
            }
        }
        AvatarEmotion::Scared => {
            let l = EyeParams {
                x: -0.42,
                y: 0.13,
                w: 0.21,
                h: 0.31,
                roundness: 0.92,
                upper_lid: 0.16,
                upper_slant: -0.38,
                lower_lid: 0.16,
                glow: 1.08,
                pupil_scale: 0.28,
                ..std_l
            };
            FacePose {
                left: l,
                right: l.mirror_right(),
                head_pitch_deg: -5.0,
                tremor_amp: 0.025,
                breath_period: 1.9,
                spring_omega: 24.0,
                spring_zeta: 0.65,
                mouth_curve: -0.50,
                mouth_open: 0.26,
                mouth_width: 0.22,
                sweat_weight: 1.0,
                ..base
            }
        }
        AvatarEmotion::Suspicious => FacePose {
            left: EyeParams {
                y: 0.10,
                w: 0.24,
                h: 0.20,
                roundness: 0.34,
                upper_lid: 0.60,
                lower_lid: 0.24,
                upper_slant: 0.12,
                ..std_l
            },
            right: EyeParams {
                y: 0.14,
                w: 0.22,
                h: 0.27,
                roundness: 0.58,
                upper_lid: 0.24,
                upper_slant: -0.08,
                ..std_r
            },
            head_yaw_deg: 10.0,
            head_roll_deg: -5.0,
            mouth_curve: -0.10,
            mouth_width: 0.22,
            spring_omega: 12.0,
            spring_zeta: 0.85,
            ..base
        },
        AvatarEmotion::Confused => FacePose {
            left: EyeParams {
                y: 0.15,
                w: 0.24,
                h: 0.30,
                roundness: 0.85,
                ..std_l
            },
            right: EyeParams {
                y: 0.05,
                w: 0.20,
                h: 0.20,
                roundness: 0.42,
                upper_lid: 0.48,
                upper_slant: 0.26,
                ..std_r
            },
            head_roll_deg: 14.0,
            head_yaw_deg: -7.0,
            mouth_open: 0.18,
            mouth_width: 0.14,
            question_weight: 1.0,
            spring_omega: 13.0,
            spring_zeta: 0.72,
            ..base
        },
        AvatarEmotion::Curious => FacePose {
            left: EyeParams {
                x: -0.39,
                y: 0.15,
                w: 0.24,
                h: 0.31,
                roundness: 0.84,
                glow: 1.15,
                ..std_l
            },
            right: EyeParams {
                x: 0.40,
                y: 0.09,
                w: 0.19,
                h: 0.24,
                roundness: 0.76,
                ..std_r
            },
            head_roll_deg: -12.0,
            head_pitch_deg: 5.0,
            mouth_open: 0.16,
            mouth_width: 0.14,
            spring_omega: 15.0,
            spring_zeta: 0.70,
            ..base
        },
        AvatarEmotion::Proud => FacePose {
            left: EyeParams {
                y: 0.13,
                w: 0.25,
                h: 0.22,
                roundness: 0.60,
                upper_lid: 0.35,
                lower_lid: 0.22,
                arc_blend: 0.42,
                arc_curve: 0.78,
                glow: 1.15,
                ..std_l
            },
            right: EyeParams {
                y: 0.13,
                w: 0.25,
                h: 0.22,
                roundness: 0.60,
                upper_lid: 0.35,
                lower_lid: 0.22,
                arc_blend: 0.42,
                arc_curve: 0.78,
                glow: 1.15,
                ..std_r
            },
            head_pitch_deg: 9.0,
            cheek_glow: 0.30,
            mouth_curve: 0.55,
            mouth_width: 0.24,
            spring_omega: 11.0,
            spring_zeta: 0.84,
            ..base
        },
        AvatarEmotion::Shy => {
            let mut l = EyeParams {
                x: -0.41,
                y: 0.05,
                w: 0.20,
                h: 0.24,
                roundness: 0.85,
                upper_lid: 0.22,
                upper_slant: -0.25,
                lower_lid: 0.15,
                glow: 0.92,
                ..std_l
            };
            let r = l.mirror_right();
            l.x = -0.41;
            FacePose {
                left: l,
                right: r,
                head_yaw_deg: 10.0,
                head_pitch_deg: -7.0,
                head_roll_deg: 6.0,
                cheek_glow: 0.95,
                mouth_curve: 0.32,
                mouth_width: 0.15,
                blush_hatch_weight: 1.0,
                spring_omega: 10.0,
                spring_zeta: 0.88,
                ..base
            }
        }
        AvatarEmotion::Unimpressed => FacePose {
            left: EyeParams {
                y: 0.08,
                w: 0.24,
                h: 0.21,
                roundness: 0.32,
                upper_lid: 0.60,
                lower_lid: 0.12,
                glow: 0.86,
                ..std_l
            },
            right: EyeParams {
                y: 0.08,
                w: 0.24,
                h: 0.21,
                roundness: 0.32,
                upper_lid: 0.60,
                lower_lid: 0.12,
                glow: 0.86,
                ..std_r
            },
            head_pitch_deg: -2.0,
            mouth_curve: -0.05,
            mouth_width: 0.26,
            spring_omega: 10.0,
            spring_zeta: 0.95,
            ..base
        },
        AvatarEmotion::Sleepy => FacePose {
            left: EyeParams {
                y: 0.04,
                w: 0.25,
                h: 0.20,
                arc_blend: 0.92,
                arc_curve: -0.90, // drooping `u`
                upper_lid: 0.65,
                glow: 0.68,
                ..std_l
            },
            right: EyeParams {
                y: 0.04,
                w: 0.25,
                h: 0.20,
                arc_blend: 0.92,
                arc_curve: -0.90,
                upper_lid: 0.65,
                glow: 0.68,
                ..std_r
            },
            head_pitch_deg: -9.0,
            breath_period: 6.0,
            mouth_open: 0.22,
            mouth_width: 0.13,
            sleep_z_weight: 1.0,
            spring_omega: 7.0,
            spring_zeta: 0.95,
            ..base
        },
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Spring1 {
    val: f32,
    vel: f32,
}

impl Spring1 {
    fn new(v: f32) -> Self {
        Self { val: v, vel: 0.0 }
    }

    fn step(&mut self, target: f32, omega: f32, zeta: f32, dt: f32) {
        let dt = dt.clamp(0.0, 0.04);
        // Semi-implicit Euler 2nd-order damped spring
        let accel = omega * omega * (target - self.val) - 2.0 * zeta * omega * self.vel;
        self.vel += accel * dt;
        self.val += self.vel * dt;
    }
}

#[derive(Debug, Clone)]
pub struct AvatarState {
    initialized: bool,
    emotion_blend: f32,
    from_emotion: AvatarEmotion,
    to_emotion: AvatarEmotion,
    transition_elapsed: f32,
    transition_dur: f32,
    // Eye-lead gaze & head-follow springs
    gaze_x: Spring1,
    gaze_y: Spring1,
    head_yaw: Spring1,
    head_pitch: Spring1,
    head_roll: Spring1,
    viseme_open: Spring1,
    viseme_width: Spring1,
    aura: Spring1,
    cheek: Spring1,
    // Autonomous blink & idle gaze
    blink_timer: f32,
    blink_phase: f32, // < 0 means idle, 0..1 means active blink
    double_blink_queued: bool,
    idle_gaze_timer: f32,
    idle_gaze_target: [f32; 2],
    idle_roll_target: f32,
    micro_timer: f32,
    micro_active_left: f32,
    micro_emotion: Option<AvatarEmotion>,
    breath_phase: f32,
    rng_state: u64,
}

impl Default for AvatarState {
    fn default() -> Self {
        Self {
            initialized: false,
            emotion_blend: 1.0,
            from_emotion: AvatarEmotion::Neutral,
            to_emotion: AvatarEmotion::Neutral,
            transition_elapsed: 0.0,
            transition_dur: 0.28,
            gaze_x: Spring1::new(0.0),
            gaze_y: Spring1::new(0.0),
            head_yaw: Spring1::new(0.0),
            head_pitch: Spring1::new(0.0),
            head_roll: Spring1::new(0.0),
            viseme_open: Spring1::new(0.0),
            viseme_width: Spring1::new(0.65),
            aura: Spring1::new(0.25),
            cheek: Spring1::new(0.0),
            blink_timer: 2.8,
            blink_phase: -1.0,
            double_blink_queued: false,
            idle_gaze_timer: 2.0,
            idle_gaze_target: [0.0, 0.0],
            idle_roll_target: 0.0,
            micro_timer: 9.0,
            micro_active_left: 0.0,
            micro_emotion: None,
            breath_phase: 0.0,
            rng_state: 0x9e37_79b9_7f4a_7c15,
        }
    }
}

impl AvatarState {
    pub fn trigger_blink(&mut self) {
        if self.blink_phase < 0.0 {
            self.blink_phase = 0.0;
        }
    }

    fn next_rand01(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn step(&mut self, cfg: &AvatarConfig, signals: &SignalSnapshot, dt: f32) -> FacePose {
        let explicit_gaze = cfg.look_yaw_deg.abs() > 0.5 || cfg.look_pitch_deg.abs() > 0.5;
        let can_live = cfg.living_idle
            && cfg.auto_gaze
            && !explicit_gaze
            && cfg.emotion != AvatarEmotion::Sleepy;

        // Autonomous micro-expressions during quiet idle states
        if can_live
            && matches!(
                cfg.emotion,
                AvatarEmotion::Neutral | AvatarEmotion::Attentive | AvatarEmotion::Happy
            )
        {
            if self.micro_active_left > 0.0 {
                self.micro_active_left -= dt;
                if self.micro_active_left <= 0.0 {
                    self.micro_emotion = None;
                }
            } else {
                self.micro_timer -= dt;
                if self.micro_timer <= 0.0 {
                    self.micro_timer = 11.0 + self.next_rand01() * 15.0;
                    self.micro_active_left = 2.6 + self.next_rand01() * 2.0;
                    let pick = self.next_rand01();
                    self.micro_emotion = Some(if pick < 0.35 {
                        AvatarEmotion::Curious
                    } else if pick < 0.65 {
                        AvatarEmotion::Happy
                    } else if pick < 0.85 {
                        AvatarEmotion::Attentive
                    } else {
                        AvatarEmotion::Shy
                    });
                }
            }
        } else {
            self.micro_active_left = 0.0;
            self.micro_emotion = None;
        }

        let desired_emotion = self.micro_emotion.unwrap_or(cfg.emotion);
        if !self.initialized {
            self.from_emotion = desired_emotion;
            self.to_emotion = desired_emotion;
            self.emotion_blend = 1.0;
            self.initialized = true;
        } else if desired_emotion != self.to_emotion {
            self.from_emotion = self.current_emotion_approx();
            self.to_emotion = desired_emotion;
            self.transition_elapsed = 0.0;
            self.emotion_blend = 0.0;
        }

        if self.emotion_blend < 1.0 {
            self.transition_elapsed += dt;
            let u = (self.transition_elapsed / self.transition_dur.max(0.05)).clamp(0.0, 1.0);
            // Smooth cubic with tiny spring feel
            self.emotion_blend = u * u * (3.0 - 2.0 * u);
        }

        let from_pose = pose_for_emotion(self.from_emotion);
        let to_pose = pose_for_emotion(self.to_emotion);
        let t = self.emotion_blend;
        let l = |a: f32, b: f32| a + (b - a) * t;
        let pose = FacePose {
            left: EyeParams::lerp(from_pose.left, to_pose.left, t),
            right: EyeParams::lerp(from_pose.right, to_pose.right, t),
            head_yaw_deg: l(from_pose.head_yaw_deg, to_pose.head_yaw_deg),
            head_pitch_deg: l(from_pose.head_pitch_deg, to_pose.head_pitch_deg),
            head_roll_deg: l(from_pose.head_roll_deg, to_pose.head_roll_deg),
            cheek_glow: l(from_pose.cheek_glow, to_pose.cheek_glow),
            tremor_amp: l(from_pose.tremor_amp, to_pose.tremor_amp),
            bounce_amp: l(from_pose.bounce_amp, to_pose.bounce_amp),
            breath_period: l(from_pose.breath_period, to_pose.breath_period),
            spring_omega: to_pose.spring_omega,
            spring_zeta: to_pose.spring_zeta,
            emotion_warmth: l(from_pose.emotion_warmth, to_pose.emotion_warmth),
            mouth_curve: l(from_pose.mouth_curve, to_pose.mouth_curve),
            mouth_open: l(from_pose.mouth_open, to_pose.mouth_open),
            mouth_width: l(from_pose.mouth_width, to_pose.mouth_width),
            tear_weight: l(from_pose.tear_weight, to_pose.tear_weight),
            sparkle_weight: l(from_pose.sparkle_weight, to_pose.sparkle_weight),
            anger_weight: l(from_pose.anger_weight, to_pose.anger_weight),
            sweat_weight: l(from_pose.sweat_weight, to_pose.sweat_weight),
            blush_hatch_weight: l(from_pose.blush_hatch_weight, to_pose.blush_hatch_weight),
            sleep_z_weight: l(from_pose.sleep_z_weight, to_pose.sleep_z_weight),
            question_weight: l(from_pose.question_weight, to_pose.question_weight),
        };

        // Breathing
        if cfg.breathing && pose.breath_period > 0.1 {
            self.breath_phase = (self.breath_phase + dt * TAU / pose.breath_period).rem_euclid(TAU);
        }

        // Autonomous blink
        if cfg.auto_blink {
            if self.blink_phase >= 0.0 {
                self.blink_phase += dt / 0.15;
                if self.blink_phase >= 1.0 {
                    if self.double_blink_queued {
                        self.double_blink_queued = false;
                        self.blink_phase = 0.0;
                    } else {
                        self.blink_phase = -1.0;
                        self.blink_timer = 2.4 + self.next_rand01() * 3.8;
                    }
                }
            } else {
                self.blink_timer -= dt;
                if self.blink_timer <= 0.0 {
                    self.blink_phase = 0.0;
                    self.double_blink_queued = self.next_rand01() < 0.18;
                }
            }
        } else if self.blink_phase >= 0.0 {
            self.blink_phase += dt / 0.15;
            if self.blink_phase >= 1.0 {
                self.blink_phase = -1.0;
            }
        }

        // Autonomous idle gaze ("look around") when user/agent isn't explicitly looking somewhere
        let (target_yaw, target_pitch) = if explicit_gaze || !cfg.auto_gaze {
            self.idle_roll_target = 0.0;
            (
                cfg.look_yaw_deg.clamp(-75.0, 75.0),
                cfg.look_pitch_deg.clamp(-45.0, 45.0),
            )
        } else {
            self.idle_gaze_timer -= dt;
            if self.idle_gaze_timer <= 0.0 {
                if cfg.living_idle && cfg.emotion != AvatarEmotion::Sleepy {
                    self.idle_gaze_timer = 1.8 + self.next_rand01() * 3.0;
                    let roll = self.next_rand01();
                    if roll < 0.35 {
                        self.idle_gaze_target = [0.0, 0.0];
                        self.idle_roll_target = 0.0;
                    } else {
                        let y = (self.next_rand01() * 2.0 - 1.0) * 34.0;
                        let p = (self.next_rand01() * 2.0 - 1.0) * 16.0;
                        self.idle_gaze_target = [y, p];
                        self.idle_roll_target = (self.next_rand01() * 2.0 - 1.0) * 8.0;
                    }
                } else {
                    self.idle_gaze_timer = 2.4 + self.next_rand01() * 2.8;
                    if self.next_rand01() < 0.5 {
                        self.idle_gaze_target = [0.0, 0.0];
                    } else {
                        let y = (self.next_rand01() * 2.0 - 1.0) * 16.0;
                        let p = (self.next_rand01() * 2.0 - 1.0) * 9.0;
                        self.idle_gaze_target = [y, p];
                    }
                    self.idle_roll_target = 0.0;
                }
            }
            (self.idle_gaze_target[0], self.idle_gaze_target[1])
        };

        // Eye-lead (fast spring) vs Head-follow (smoother spring)
        let gaze_nx = (target_yaw / 60.0).clamp(-1.0, 1.0) * 0.26;
        let gaze_ny = (target_pitch / 40.0).clamp(-1.0, 1.0) * 0.20;
        self.gaze_x.step(gaze_nx, 22.0, 0.72, dt);
        self.gaze_y.step(gaze_ny, 22.0, 0.72, dt);

        self.head_yaw.step(
            pose.head_yaw_deg + target_yaw * 0.62,
            pose.spring_omega * 0.75,
            0.80,
            dt,
        );
        self.head_pitch.step(
            pose.head_pitch_deg + target_pitch * 0.62,
            pose.spring_omega * 0.75,
            0.80,
            dt,
        );
        self.head_roll.step(
            pose.head_roll_deg + self.idle_roll_target,
            pose.spring_omega * 0.85,
            pose.spring_zeta,
            dt,
        );

        // Voice / viseme input combines direct config and SignalBus
        let raw_open = cfg
            .viseme_open
            .max(signals.viseme_open)
            .max(signals.speech_level * 0.95)
            .clamp(0.0, 1.0);
        let raw_width = if signals.viseme_open > 0.02 {
            signals.viseme_width
        } else {
            cfg.viseme_width
        };
        self.viseme_open.step(raw_open, 28.0, 0.75, dt);
        self.viseme_width
            .step(raw_width.clamp(0.25, 1.2), 20.0, 0.82, dt);

        let aura_target =
            (cfg.aura_intensity + signals.speech_level * 0.6 + signals.rms * 0.5).clamp(0.0, 1.5);
        self.aura.step(aura_target, 14.0, 0.8, dt);
        self.cheek.step(pose.cheek_glow, 10.0, 0.85, dt);

        pose
    }

    fn current_emotion_approx(&self) -> AvatarEmotion {
        if self.emotion_blend >= 0.5 {
            self.to_emotion
        } else {
            self.from_emotion
        }
    }
}

pub fn render_avatar(
    cfg: &AvatarConfig,
    state: &mut AvatarState,
    geom: &SphereGeometry,
    signals: &SignalSnapshot,
    time_sec: f32,
    dt: f32,
    out: &mut [[f32; 4]],
) {
    let pose = state.step(cfg, signals, dt);

    let (pal_body, pal_eye, pal_aura, pal_cheek) = cfg.palette.colors();
    let mut body_col = cfg
        .body_color
        .as_deref()
        .and_then(parse_hex_linear)
        .unwrap_or(pal_body);
    let eye_col = cfg
        .eye_color
        .as_deref()
        .and_then(parse_hex_linear)
        .unwrap_or(pal_eye);
    let mut aura_col = cfg
        .aura_color
        .as_deref()
        .and_then(parse_hex_linear)
        .unwrap_or(pal_aura);

    let no_bg = cfg.palette.is_no_bg() && cfg.body_color.is_none();

    // Subtle emotion warmth shift (e.g. angry shifts aura/body slightly warmer)
    if pose.emotion_warmth > 0.01 {
        let warm = srgb_rgb_to_linear([255, 58, 36]);
        aura_col = lerp_rgb(aura_col, warm, pose.emotion_warmth * 0.65);
        if !no_bg {
            body_col = lerp_rgb(
                body_col,
                srgb_rgb_to_linear([52, 12, 14]),
                pose.emotion_warmth * 0.55,
            );
        }
    }

    // Dynamic breathing, bounce, tremor
    let breath_sin = if cfg.breathing {
        state.breath_phase.sin()
    } else {
        0.0
    };
    let breath_gain = 1.0 + 0.09 * breath_sin;
    let bounce_y = pose.bounce_amp * (time_sec * 11.0).sin().abs();
    let tremor_x = pose.tremor_amp * (time_sec * 47.0).sin();
    let tremor_y = pose.tremor_amp * 0.6 * (time_sec * 61.0).cos();

    // Blink openness (0 = open, 1 = closed)
    let blink_close = if state.blink_phase >= 0.0 {
        let p = state.blink_phase.clamp(0.0, 1.0);
        // Fast close, smooth open
        let wave = if p < 0.42 {
            p / 0.42
        } else {
            1.0 - (p - 0.42) / 0.58
        };
        smoothstep(0.0, 1.0, wave)
    } else {
        0.0
    };

    // Build oriented face frame
    let forward = crate::orientation::unit_dir_from_yaw_pitch_deg(
        state.head_yaw.val,
        (cfg.face_pitch_deg + state.head_pitch.val).clamp(-45.0, 75.0),
    );
    let world_up = [0.0f32, 1.0, 0.0];
    let dot_uf = dot3(world_up, forward);
    let up0 = normalize3([
        world_up[0] - dot_uf * forward[0],
        world_up[1] - dot_uf * forward[1],
        world_up[2] - dot_uf * forward[2],
    ]);
    let right0 = normalize3(cross3(up0, forward));
    let up1 = normalize3(cross3(forward, right0));
    let (sr, cr) = state.head_roll.val.to_radians().sin_cos();
    let right = [
        right0[0] * cr + up1[0] * sr,
        right0[1] * cr + up1[1] * sr,
        right0[2] * cr + up1[2] * sr,
    ];
    let up = [
        -right0[0] * sr + up1[0] * cr,
        -right0[1] * sr + up1[1] * cr,
        -right0[2] * sr + up1[2] * cr,
    ];

    let face_radius_rad = cfg.face_radius_deg.clamp(30.0, 95.0).to_radians();
    let sin_r = face_radius_rad.sin().max(0.15);
    // Resolution-adaptive AA and minimum crescent stroke so sparse LED spheres remain crisp!
    let aa = (geom.angular_pitch_rad / sin_r * 0.90).clamp(0.045, 0.14);
    let min_stroke = (geom.angular_pitch_rad / sin_r * 1.15).max(0.085);

    let mut left_eye = pose.left;
    let mut right_eye = pose.right;
    if let Some([sx, sy]) = cfg.left_eye_scale {
        left_eye.w *= sx.clamp(0.3, 2.0);
        left_eye.h *= sy.clamp(0.1, 2.0);
    }
    if let Some([sx, sy]) = cfg.right_eye_scale {
        right_eye.w *= sx.clamp(0.3, 2.0);
        right_eye.h *= sy.clamp(0.1, 2.0);
    }

    // Apply blink to non-arc eyes (and gently compress arc eyes)
    left_eye.arc_blend = (left_eye.arc_blend + blink_close * 0.85).clamp(0.0, 1.0);
    right_eye.arc_blend = (right_eye.arc_blend + blink_close * 0.85).clamp(0.0, 1.0);
    left_eye.arc_curve *= 1.0 - blink_close * 0.85;
    right_eye.arc_curve *= 1.0 - blink_close * 0.85;

    let gx = state.gaze_x.val + tremor_x;
    let gy = state.gaze_y.val + bounce_y + tremor_y + 0.025 * breath_sin;
    let mouth_open = state.viseme_open.val.clamp(0.0, 1.0);
    let mouth_w = (0.14 + 0.16 * state.viseme_width.val) * (0.65 + 0.35 * mouth_open);
    let mouth_h = 0.03 + 0.11 * mouth_open;
    let mouth_alpha = smoothstep(0.03, 0.12, mouth_open);
    let aura_gain = state.aura.val;
    let cheek_gain = state.cheek.val;

    for (i, &d) in geom.dirs.iter().enumerate() {
        let fwd = dot3(d, forward);
        // 3D sphere shading + rim aura (suppressed cleanly for no-bg palettes)
        let body_rgb = if no_bg {
            [0.0, 0.0, 0.0]
        } else {
            let up_shade = 0.72 + 0.28 * d[1].clamp(-1.0, 1.0);
            let rim = (1.0 - fwd.abs()).powf(2.2);
            let aura_wave = 0.78 + 0.22 * (d[1] * 4.0 - time_sec * 2.5).sin();
            [
                (body_col[0] * up_shade * breath_gain)
                    + aura_col[0] * rim * aura_gain * aura_wave * 0.65,
                (body_col[1] * up_shade * breath_gain)
                    + aura_col[1] * rim * aura_gain * aura_wave * 0.65,
                (body_col[2] * up_shade * breath_gain)
                    + aura_col[2] * rim * aura_gain * aura_wave * 0.65,
            ]
        };

        if fwd <= -0.05 {
            out[i] = if cfg.transparent_body {
                if no_bg {
                    [0.0, 0.0, 0.0, 0.0]
                } else {
                    let rim = (1.0 - fwd.abs()).powf(2.2);
                    [
                        aura_col[0] * rim * aura_gain * 0.45,
                        aura_col[1] * rim * aura_gain * 0.45,
                        aura_col[2] * rim * aura_gain * 0.45,
                        (rim * aura_gain * 0.45).clamp(0.0, 1.0),
                    ]
                }
            } else {
                [body_rgb[0], body_rgb[1], body_rgb[2], 1.0]
            };
            continue;
        }

        let fx = dot3(d, right) / sin_r;
        let fy = dot3(d, up) / sin_r;
        let sil_fade = smoothstep(-0.05, 0.25, fwd);

        // Evaluate left & right eyes (including optional contracted pupils & specular glints)
        let (cov_l, glow_l) = eval_eye(fx - gx, fy - gy, &left_eye, aa, min_stroke);
        let (cov_r, glow_r) = eval_eye(fx - gx, fy - gy, &right_eye, aa, min_stroke);
        let eye_cov = cov_l.max(cov_r);
        let eye_glow = if cov_l >= cov_r { glow_l } else { glow_r };

        // Evaluate cheeks
        let cheek_cov = if cheek_gain > 0.01 {
            let dl2 = ((fx - gx + 0.56) / 0.20).powi(2) + ((fy - gy + 0.16) / 0.13).powi(2);
            let dr2 = ((fx - gx - 0.56) / 0.20).powi(2) + ((fy - gy + 0.16) / 0.13).powi(2);
            ((-dl2 * 1.4).exp() + (-dr2 * 1.4).exp()).min(1.0) * cheek_gain
        } else {
            0.0
        };

        // Evaluate mouth: voice/viseme speaking pill overrides resting emotion expression mouth
        let mx = fx - gx * 0.65;
        let my = fy - (gy * 0.5 - 0.34);
        let speaking_cov = if mouth_alpha > 0.01 {
            let dm = sd_rounded_box(mx, my, mouth_w, mouth_h, mouth_h);
            smoothstep(aa, -aa, dm) * mouth_alpha
        } else {
            0.0
        };
        let rest_mouth_cov = if speaking_cov < 0.99 {
            eval_resting_mouth(mx, my, &pose, aa, min_stroke) * (1.0 - mouth_alpha)
        } else {
            0.0
        };
        let total_mouth_cov = speaking_cov.max(rest_mouth_cov);

        // Evaluate animated emotion SDF accents (tears, sparkles, anger mark, sweat, Zzz, ?)
        let (acc_rgb, acc_cov) =
            eval_emotion_accents(fx - gx, fy - gy, &pose, time_sec, aa, min_stroke, pal_cheek);

        // Subtle cyan/aura halo right around eyes
        let eye_halo = if no_bg {
            (eye_cov * 0.12).min(0.12)
        } else {
            (eye_cov * 0.25).min(0.25)
        };

        let mut rgb = if cfg.transparent_body || no_bg {
            [0.0, 0.0, 0.0]
        } else {
            body_rgb
        };

        if cheek_cov > 0.001 {
            rgb[0] += pal_cheek[0] * cheek_cov * 0.72 * sil_fade;
            rgb[1] += pal_cheek[1] * cheek_cov * 0.72 * sil_fade;
            rgb[2] += pal_cheek[2] * cheek_cov * 0.72 * sil_fade;
        }
        if eye_halo > 0.001 {
            rgb[0] += aura_col[0] * eye_halo * sil_fade;
            rgb[1] += aura_col[1] * eye_halo * sil_fade;
            rgb[2] += aura_col[2] * eye_halo * sil_fade;
        }
        let feature_cov = (eye_cov * sil_fade).clamp(0.0, 1.0);
        if feature_cov > 0.001 {
            let e = [
                eye_col[0] * eye_glow * breath_gain,
                eye_col[1] * eye_glow * breath_gain,
                eye_col[2] * eye_glow * breath_gain,
            ];
            rgb = lerp_rgb(rgb, e, feature_cov);
        }
        let m_cov = (total_mouth_cov * sil_fade).clamp(0.0, 1.0);
        if m_cov > 0.001 {
            let m_col = lerp_rgb(aura_col, eye_col, 0.65);
            rgb = lerp_rgb(rgb, m_col, m_cov);
        }
        let a_cov = (acc_cov * sil_fade).clamp(0.0, 1.0);
        if a_cov > 0.001 {
            rgb = lerp_rgb(rgb, acc_rgb, a_cov);
        }

        let alpha = if cfg.transparent_body {
            (feature_cov.max(m_cov).max(a_cov).max(cheek_cov * 0.7)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        out[i] = [rgb[0], rgb[1], rgb[2], alpha];
    }
}

fn eval_eye(fx: f32, fy: f32, p: &EyeParams, aa: f32, min_stroke: f32) -> (f32, f32) {
    let px = fx - p.x;
    let py = fy - p.y;
    let (st, ct) = p.tilt.sin_cos();
    let lx = px * ct + py * st;
    let ly = -px * st + py * ct;

    // 1. Rounded-box base eye with smooth-max eyelid clipping
    let r = (p.w.min(p.h)) * p.roundness.clamp(0.05, 1.0);
    let mut d_open = sd_rounded_box(lx, ly, p.w, p.h, r);

    if p.upper_lid > 0.001 {
        let lid_y = p.h - 2.0 * p.h * p.upper_lid;
        let (su, cu) = p.upper_slant.sin_cos();
        // Plane normal pointing upward; positive outside
        let d_up = -(lx * su - (ly - lid_y) * cu);
        d_open = s_max(d_open, d_up, 0.035);
    }
    if p.lower_lid > 0.001 {
        let lid_y = -p.h + 2.0 * p.h * p.lower_lid;
        let d_lo = lid_y - ly;
        d_open = s_max(d_open, d_lo, 0.035);
    }

    // 2. Crisp crescent arc SDF (`^` for happy/laughing, `u` for sleepy, `-` for blink)
    let d_arc = if p.arc_blend > 0.001 {
        let half_w = p.w * 0.92;
        let nx = (lx / half_w.max(0.05)).clamp(-1.0, 1.0);
        // Parabolic arch y(x) = curve * h * 0.42 * (0.45 - x^2) shifted for balanced center
        let arch_y = p.arc_curve * p.h * 0.42 * (0.45 - nx * nx);
        let dx = (lx.abs() - half_w).max(0.0);
        let dy = ly - arch_y;
        let dist = (dx * dx + dy * dy).sqrt();
        dist - min_stroke * 0.62
    } else {
        d_open
    };

    let mut d = d_open + (d_arc - d_open) * p.arc_blend;

    // 3. Optional shocked/fearful pupil cutout with crisp top-left glint
    if p.pupil_scale > 0.02 && p.arc_blend < 0.7 {
        let pr = p.w.min(p.h) * p.pupil_scale;
        let pupil_d = (lx * lx + ly * ly).sqrt() - pr;
        let glint_dx = lx + pr * 0.45;
        let glint_dy = ly - pr * 0.45;
        let glint_d = (glint_dx * glint_dx + glint_dy * glint_dy).sqrt() - min_stroke * 0.45;
        let hollow = pupil_d.max(-glint_d);
        let pupil_weight = (1.0 - p.arc_blend / 0.7).clamp(0.0, 1.0);
        let cutout = -hollow;
        d = d.max(d + (cutout - d) * pupil_weight);
    }

    let cov = smoothstep(aa, -aa, d);
    // Subtle specular highlight at upper-left quadrant on open eyes
    let spec_dx = lx + p.w * 0.30;
    let spec_dy = ly - p.h * 0.30;
    let spec = (-((spec_dx * spec_dx + spec_dy * spec_dy) / (p.w * p.w * 0.18 + 1e-4))).exp()
        * (1.0 - p.arc_blend);
    (cov, p.glow * (1.0 + 0.18 * spec))
}

fn eval_resting_mouth(mx: f32, my: f32, pose: &FacePose, aa: f32, min_stroke: f32) -> f32 {
    if pose.mouth_open > 0.08 {
        let mh = 0.025 + 0.085 * pose.mouth_open;
        let dm = sd_rounded_box(mx, my, pose.mouth_width * 0.75, mh, mh);
        return smoothstep(aa, -aa, dm) * (pose.mouth_open * 1.4).clamp(0.0, 1.0);
    }
    let curve = pose.mouth_curve;
    if curve.abs() < 0.04 {
        return 0.0;
    }
    let hw = (pose.mouth_width * 0.55).max(0.08);
    let nx = (mx / hw).clamp(-1.0, 1.0);
    // Smile (+curve): center dips down (-), edges curl up (+). Frown (-curve): center up, edges droop.
    let y_arc = -curve * 0.07 * (1.0 - nx * nx) + curve * 0.035;
    let dx = (mx.abs() - hw).max(0.0);
    let dy = my - y_arc;
    let dist = (dx * dx + dy * dy).sqrt() - min_stroke * 0.45;
    let vis = smoothstep(0.04, 0.20, curve.abs());
    smoothstep(aa, -aa, dist) * vis
}

fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

fn eval_emotion_accents(
    fx: f32,
    fy: f32,
    pose: &FacePose,
    time_sec: f32,
    aa: f32,
    min_stroke: f32,
    cheek_col: [f32; 3],
) -> ([f32; 3], f32) {
    let mut rgb = [0.0f32; 3];
    let mut cov = 0.0f32;

    // 1. Sad: animated falling teardrops + watery lower eye rim
    if pose.tear_weight > 0.01 {
        let tear_col = [0.16f32, 0.78, 1.0];
        let mut t_cov = 0.0f32;
        for &side in &[-1.0f32, 1.0f32] {
            let ex = side * 0.41;
            // Watery shimmer pool along lower eyelid
            let rim_dx = (fx - ex) / 0.19;
            let rim_dy = (fy + 0.17) / 0.055;
            let rim = (-((rim_dx * rim_dx + rim_dy * rim_dy) * 1.8)).exp() * 0.55;
            t_cov = t_cov.max(rim);

            // Two staggered falling teardrops per eye accelerating under gravity
            for &(phase_off, x_off) in &[(0.0f32, -0.04f32), (0.52f32, 0.06f32)] {
                let ph =
                    (time_sec * 0.62 + phase_off + if side > 0.0 { 0.21 } else { 0.0 }).fract();
                let drop_y = -0.14 - ph * ph * 0.56;
                let drop_x = ex + side * x_off;
                let dx = fx - drop_x;
                let dy = fy - drop_y;
                // Elongated teardrop metric: tapered top, round bottom
                let r_drop = (dx * dx * 1.45 + dy * dy * 0.58).sqrt() - min_stroke * 0.55;
                let fade = smoothstep(0.0, 0.14, ph) * smoothstep(1.0, 0.68, ph);
                t_cov = t_cov.max(smoothstep(aa, -aa, r_drop) * fade);
            }
        }
        let w = (t_cov * pose.tear_weight).clamp(0.0, 1.0);
        if w > 0.001 {
            rgb = lerp_rgb(rgb, tear_col, w);
            cov = cov.max(w);
        }
    }

    // 2. Excited: twinkling 4-point star sparkles (`*`) near upper outer cheeks
    if pose.sparkle_weight > 0.01 {
        let spark_col = [1.0f32, 0.92, 0.35];
        let pulse_a = 0.65 + 0.35 * (time_sec * 7.5).sin();
        let pulse_b = 0.65 + 0.35 * (time_sec * 7.5 + 2.2).sin();
        let mut s_cov = 0.0f32;
        for &(cx, cy, amp) in &[(-0.70f32, 0.36f32, pulse_a), (0.70f32, 0.36f32, pulse_b)] {
            let r = 0.13 * amp;
            let dh = sd_segment(fx, fy, cx - r, cy, cx + r, cy) - min_stroke * 0.35;
            let dv = sd_segment(fx, fy, cx, cy - r, cx, cy + r) - min_stroke * 0.35;
            s_cov = s_cov.max(smoothstep(aa, -aa, dh.min(dv)));
        }
        let w = (s_cov * pose.sparkle_weight).clamp(0.0, 1.0);
        if w > 0.001 {
            rgb = lerp_rgb(rgb, spark_col, w);
            cov = cov.max(w);
        }
    }

    // 3. Angry: pulsing crimson anger temple mark (`💢` cross-arcs)
    if pose.anger_weight > 0.01 {
        let ang_col = [1.0f32, 0.16, 0.06];
        let pulse = 0.72 + 0.28 * (time_sec * 9.0).sin();
        let cx = 0.66f32;
        let cy = 0.44f32;
        let s = 0.095 * pulse;
        let d1 = sd_segment(fx, fy, cx - s, cy - s * 0.25, cx - s * 0.25, cy - s);
        let d2 = sd_segment(fx, fy, cx + s * 0.25, cy + s, cx + s, cy + s * 0.25);
        let d3 = sd_segment(fx, fy, cx - s, cy + s * 0.25, cx - s * 0.25, cy + s);
        let d4 = sd_segment(fx, fy, cx + s * 0.25, cy - s, cx + s, cy - s * 0.25);
        let d = d1.min(d2).min(d3).min(d4) - min_stroke * 0.38;
        let w = (smoothstep(aa, -aa, d) * pose.anger_weight).clamp(0.0, 1.0);
        if w > 0.001 {
            rgb = lerp_rgb(rgb, ang_col, w);
            cov = cov.max(w);
        }
    }

    // 4. Scared: animated falling sweatdrop at temple
    if pose.sweat_weight > 0.01 {
        let ph = (time_sec * 0.85).fract();
        let sx = 0.68f32;
        let sy = 0.36 - ph * 0.38;
        let dx = fx - sx;
        let dy = fy - sy;
        let rd = (dx * dx * 1.4 + dy * dy * 0.6).sqrt() - min_stroke * 0.55;
        let fade = smoothstep(0.0, 0.15, ph) * smoothstep(1.0, 0.7, ph);
        let w = (smoothstep(aa, -aa, rd) * fade * pose.sweat_weight).clamp(0.0, 1.0);
        if w > 0.001 {
            rgb = lerp_rgb(rgb, [0.22, 0.82, 1.0], w);
            cov = cov.max(w);
        }
    }

    // 5. Shy: crisp diagonal blush hatch lines over rosy cheeks
    if pose.blush_hatch_weight > 0.01 {
        let mut b_cov = 0.0f32;
        for &side in &[-1.0f32, 1.0f32] {
            let bx = side * 0.54;
            let by = -0.15;
            for &dx_off in &[-0.07f32, 0.0f32, 0.07f32] {
                let d = sd_segment(
                    fx,
                    fy,
                    bx + dx_off - 0.03,
                    by - 0.055,
                    bx + dx_off + 0.03,
                    by + 0.055,
                ) - min_stroke * 0.32;
                b_cov = b_cov.max(smoothstep(aa, -aa, d));
            }
        }
        let w = (b_cov * pose.blush_hatch_weight).clamp(0.0, 1.0);
        if w > 0.001 {
            rgb = lerp_rgb(
                rgb,
                [cheek_col[0] * 1.3, cheek_col[1] * 1.2, cheek_col[2] * 1.2],
                w,
            );
            cov = cov.max(w);
        }
    }

    // 6. Sleepy: gently rising floating sleep orbs/dots
    if pose.sleep_z_weight > 0.01 {
        let mut z_cov = 0.0f32;
        for &(phase_off, x_base) in &[(0.0f32, 0.58f32), (0.33f32, 0.68f32), (0.66f32, 0.76f32)] {
            let ph = (time_sec * 0.42 + phase_off).fract();
            let zx = x_base + (ph * 3.0).sin() * 0.03;
            let zy = 0.25 + ph * 0.42;
            let dz = ((fx - zx).powi(2) + (fy - zy).powi(2)).sqrt() - min_stroke * 0.50;
            let fade = smoothstep(0.0, 0.2, ph) * smoothstep(1.0, 0.65, ph);
            z_cov = z_cov.max(smoothstep(aa, -aa, dz) * fade);
        }
        let w = (z_cov * pose.sleep_z_weight).clamp(0.0, 1.0);
        if w > 0.001 {
            rgb = lerp_rgb(rgb, [0.45, 0.68, 1.0], w);
            cov = cov.max(w);
        }
    }

    // 7. Confused: pulsing `?` accent mark at upper temple
    if pose.question_weight > 0.01 {
        let cx = 0.66f32;
        let cy = 0.44f32;
        let pulse = 0.70 + 0.30 * (time_sec * 4.5).sin();
        let d_top = sd_segment(fx, fy, cx - 0.06, cy + 0.09, cx + 0.05, cy + 0.11);
        let d_mid = sd_segment(fx, fy, cx + 0.05, cy + 0.11, cx, cy + 0.02);
        let d_dot = ((fx - cx).powi(2) + (fy - (cy - 0.08)).powi(2)).sqrt();
        let d = d_top.min(d_mid).min(d_dot) - min_stroke * 0.42;
        let w = (smoothstep(aa, -aa, d) * pulse * pose.question_weight).clamp(0.0, 1.0);
        if w > 0.001 {
            rgb = lerp_rgb(rgb, [1.0, 0.85, 0.28], w);
            cov = cov.max(w);
        }
    }

    (rgb, cov)
}

#[inline]
fn sd_rounded_box(x: f32, y: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let r = r.min(hx).min(hy);
    let qx = x.abs() - hx + r;
    let qy = y.abs() - hy + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn s_max(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.max(b) + h * h * k * 0.25
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn geom60() -> std::sync::Arc<SphereGeometry> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        SphereGeometry::load(&dir, "geodesic-2v-60", 0.0).unwrap()
    }

    #[test]
    fn all_16_emotions_render_distinct_non_black_frames() {
        let geom = geom60();
        let signals = SignalSnapshot::default();
        let mut signatures = Vec::new();
        for &emo in &AvatarEmotion::ALL {
            let mut state = AvatarState::default();
            let cfg = AvatarConfig {
                emotion: emo,
                auto_blink: false,
                auto_gaze: false,
                ..Default::default()
            };
            let mut out = vec![[0.0f32; 4]; geom.led_count];
            render_avatar(&cfg, &mut state, &geom, &signals, 1.0, 0.016, &mut out);
            let sum: f32 = out.iter().map(|p| p[0] + p[1] + p[2]).sum();
            assert!(sum > 5.0, "emotion {:?} rendered too dark ({sum})", emo);
            assert!(out.iter().all(|p| p.iter().all(|c| c.is_finite())));
            signatures.push((emo, out));
        }
        // Check neutral vs happy vs angry vs curious are genuinely distinct
        let diff = |a: &[[f32; 4]], b: &[[f32; 4]]| -> f32 {
            a.iter()
                .zip(b.iter())
                .map(|(x, y)| (x[0] - y[0]).abs() + (x[1] - y[1]).abs() + (x[2] - y[2]).abs())
                .sum()
        };
        let neutral = &signatures[0].1;
        let happy = &signatures[4].1;
        let angry = &signatures[6].1;
        let curious = &signatures[11].1;
        assert!(diff(neutral, happy) > 2.0);
        assert!(diff(neutral, angry) > 2.0);
        assert!(diff(happy, angry) > 2.0);
        assert!(diff(neutral, curious) > 1.0);
    }

    #[test]
    fn look_at_and_viseme_change_output() {
        let geom = geom60();
        let signals = SignalSnapshot::default();
        let mut s1 = AvatarState::default();
        let mut s2 = AvatarState::default();
        let cfg1 = AvatarConfig {
            auto_blink: false,
            auto_gaze: false,
            ..Default::default()
        };
        let cfg2 = AvatarConfig {
            auto_blink: false,
            auto_gaze: false,
            look_yaw_deg: 35.0,
            viseme_open: 0.9,
            ..Default::default()
        };
        let mut out1 = vec![[0.0f32; 4]; geom.led_count];
        let mut out2 = vec![[0.0f32; 4]; geom.led_count];
        for _ in 0..20 {
            render_avatar(&cfg1, &mut s1, &geom, &signals, 0.5, 0.016, &mut out1);
            render_avatar(&cfg2, &mut s2, &geom, &signals, 0.5, 0.016, &mut out2);
        }
        let d: f32 = out1
            .iter()
            .zip(out2.iter())
            .map(|(x, y)| (x[0] - y[0]).abs() + (x[1] - y[1]).abs() + (x[2] - y[2]).abs())
            .sum();
        assert!(d > 5.0, "lookAt+viseme diff too small: {d}");
    }

    #[test]
    fn no_bg_palettes_keep_back_of_sphere_pure_black() {
        let geom = geom60();
        let signals = SignalSnapshot::default();
        for &pal in &[
            AvatarPalette::Void,
            AvatarPalette::Mono,
            AvatarPalette::Neon,
        ] {
            let mut st = AvatarState::default();
            let cfg = AvatarConfig {
                palette: pal,
                auto_blink: false,
                auto_gaze: false,
                ..Default::default()
            };
            let mut out = vec![[0.0f32; 4]; geom.led_count];
            render_avatar(&cfg, &mut st, &geom, &signals, 0.5, 0.016, &mut out);
            // Back hemisphere LEDs (-X) must remain pure black [0, 0, 0]
            let back_energy: f32 = geom
                .dirs
                .iter()
                .zip(out.iter())
                .filter(|(dir, _)| dir[0] < -0.3)
                .map(|(_, px)| px[0] + px[1] + px[2])
                .sum();
            assert!(
                back_energy < 1e-4,
                "no-bg palette {:?} had non-black back light: {back_energy}",
                pal
            );
            let total: f32 = out.iter().map(|px| px[0] + px[1] + px[2]).sum();
            assert!(total > 5.0, "no-bg palette {:?} eyes missing", pal);
        }
    }

    #[test]
    fn sad_tears_animate_over_time() {
        let geom = geom60();
        let signals = SignalSnapshot::default();
        let mut st = AvatarState::default();
        let cfg = AvatarConfig {
            emotion: AvatarEmotion::Sad,
            palette: AvatarPalette::Void,
            auto_blink: false,
            auto_gaze: false,
            ..Default::default()
        };
        let mut out1 = vec![[0.0f32; 4]; geom.led_count];
        let mut out2 = vec![[0.0f32; 4]; geom.led_count];
        render_avatar(&cfg, &mut st, &geom, &signals, 0.25, 0.016, &mut out1);
        render_avatar(&cfg, &mut st, &geom, &signals, 0.85, 0.016, &mut out2);
        let diff: f32 = out1
            .iter()
            .zip(out2.iter())
            .map(|(a, b)| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs())
            .sum();
        assert!(
            diff > 0.5,
            "sad teardrops should animate over time (diff={diff})"
        );
    }
}
