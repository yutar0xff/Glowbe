//! Unified Control Protocol v2 (shared by HTTP REST, WebSocket JSON-RPC, MCP, OSC, and CLI).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent::{AgentStateKind, AgentTheme, NotifyLevel, SetAgentStateArgs};
use crate::device::udp_v2::DiscoveredV2Device;
use crate::devices::DeviceRecord;
use crate::engine::actor::DeviceSceneSnapshot;
use crate::engine::app::AppState;
use crate::engine::snapshot::{render_snapshot_png, SnapshotView};
use crate::scene::cue::CueSpec;
use crate::scene::layer::{LayerPatch, LayerUpsert};
use crate::sources::avatar::{AvatarEmotion, AvatarPalette};
use crate::sources::canvas::{CanvasConfig, CanvasPrimitive};
use crate::sources::fx::FxPulseSpec;
use crate::sources::shader::ShaderConfig;
use crate::sources::shader_presets::SHADER_PRESETS;
use crate::sources::LayerSource;

/// Unified binary frame protocol header (`GB2B`) used over WebSocket Binary & Local UDP Ingest.
/// Format (16 bytes LE):
/// - [0..4] `GB2B` (`0x47, 0x42, 0x32, 0x42`)
/// - [4] msg_type:
///   - `0x01` C->S `STREAM_EQUIRECT`: subformat (0=RGB888, 1=JPEG), w(u16), h(u16), channel_len(u8), channel[..], payload
///   - `0x02` C->S `STREAM_LED_RGB`: channel_len(u8), channel[..], raw RGB888
///   - `0x03` C->S `AUDIO_PCM`: mono f32 LE samples
///   - `0x04` C->S `SIGNAL_BATCH`: count(u16), repeated { name_len(u8), name, f32 LE }
///   - `0x81` S->C `PREVIEW_FRAME`: seq(u32 LE), led_count(u16 LE), RGB888
pub const GB2B_MAGIC: [u8; 4] = [b'G', b'B', b'2', b'B'];
pub const GB2B_STREAM_EQUIRECT: u8 = 0x01;
pub const GB2B_STREAM_LED_RGB: u8 = 0x02;
pub const GB2B_AUDIO_PCM: u8 = 0x03;
pub const GB2B_SIGNAL_BATCH: u8 = 0x04;
pub const GB2B_PREVIEW_FRAME: u8 = 0x81;

