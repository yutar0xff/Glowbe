use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::response::Response;
use axum::Json;
use serde::Deserialize;

use crate::agent::{AgentStateKind, AgentTheme, NotifyLevel, SetAgentStateArgs};
use crate::engine::app::AppState;
use crate::protocol::ControlRequest;
use crate::scene::cue::CueSpec;
use crate::scene::layer::{LayerPatch, LayerUpsert};
use crate::sources::avatar::{AvatarEmotion, AvatarPalette};
use crate::sources::canvas::CanvasPrimitive;
use crate::sources::fx::FxPulseSpec;

use super::{device_opt, run_ctrl};

pub async fn post_device_layer(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(layer): Json<LayerUpsert>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::LayerUpsert {
            device_id: device_opt(&device_id),
            layer,
        },
    )
    .await
}

#[derive(Deserialize)]
pub struct ClearLayersQuery {
    #[serde(default)]
    owner: Option<String>,
}

pub async fn delete_device_layers(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Query(q): Query<ClearLayersQuery>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::LayerClear {
            device_id: device_opt(&device_id),
            owner: q.owner,
        },
    )
    .await
}

pub async fn patch_device_layer(
    State(app): State<Arc<AppState>>,
    Path((device_id, layer_id)): Path<(String, String)>,
    Json(mut patch): Json<LayerPatch>,
) -> Response {
    patch.id = layer_id;
    run_ctrl(
        &app,
        ControlRequest::LayerPatch {
            device_id: device_opt(&device_id),
            patch,
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveLayerQuery {
    #[serde(default)]
    fade_out_ms: Option<u32>,
}

pub async fn delete_device_layer(
    State(app): State<Arc<AppState>>,
    Path((device_id, layer_id)): Path<(String, String)>,
    Query(q): Query<RemoveLayerQuery>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::LayerRemove {
            device_id: device_opt(&device_id),
            id: layer_id,
            fade_out_ms: q.fade_out_ms,
        },
    )
    .await
}

pub async fn post_device_cue(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(cue): Json<CueSpec>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::CueRun {
            device_id: device_opt(&device_id),
            cue,
        },
    )
    .await
}

pub async fn delete_device_cue(
    State(app): State<Arc<AppState>>,
    Path((device_id, cue_id)): Path<(String, String)>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::CueCancel {
            device_id: device_opt(&device_id),
            id: cue_id,
        },
    )
    .await
}

pub async fn post_device_fx(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(pulse): Json<FxPulseSpec>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::FxTrigger {
            device_id: device_opt(&device_id),
            layer_id: "fx".into(),
            z: 400,
            pulse,
        },
    )
    .await
}

pub async fn get_device_signals(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::SignalGet {
            device_id: device_opt(&device_id),
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalsBody {
    signals: std::collections::BTreeMap<String, f32>,
    #[serde(default)]
    decay_per_sec: Option<f32>,
}

pub async fn post_device_signals(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(body): Json<SignalsBody>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::SignalSet {
            device_id: device_opt(&device_id),
            signals: body.signals,
            decay_per_sec: body.decay_per_sec,
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStateBody {
    state: AgentStateKind,
    #[serde(default)]
    theme: Option<AgentTheme>,
    #[serde(default)]
    palette: Option<AvatarPalette>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    progress: Option<f32>,
    #[serde(default)]
    ttl_ms: Option<u64>,
}

pub async fn post_agent_state(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(b): Json<AgentStateBody>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::AgentSetState {
            device_id: device_opt(&device_id),
            args: SetAgentStateArgs {
                state: b.state,
                theme: b.theme,
                palette: b.palette,
                message: b.message,
                progress: b.progress,
                ttl_ms: b.ttl_ms,
            },
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressBody {
    emotion: AvatarEmotion,
    #[serde(default)]
    palette: Option<AvatarPalette>,
    #[serde(default)]
    look_yaw_deg: Option<f32>,
    #[serde(default)]
    look_pitch_deg: Option<f32>,
}

pub async fn post_agent_express(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(b): Json<ExpressBody>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::AgentExpress {
            device_id: device_opt(&device_id),
            emotion: b.emotion,
            palette: b.palette,
            look_yaw_deg: b.look_yaw_deg,
            look_pitch_deg: b.look_pitch_deg,
        },
    )
    .await
}

pub async fn post_agent_blink(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::AgentBlink {
            device_id: device_opt(&device_id),
            layer_id: "agent.base".into(),
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifyBody {
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    level: NotifyLevel,
    #[serde(default = "default_notify_ttl")]
    ttl_ms: u64,
}

fn default_notify_ttl() -> u64 {
    4500
}

pub async fn post_agent_notify(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(b): Json<NotifyBody>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::AgentNotify {
            device_id: device_opt(&device_id),
            message: b.message,
            level: b.level,
            ttl_ms: b.ttl_ms,
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderBody {
    #[serde(default = "default_shader_id")]
    id: String,
    #[serde(default)]
    z: i32,
    #[serde(default)]
    blend: crate::scene::BlendMode,
    code_or_preset: String,
    #[serde(
        default,
        deserialize_with = "crate::sources::shader::deserialize_opt_shader_params"
    )]
    params: Option<[f32; 8]>,
    #[serde(default)]
    ttl_ms: Option<u64>,
}

fn default_shader_id() -> String {
    "shader".into()
}

pub async fn post_device_shader(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(b): Json<ShaderBody>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::ShaderRun {
            device_id: device_opt(&device_id),
            id: b.id,
            z: b.z,
            blend: b.blend,
            code_or_preset: b.code_or_preset,
            params: b.params,
            ttl_ms: b.ttl_ms,
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasBody {
    #[serde(default = "default_canvas_id")]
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
}

fn default_canvas_id() -> String {
    "canvas".into()
}
fn default_canvas_z() -> i32 {
    200
}

pub async fn post_device_canvas(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(b): Json<CanvasBody>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::CanvasDraw {
            device_id: device_opt(&device_id),
            id: b.id,
            z: b.z,
            background: b.background,
            background_alpha: b.background_alpha,
            primitives: b.primitives,
            ttl_ms: b.ttl_ms,
        },
    )
    .await
}
