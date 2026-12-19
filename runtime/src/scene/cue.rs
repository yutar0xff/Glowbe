//! Declarative Cue timelines executed on the render actor's monotonic clock.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::layer::{LayerPatch, LayerUpsert};
use crate::sources::avatar::{AvatarEmotion, AvatarPalette};
use crate::sources::fx::FxPulseSpec;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CueAction {
    UpsertLayer(LayerUpsert),
    PatchLayer(LayerPatch),
    SetAvatar {
        #[serde(default = "default_avatar_layer")]
        layer_id: String,
        #[serde(default)]
        emotion: Option<AvatarEmotion>,
        #[serde(default)]
        palette: Option<AvatarPalette>,
        #[serde(default)]
        look_yaw_deg: Option<f32>,
        #[serde(default)]
        look_pitch_deg: Option<f32>,
        #[serde(default)]
        viseme_open: Option<f32>,
        #[serde(default)]
        viseme_width: Option<f32>,
        #[serde(default)]
        blink: bool,
    },
    RemoveLayer {
        id: String,
        #[serde(default)]
        fade_out_ms: Option<u32>,
    },
    ClearLayers {
        #[serde(default)]
        owner: Option<String>,
    },
    TriggerFx {
        #[serde(default = "default_fx_layer")]
        layer_id: String,
        #[serde(default = "default_fx_z")]
        z: i32,
        pulse: FxPulseSpec,
    },
    AvatarBlink {
        #[serde(default = "default_avatar_layer")]
        layer_id: String,
    },
    SetSignal {
        name: String,
        value: f32,
        #[serde(default)]
        decay_per_sec: Option<f32>,
    },
}

fn default_fx_layer() -> String {
    "fx".into()
}
fn default_fx_z() -> i32 {
    400
}
fn default_avatar_layer() -> String {
    "avatar".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CueStep {
    pub at_ms: u64,
    #[serde(flatten)]
    pub action: CueAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CueSpec {
    #[serde(default)]
    pub id: Option<String>,
    pub steps: Vec<CueStep>,
}

struct ScheduledStep {
    due_at: Instant,
    action: CueAction,
}

struct ActiveCue {
    id: String,
    pending: Vec<ScheduledStep>,
}

#[derive(Default)]
pub struct CueScheduler {
    active: Vec<ActiveCue>,
    next_seq: u64,
}

impl CueScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn schedule(&mut self, spec: CueSpec, now: Instant) -> String {
        self.next_seq += 1;
        let id = spec.id.unwrap_or_else(|| format!("cue-{}", self.next_seq));
        let mut pending: Vec<ScheduledStep> = spec
            .steps
            .into_iter()
            .map(|s| ScheduledStep {
                due_at: now + Duration::from_millis(s.at_ms),
                action: s.action,
            })
            .collect();
        pending.sort_by_key(|s| s.due_at);
        // Replace existing cue with same id if re-triggered
        self.active.retain(|c| c.id != id);
        self.active.push(ActiveCue {
            id: id.clone(),
            pending,
        });
        id
    }

    pub fn cancel(&mut self, id: &str) -> bool {
        let before = self.active.len();
        self.active.retain(|c| c.id != id);
        self.active.len() != before
    }

    pub fn clear(&mut self) {
        self.active.clear();
    }

    /// Pop all steps due at or before `now`, and return `(due_actions, completed_cue_ids)`.
    pub fn tick(&mut self, now: Instant) -> (Vec<CueAction>, Vec<String>) {
        let mut actions = Vec::new();
        let mut completed = Vec::new();
        for cue in &mut self.active {
            let mut split_idx = 0;
            while split_idx < cue.pending.len() && cue.pending[split_idx].due_at <= now {
                split_idx += 1;
            }
            if split_idx > 0 {
                for step in cue.pending.drain(0..split_idx) {
                    actions.push(step.action);
                }
            }
            if cue.pending.is_empty() {
                completed.push(cue.id.clone());
            }
        }
        self.active.retain(|c| !c.pending.is_empty());
        (actions, completed)
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }
}