#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "method",
    content = "params",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ControlRequest {
    #[serde(rename = "scene.get")]
    SceneGet {
        #[serde(default)]
        device_id: Option<String>,
    },
    #[serde(rename = "device.list")]
    DeviceList,
    #[serde(rename = "device.setBrightness")]
    DeviceSetBrightness {
        #[serde(default)]
        device_id: Option<String>,
        brightness: f64,
    },
    #[serde(rename = "device.identify")]
    DeviceIdentify {
        #[serde(default)]
        device_id: Option<String>,
        #[serde(default = "default_true")]
        enable: bool,
    },
    #[serde(rename = "layer.upsert")]
    LayerUpsert {
        #[serde(default)]
        device_id: Option<String>,
        layer: LayerUpsert,
    },
    #[serde(rename = "layer.patch")]
    LayerPatch {
        #[serde(default)]
        device_id: Option<String>,
        patch: LayerPatch,
    },
    #[serde(rename = "layer.remove")]
    LayerRemove {
        #[serde(default)]
        device_id: Option<String>,
        id: String,
        #[serde(default)]
        fade_out_ms: Option<u32>,
    },
    #[serde(rename = "layer.clear")]
    LayerClear {
        #[serde(default)]
        device_id: Option<String>,
        #[serde(default)]
        owner: Option<String>,
    },
    #[serde(rename = "cue.run")]
    CueRun {
        #[serde(default)]
        device_id: Option<String>,
        cue: CueSpec,
    },
    #[serde(rename = "cue.cancel")]
    CueCancel {
        #[serde(default)]
        device_id: Option<String>,
        id: String,
    },
    #[serde(rename = "fx.trigger")]
    FxTrigger {
        #[serde(default)]
        device_id: Option<String>,
        #[serde(default = "default_fx_layer")]
        layer_id: String,
        #[serde(default = "default_fx_z")]
        z: i32,
        pulse: FxPulseSpec,
    },
    #[serde(rename = "agent.setState")]
    AgentSetState {
        #[serde(default)]
        device_id: Option<String>,
        #[serde(flatten)]
        args: SetAgentStateArgs,
    },
    #[serde(rename = "agent.express")]
    AgentExpress {
        #[serde(default)]
        device_id: Option<String>,
        emotion: AvatarEmotion,
        #[serde(default)]
        palette: Option<AvatarPalette>,
        #[serde(default)]
        look_yaw_deg: Option<f32>,
        #[serde(default)]
        look_pitch_deg: Option<f32>,
    },
    #[serde(rename = "agent.blink")]
    AgentBlink {
        #[serde(default)]
        device_id: Option<String>,
        #[serde(default = "default_avatar_layer")]
        layer_id: String,
    },
    #[serde(rename = "agent.notify")]
    AgentNotify {
        #[serde(default)]
        device_id: Option<String>,
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        level: NotifyLevel,
        #[serde(default = "default_notify_ttl")]
        ttl_ms: u64,
    },
    #[serde(rename = "shader.run")]
    ShaderRun {
        #[serde(default)]
        device_id: Option<String>,
        #[serde(default = "default_shader_layer")]
        id: String,
        #[serde(default)]
        z: i32,
        #[serde(default)]
        blend: crate::scene::BlendMode,
        #[serde(default)]
        code_or_preset: String,
        #[serde(default)]
        params: Option<[f32; 8]>,
        #[serde(default)]
        ttl_ms: Option<u64>,
    },
    #[serde(rename = "canvas.draw")]
    CanvasDraw {
        #[serde(default)]
        device_id: Option<String>,
        #[serde(default = "default_canvas_layer")]
        id: String,
        #[serde(default = "default_canvas_z")]
        z: i32,
        #[serde(default)]
        background: Option<String>,
        #[serde(default)]
        background_alpha: f32,
        primitives: Vec<CanvasPrimitive>,
        #[serde(default)]
        ttl_ms: Option<u64>,
    },
    #[serde(rename = "signal.set")]
    SignalSet {
        #[serde(default)]
        device_id: Option<String>,
        signals: BTreeMap<String, f32>,
        #[serde(default)]
        decay_per_sec: Option<f32>,
    },
    #[serde(rename = "signal.get")]
    SignalGet {
        #[serde(default)]
        device_id: Option<String>,
    },
    #[serde(rename = "catalog.get")]
    CatalogGet,
}

