//! HTTP REST v2 Router (`/v2/*`), OpenAPI 3.1, Snapshot PNG, Asset CRUD, and CORS.

mod devices;
mod layouts;
mod media;
mod scene;

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{header, HeaderValue, Method, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::app::AppState;
use crate::protocol::{build_catalog, build_openapi_spec, dispatch_control, ControlRequest};
use crate::transport::{mcp, ws};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    pub error: String,
}

pub(super) fn err_resp(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(ErrorBody { error: msg.into() })).into_response()
}

pub(super) fn device_opt(id: &str) -> Option<String> {
    (id != "default" && !id.is_empty()).then(|| id.to_string())
}

pub(super) async fn run_ctrl(app: &Arc<AppState>, req: ControlRequest) -> Response {
    match dispatch_control(app, req, "http").await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => {
            let code = if e.contains("unknown device") || e.contains("unknown layer") {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::BAD_REQUEST
            };
            err_resp(code, e)
        }
    }
}

pub fn router(app: Arc<AppState>) -> Router {
    let upload_routes = Router::new()
        .route(
            "/v2/media/library/upload",
            post(media::post_media_library_upload),
        )
        .layer(DefaultBodyLimit::max(256 * 1024 * 1024));

    let main = Router::new()
        .route("/health", get(health))
        .route("/v2/openapi.json", get(get_openapi))
        .route("/v2/catalog", get(get_catalog))
        // Devices
        .route(
            "/v2/devices",
            get(devices::get_devices).post(devices::post_device),
        )
        .route(
            "/v2/devices/{device_id}",
            patch(devices::patch_device).delete(devices::delete_device),
        )
        .route(
            "/v2/devices/{device_id}/scene",
            get(devices::get_device_scene),
        )
        .route(
            "/v2/devices/{device_id}/snapshot.png",
            get(devices::get_device_snapshot),
        )
        .route("/v2/devices/{device_id}/uv", get(devices::get_device_uv))
        .route(
            "/v2/devices/{device_id}/brightness",
            post(devices::post_device_brightness),
        )
        .route(
            "/v2/devices/{device_id}/identify",
            post(devices::post_device_identify),
        )
        // Scene, Cues, FX, Signals & Agent
        .route(
            "/v2/devices/{device_id}/layers",
            post(scene::post_device_layer).delete(scene::delete_device_layers),
        )
        .route(
            "/v2/devices/{device_id}/layers/{layer_id}",
            patch(scene::patch_device_layer).delete(scene::delete_device_layer),
        )
        .route("/v2/devices/{device_id}/cues", post(scene::post_device_cue))
        .route(
            "/v2/devices/{device_id}/cues/{cue_id}",
            delete(scene::delete_device_cue),
        )
        .route("/v2/devices/{device_id}/fx", post(scene::post_device_fx))
        .route(
            "/v2/devices/{device_id}/signals",
            get(scene::get_device_signals).post(scene::post_device_signals),
        )
        .route(
            "/v2/devices/{device_id}/agent/state",
            post(scene::post_agent_state),
        )
        .route(
            "/v2/devices/{device_id}/agent/express",
            post(scene::post_agent_express),
        )
        .route(
            "/v2/devices/{device_id}/agent/blink",
            post(scene::post_agent_blink),
        )
        .route(
            "/v2/devices/{device_id}/agent/notify",
            post(scene::post_agent_notify),
        )
        .route(
            "/v2/devices/{device_id}/shader",
            post(scene::post_device_shader),
        )
        .route(
            "/v2/devices/{device_id}/canvas",
            post(scene::post_device_canvas),
        )
        // WS & MCP
        .route("/v2/ws", get(ws::ws_upgrade))
        .route("/mcp", post(mcp::mcp_http_handler))
        // Layouts & Chain profiles
        .route(
            "/v2/layouts",
            get(layouts::get_layout_catalog).post(layouts::post_layout_create),
        )
        .route("/v2/layouts/import", post(layouts::post_layout_import))
        .route(
            "/v2/layouts/{layout_id}/uv",
            get(layouts::get_layout_uv_by_id),
        )
        .route(
            "/v2/layouts/{layout_id}/source",
            get(layouts::get_layout_source).put(layouts::put_layout_source),
        )
        .route("/v2/layouts/{layout_id}", delete(layouts::delete_layout))
        .route(
            "/v2/layouts/{layout_id}/duplicate",
            post(layouts::post_layout_duplicate),
        )
        // Real-time Media & YouTube Player
        .route("/v2/media/library", get(media::get_media_library))
        .route(
            "/v2/media/library/{item_id}",
            delete(media::delete_media_library_item),
        )
        .route(
            "/v2/media/library/{item_id}/thumb",
            get(media::get_media_library_thumb),
        )
        .route("/v2/media/youtube", post(media::post_media_youtube))
        .route("/v2/media/play", post(media::post_media_play))
        .route("/v2/media/projection", patch(media::patch_media_projection))
        .route("/v2/media/stop", post(media::post_media_stop))
        .route("/v2/media/player/audio", get(media::get_media_player_audio))
        // Audio inputs
        .route("/v2/audio/inputs", get(get_audio_inputs))
        .route("/v2/audio/input", post(post_audio_input))
        .route("/v2/audio/snapshot", get(get_audio_snapshot));

    upload_routes
        .merge(main)
        .layer(middleware::from_fn(cors_middleware))
        .with_state(app)
}

async fn cors_middleware(req: Request<Body>, next: Next) -> Response {
    if req.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        apply_cors_headers(resp.headers_mut());
        return resp;
    }
    let mut resp = next.run(req).await;
    apply_cors_headers(resp.headers_mut());
    resp
}

fn apply_cors_headers(headers: &mut axum::http::HeaderMap) {
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Authorization"),
    );
}

async fn health(State(app): State<Arc<AppState>>) -> Response {
    let devices = app.devices_ordered();
    if devices.is_empty() {
        return (StatusCode::SERVICE_UNAVAILABLE, "no devices").into_response();
    }
    let max_stale = devices.iter().map(|d| d.tick_stale_ms()).max().unwrap_or(0);
    if max_stale <= 1500 {
        (StatusCode::OK, "ok").into_response()
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            format!("stale: actor tick {}ms ago", max_stale),
        )
            .into_response()
    }
}

async fn get_openapi() -> Json<Value> {
    Json(build_openapi_spec())
}

async fn get_catalog() -> Json<Value> {
    Json(build_catalog())
}

async fn get_audio_inputs(State(app): State<Arc<AppState>>) -> Response {
    let platform = app.audio.platform();
    let inputs = app.audio.list_inputs().unwrap_or_default();
    let selected_input_id = app.audio.selected_input().map(|d| d.id);
    (
        StatusCode::OK,
        Json(json!({
            "platform": platform,
            "inputs": inputs,
            "selectedInputId": selected_input_id,
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioInputReq {
    #[serde(default)]
    input_id: Option<String>,
}

async fn post_audio_input(
    State(app): State<Arc<AppState>>,
    Json(req): Json<AudioInputReq>,
) -> Response {
    if let Err(e) = app.audio.select_input(req.input_id.as_deref()) {
        return err_resp(StatusCode::BAD_REQUEST, e);
    }
    get_audio_inputs(State(app)).await
}

async fn get_audio_snapshot(State(app): State<Arc<AppState>>) -> Response {
    let params = crate::audio::AudioVisualizerParams::default();
    let snap = app.audio.snapshot(&params);
    (StatusCode::OK, Json(snap)).into_response()
}
