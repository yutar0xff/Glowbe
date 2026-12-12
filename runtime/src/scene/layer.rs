//! Layer, BlendMode, Transform, Lease/TTL, Envelope, and SignalBinding definitions.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::signals::SignalSnapshot;
use crate::sources::{LayerSource, SourceRuntimeState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BlendMode {
    #[default]
    Normal,
    Add,
    Screen,
    Multiply,
    AlphaMask,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SphereTransform {
    #[serde(default)]
    pub yaw_deg: f32,
    #[serde(default)]
    pub pitch_deg: f32,
    #[serde(default)]
    pub roll_deg: f32,
}

impl SphereTransform {
    pub fn is_identity(&self) -> bool {
        self.yaw_deg.abs() < 1e-4 && self.pitch_deg.abs() < 1e-4 && self.roll_deg.abs() < 1e-4
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DisconnectPolicy {
    #[default]
    Keep,
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LeaseSpec {
    #[serde(default)]
    pub ttl_ms: Option<u64>,
    #[serde(default)]
    pub on_disconnect: DisconnectPolicy,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeSpec {
    #[serde(default)]
    pub fade_in_ms: u32,
    #[serde(default)]
    pub fade_out_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalBinding {
    pub target: String,
    pub signal: String,
    #[serde(default)]
    pub in_min: f32,
    #[serde(default = "default_one")]
    pub in_max: f32,
    #[serde(default)]
    pub out_min: f32,
    #[serde(default = "default_one")]
    pub out_max: f32,
    #[serde(default = "default_true")]
    pub clamp: bool,
}

fn default_one() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

impl SignalBinding {
    pub fn eval(&self, signals: &SignalSnapshot) -> Option<f32> {
        let raw = signals.get(&self.signal)?;
        let span = self.in_max - self.in_min;
        let mut t = if span.abs() < 1e-6 {
            0.0
        } else {
            (raw - self.in_min) / span
        };
        if self.clamp {
            t = t.clamp(0.0, 1.0);
        }
        Some(self.out_min + (self.out_max - self.out_min) * t)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerUpsert {
    pub id: String,
    #[serde(default)]
    pub z: i32,
    #[serde(default = "default_owner")]
    pub owner: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub blend: BlendMode,
    #[serde(default)]
    pub transform: SphereTransform,
    #[serde(default)]
    pub lease: LeaseSpec,
    #[serde(default)]
    pub envelope: EnvelopeSpec,
    #[serde(default)]
    pub bindings: Vec<SignalBinding>,
    pub source: LayerSource,
}

fn default_owner() -> String {
    "api".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LayerPatch {
    pub id: String,
    #[serde(default)]
    pub z: Option<i32>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub opacity: Option<f32>,
    #[serde(default)]
    pub blend: Option<BlendMode>,
    #[serde(default)]
    pub transform: Option<SphereTransform>,
    #[serde(default)]
    pub ttl_ms: Option<u64>,
    #[serde(default)]
    pub bindings: Option<Vec<SignalBinding>>,
    #[serde(default)]
    pub source_patch: Option<serde_json::Value>,
}

pub struct Layer {
    pub id: String,
    pub z: i32,
    pub owner: String,
    pub enabled: bool,
    pub opacity: f32,
    pub blend: BlendMode,
    pub transform: SphereTransform,
    pub on_disconnect: DisconnectPolicy,
    pub ttl_ms: Option<u64>,
    pub envelope: EnvelopeSpec,
    pub bindings: Vec<SignalBinding>,
    pub source: LayerSource,
    pub runtime: SourceRuntimeState,
    pub created_at: Instant,
    pub expires_at: Option<Instant>,
    pub fading_out_since: Option<Instant>,
}

impl Layer {
    pub fn from_upsert(spec: LayerUpsert, now: Instant) -> Result<Self, String> {
        let mut runtime = SourceRuntimeState::default();
        crate::sources::sync_runtime_state(&spec.source, &mut runtime)?;
        let expires_at = spec
            .lease
            .ttl_ms
            .map(|ms| now + std::time::Duration::from_millis(ms));
        Ok(Self {
            id: spec.id,
            z: spec.z,
            owner: spec.owner,
            enabled: spec.enabled,
            opacity: spec.opacity.clamp(0.0, 2.0),
            blend: spec.blend,
            transform: spec.transform,
            on_disconnect: spec.lease.on_disconnect,
            ttl_ms: spec.lease.ttl_ms,
            envelope: spec.envelope,
            bindings: spec.bindings,
            source: spec.source,
            runtime,
            created_at: now,
            expires_at,
            fading_out_since: None,
        })
    }

    pub fn update_from_upsert(&mut self, spec: LayerUpsert, now: Instant) -> Result<(), String> {
        crate::sources::sync_runtime_state(&spec.source, &mut self.runtime)?;
        self.z = spec.z;
        self.owner = spec.owner;
        self.enabled = spec.enabled;
        self.opacity = spec.opacity.clamp(0.0, 2.0);
        self.blend = spec.blend;
        self.transform = spec.transform;
        self.on_disconnect = spec.lease.on_disconnect;
        self.ttl_ms = spec.lease.ttl_ms;
        self.envelope = spec.envelope;
        self.bindings = spec.bindings;
        self.source = spec.source;
        self.expires_at = spec
            .lease
            .ttl_ms
            .map(|ms| now + std::time::Duration::from_millis(ms));
        self.fading_out_since = None;
        Ok(())
    }

    pub fn effective_envelope_alpha(&self, now: Instant) -> f32 {
        let fade_in = if self.envelope.fade_in_ms > 0 {
            let ms = now.saturating_duration_since(self.created_at).as_secs_f32() * 1000.0;
            (ms / self.envelope.fade_in_ms as f32).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let fade_out = if let Some(start) = self.fading_out_since {
            let dur = self.envelope.fade_out_ms.max(1) as f32;
            let ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
            (1.0 - ms / dur).clamp(0.0, 1.0)
        } else {
            1.0
        };
        fade_in * fade_out
    }

    pub fn summary(&self, now: Instant) -> LayerSummary {
        let ttl_remaining_ms = self
            .expires_at
            .map(|exp| exp.saturating_duration_since(now).as_millis() as u64);
        LayerSummary {
            id: self.id.clone(),
            z: self.z,
            owner: self.owner.clone(),
            enabled: self.enabled,
            opacity: self.opacity,
            blend: self.blend,
            transform: self.transform,
            source_kind: self.source.kind_name().to_string(),
            ttl_remaining_ms,
            on_disconnect: self.on_disconnect,
            source: self.source.clone(),
            bindings: self.bindings.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerSummary {
    pub id: String,
    pub z: i32,
    pub owner: String,
    pub enabled: bool,
    pub opacity: f32,
    pub blend: BlendMode,
    pub transform: SphereTransform,
    pub source_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl_remaining_ms: Option<u64>,
    pub on_disconnect: DisconnectPolicy,
    pub source: LayerSource,
    pub bindings: Vec<SignalBinding>,
}