fn default_true() -> bool {
    true
}
fn default_fx_layer() -> String {
    "fx".into()
}
fn default_fx_z() -> i32 {
    400
}
fn default_avatar_layer() -> String {
    "agent.base".into()
}
fn default_notify_ttl() -> u64 {
    4500
}
fn default_shader_layer() -> String {
    "shader".into()
}
fn default_canvas_layer() -> String {
    "canvas".into()
}
fn default_canvas_z() -> i32 {
    200
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceListEntry {
    #[serde(flatten)]
    pub record: DeviceRecord,
    pub is_default: bool,
    pub led_count: usize,
    pub angular_pitch_deg: f32,
    pub visible_min_el_deg: f32,
    pub visible_max_el_deg: f32,
    pub telemetry: crate::engine::actor::TelemetrySnapshot,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceListPayload {
    pub default_device_id: String,
    pub devices: Vec<DeviceListEntry>,
    pub discovered: Vec<DiscoveredV2Device>,
}

pub fn build_device_list(app: &AppState) -> DeviceListPayload {
    let default_id = app.default_device_id();
    let devices = app
        .devices_ordered()
        .into_iter()
        .map(|h| {
            let record = h.record_snapshot();
            let geom = h.geometry();
            let telemetry = h.telemetry_snapshot();
            DeviceListEntry {
                is_default: record.id == default_id,
                record,
                led_count: geom.led_count,
                angular_pitch_deg: geom.angular_pitch_rad.to_degrees(),
                visible_min_el_deg: geom.visible_min_el_deg,
                visible_max_el_deg: geom.visible_max_el_deg,
                telemetry,
            }
        })
        .collect();
    DeviceListPayload {
        default_device_id: default_id,
        devices,
        discovered: app.discovered.list(app),
    }
}

pub fn build_catalog() -> Value {
    json!({
        "emotions": AvatarEmotion::ALL.iter().map(|e| e.as_str()).collect::<Vec<_>>(),
        "palettes": AvatarPalette::ALL.iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        "agentStates": AgentStateKind::ALL.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        "themes": [AgentTheme::Agent.as_str(), AgentTheme::Orb.as_str()],
        "shaderPresets": SHADER_PRESETS,
        "blendModes": ["normal", "add", "screen", "multiply", "alphaMask"],
        "layerSources": ["solid", "gradient", "avatar", "shader", "canvas", "text", "audioViz", "stream", "fx"],
        "audioPatterns": ["radial-spectrum", "aurora-globe", "orbital-spectrum", "impact-constellation", "spectrum-bars", "wobbly-ring"],
        "audioPalettes": ["rainbow", "aurora", "nebula", "solar", "ice"]
    })
}

pub async fn dispatch_control(
    app: &Arc<AppState>,
    req: ControlRequest,
    owner: &str,
) -> Result<Value, String> {
    match req {
        ControlRequest::SceneGet { device_id } => {
            let h = app.resolve_device(device_id.as_deref())?;
            let snap: DeviceSceneSnapshot = h.get_scene().await?;
            serde_json::to_value(snap).map_err(|e| e.to_string())
        }
        ControlRequest::DeviceList => {
            serde_json::to_value(build_device_list(app)).map_err(|e| e.to_string())
        }
        ControlRequest::DeviceSetBrightness {
            device_id,
            brightness,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.set_brightness(brightness)?;
            let id = h.id.clone();
            let b = h.record_snapshot().master_brightness;
            let _ = app.with_registry_mut(|reg| reg.update_master_brightness(&id, b));
            Ok(json!({ "ok": true, "deviceId": id, "masterBrightness": b }))
        }
        ControlRequest::DeviceIdentify { device_id, enable } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.send_wake(crate::engine::actor::ActorCommand::Identify { enable })?;
            Ok(json!({ "ok": true, "deviceId": h.id, "identify": enable }))
        }
        ControlRequest::LayerUpsert {
            device_id,
            mut layer,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            if layer.owner == "api" && !owner.is_empty() {
                layer.owner = owner.to_string();
            }
            let id = layer.id.clone();
            h.upsert_layer(layer).await?;
            Ok(json!({ "ok": true, "layerId": id }))
        }
        ControlRequest::LayerPatch { device_id, patch } => {
            let h = app.resolve_device(device_id.as_deref())?;
            let id = patch.id.clone();
            h.patch_layer(patch).await?;
            Ok(json!({ "ok": true, "layerId": id }))
        }
        ControlRequest::LayerRemove {
            device_id,
            id,
            fade_out_ms,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            let removed = h.remove_layer(id.clone(), fade_out_ms).await?;
            Ok(json!({ "ok": true, "layerId": id, "removed": removed }))
        }
        ControlRequest::LayerClear { device_id, owner } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.clear_layers(owner).await?;
            Ok(json!({ "ok": true }))
        }
        ControlRequest::CueRun { device_id, cue } => {
            let h = app.resolve_device(device_id.as_deref())?;
            let cue_id = h.run_cue(cue).await?;
            Ok(json!({ "ok": true, "cueId": cue_id }))
        }
        ControlRequest::CueCancel { device_id, id } => {
            let h = app.resolve_device(device_id.as_deref())?;
            let cancelled = h.cancel_cue(id).await?;
            Ok(json!({ "ok": true, "cancelled": cancelled }))
        }
        ControlRequest::FxTrigger {
            device_id,
            layer_id,
            z,
            pulse,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.trigger_fx(layer_id, z, pulse)?;
            Ok(json!({ "ok": true }))
        }
        ControlRequest::AgentSetState { device_id, args } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.set_agent_state(args, owner).await?;
            Ok(json!({ "ok": true }))
        }
        ControlRequest::AgentExpress {
            device_id,
            emotion,
            palette,
            look_yaw_deg,
            look_pitch_deg,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.express(emotion, palette, look_yaw_deg, look_pitch_deg, owner)
                .await?;
            Ok(json!({ "ok": true, "emotion": emotion.as_str() }))
        }
        ControlRequest::AgentBlink {
            device_id,
            layer_id,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.blink(&layer_id)?;
            Ok(json!({ "ok": true }))
        }
        ControlRequest::AgentNotify {
            device_id,
            message,
            level,
            ttl_ms,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.notify(message, level, ttl_ms, owner).await?;
            Ok(json!({ "ok": true }))
        }
        ControlRequest::ShaderRun {
            device_id,
            id,
            z,
            blend,
            code_or_preset,
            params,
            ttl_ms,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            let (code, default_params) = if let Some(p) =
                crate::sources::shader_presets::find_shader_preset(code_or_preset.trim())
            {
                (p.code.to_string(), p.default_params)
            } else {
                (code_or_preset, [0.0; 8])
            };
            let shader_cfg = ShaderConfig {
                code,
                params: params.unwrap_or(default_params),
            };
            h.upsert_layer(LayerUpsert {
                id: id.clone(),
                z,
                owner: owner.to_string(),
                enabled: true,
                opacity: 1.0,
                blend,
                transform: Default::default(),
                lease: crate::scene::LeaseSpec {
                    ttl_ms,
                    on_disconnect: crate::scene::DisconnectPolicy::Keep,
                },
                envelope: crate::scene::EnvelopeSpec {
                    fade_in_ms: 200,
                    fade_out_ms: 350,
                },
                bindings: vec![],
                source: LayerSource::Shader(shader_cfg),
            })
            .await?;
            Ok(json!({ "ok": true, "layerId": id }))
        }
        ControlRequest::CanvasDraw {
            device_id,
            id,
            z,
            background,
            background_alpha,
            primitives,
            ttl_ms,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            h.upsert_layer(LayerUpsert {
                id: id.clone(),
                z,
                owner: owner.to_string(),
                enabled: true,
                opacity: 1.0,
                blend: crate::scene::BlendMode::Normal,
                transform: Default::default(),
                lease: crate::scene::LeaseSpec {
                    ttl_ms,
                    on_disconnect: crate::scene::DisconnectPolicy::Keep,
                },
                envelope: crate::scene::EnvelopeSpec {
                    fade_in_ms: 120,
                    fade_out_ms: 300,
                },
                bindings: vec![],
                source: LayerSource::Canvas(CanvasConfig {
                    background,
                    background_alpha,
                    primitives,
                }),
            })
            .await?;
            Ok(json!({ "ok": true, "layerId": id }))
        }
        ControlRequest::SignalSet {
            device_id,
            signals,
            decay_per_sec,
        } => {
            let h = app.resolve_device(device_id.as_deref())?;
            for (k, v) in signals {
                h.signals.set(&k, v, decay_per_sec);
            }
            h.wake_render();
            Ok(json!({ "ok": true }))
        }
        ControlRequest::SignalGet { device_id } => {
            let h = app.resolve_device(device_id.as_deref())?;
            Ok(json!({ "signals": h.signals.snapshot().to_map() }))
        }
        ControlRequest::CatalogGet => Ok(build_catalog()),
    }
}

pub fn render_device_snapshot(
    app: &AppState,
    device_id: Option<&str>,
    view: SnapshotView,
    yaw_offset_deg: f32,
) -> Result<Vec<u8>, String> {
    let h = app.resolve_device(device_id)?;
    let geom = h.geometry();
    let frame = h.preview_rx.borrow().clone();
    render_snapshot_png(&geom, &frame.srgb, view, yaw_offset_deg).map_err(|e| e.to_string())
}

/// Apply incoming `GB2B` binary frame payload into `StreamHub` / `AudioEngine` / `SignalBus`.
pub fn handle_gb2b_packet(
    app: &AppState,
    default_device_id: Option<&str>,
    data: &[u8],
) -> Result<(), String> {
    if data.len() < 5 || data[0..4] != GB2B_MAGIC {
        return Err("invalid GB2B magic".into());
    }
    let msg_type = data[4];
    match msg_type {
        GB2B_STREAM_EQUIRECT => {
            if data.len() < 11 {
                return Err("truncated STREAM_EQUIRECT header".into());
            }
            let subfmt = data[5];
            let w = u16::from_le_bytes([data[6], data[7]]) as u32;
            let h = u16::from_le_bytes([data[8], data[9]]) as u32;
            let ch_len = data[10] as usize;
            if data.len() < 11 + ch_len {
                return Err("truncated channel name".into());
            }
            let channel = std::str::from_utf8(&data[11..11 + ch_len]).unwrap_or("default");
            let payload = &data[11 + ch_len..];
            match subfmt {
                0 => {
                    app.stream_hub
                        .push_equirect(channel, w, h, payload.to_vec());
                }
                1 => {
                    // JPEG decode
                    let img =
                        image::load_from_memory_with_format(payload, image::ImageFormat::Jpeg)
                            .map_err(|e| format!("jpeg decode: {e}"))?
                            .to_rgb8();
                    let (jw, jh) = img.dimensions();
                    app.stream_hub
                        .push_equirect(channel, jw, jh, img.into_raw());
                }
                _ => return Err(format!("unknown equirect subformat {subfmt}")),
            }
            Ok(())
        }
        GB2B_STREAM_LED_RGB => {
            if data.len() < 6 {
                return Err("truncated STREAM_LED_RGB header".into());
            }
            let ch_len = data[5] as usize;
            if data.len() < 6 + ch_len {
                return Err("truncated channel name".into());
            }
            let channel = std::str::from_utf8(&data[6..6 + ch_len]).unwrap_or("default");
            let payload = &data[6 + ch_len..];
            app.stream_hub.push_raw_leds(channel, payload.to_vec());
            Ok(())
        }
        GB2B_AUDIO_PCM => {
            let pcm_bytes = &data[5..];
            let mut samples = Vec::with_capacity(pcm_bytes.len() / 4);
            for chunk in pcm_bytes.chunks_exact(4) {
                let s = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                if s.is_finite() {
                    samples.push(s.clamp(-1.0, 1.0));
                }
            }
            if !samples.is_empty() {
                let _ = app.audio.begin_ingest();
                app.audio.push_ingest_samples(&samples);
            }
            Ok(())
        }
        GB2B_SIGNAL_BATCH => {
            if data.len() < 7 {
                return Err("truncated SIGNAL_BATCH header".into());
            }
            let count = u16::from_le_bytes([data[5], data[6]]) as usize;
            let mut pos = 7usize;
            let handle = app.resolve_device(default_device_id)?;
            let mut pairs = Vec::with_capacity(count);
            for _ in 0..count {
                if pos >= data.len() {
                    break;
                }
                let nlen = data[pos] as usize;
                pos += 1;
                if pos + nlen + 4 > data.len() {
                    break;
                }
                let name = std::str::from_utf8(&data[pos..pos + nlen]).unwrap_or("");
                pos += nlen;
                let val =
                    f32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
                pos += 4;
                if !name.is_empty() && val.is_finite() {
                    pairs.push((name.to_string(), val));
                }
            }
            handle
                .signals
                .set_many(pairs.iter().map(|(k, v)| (k.as_str(), *v)));
            handle.wake_render();
            Ok(())
        }
        other => Err(format!("unknown GB2B msg_type {other:#x}")),
    }
}

pub fn build_openapi_spec() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Glowbe Control API v2",
            "version": "2.0.0",
            "description": "Real-time spherical LED display compositor, shader VM, live streaming, and AI agent embodiment API."
        },
        "paths": {
            "/health": { "get": { "summary": "Runtime healthcheck" } },
            "/v2/catalog": { "get": { "summary": "Capabilities, emotions, palettes, themes, shader presets" } },
            "/v2/devices": {
                "get": { "summary": "List physical & virtual devices + discovered ESP32s" },
                "post": { "summary": "Register a device" }
            },
            "/v2/devices/{id}/scene": { "get": { "summary": "Get active layer stack and telemetry" } },
            "/v2/devices/{id}/snapshot.png": { "get": { "summary": "Render 3D or equirectangular PNG snapshot" } },
            "/v2/devices/{id}/brightness": { "post": { "summary": "Set master brightness" } },
            "/v2/devices/{id}/layers": {
                "post": { "summary": "Upsert a composable spherical layer" },
                "delete": { "summary": "Clear all or owner-scoped layers" }
            },
            "/v2/devices/{id}/layers/{layerId}": {
                "patch": { "summary": "Patch layer fields or source parameters" },
                "delete": { "summary": "Remove layer with optional fadeOutMs" }
            },
            "/v2/devices/{id}/cues": { "post": { "summary": "Execute a timed declarative cue" } },
            "/v2/devices/{id}/fx": { "post": { "summary": "Trigger a geodesic ring, spot, or flash" } },
            "/v2/devices/{id}/signals": {
                "get": { "summary": "Read SignalBus values" },
                "post": { "summary": "Push SignalBus values" }
            },
            "/v2/devices/{id}/agent/state": { "post": { "summary": "Set AI semantic operational state" } },
            "/v2/devices/{id}/agent/express": { "post": { "summary": "Set Avatar emotion and lookAt gaze" } },
            "/v2/devices/{id}/agent/notify": { "post": { "summary": "Show transient notification overlay" } },
            "/v2/devices/{id}/shader": { "post": { "summary": "Compile and run spherical shader DSL or preset" } },
            "/v2/devices/{id}/canvas": { "post": { "summary": "Draw declarative spherical SDF primitives" } },
            "/v2/ws": { "get": { "summary": "JSON-RPC 2.0 + GB2B binary frame/audio/preview WebSocket" } },
            "/mcp": { "post": { "summary": "Model Context Protocol (MCP) Streamable HTTP endpoint" } }
        }
    })
}
