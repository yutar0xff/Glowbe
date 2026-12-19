use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::devices::{new_device_id, DeviceKind, DeviceRecord, PixelFormat};
use crate::engine::app::AppState;
use crate::engine::snapshot::SnapshotView;
use crate::layouts;
use crate::protocol::{build_device_list, render_device_snapshot, ControlRequest};

use super::{device_opt, err_resp, run_ctrl};

pub async fn get_devices(State(app): State<Arc<AppState>>) -> Json<Value> {
    Json(serde_json::to_value(build_device_list(&app)).unwrap_or_default())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceUpsertReq {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    kind: DeviceKind,
    #[serde(default)]
    device_uid: Option<String>,
    #[serde(default)]
    esp_ip: Option<String>,
    #[serde(default)]
    mdns_hostname: Option<String>,
    layout_id: String,
    #[serde(default = "default_fps")]
    output_fps: u32,
    #[serde(default)]
    pixel_format: PixelFormat,
    #[serde(default = "default_true")]
    low_latency: bool,
    #[serde(default = "default_one_f64")]
    master_brightness: f64,
    #[serde(default)]
    front_yaw_deg: f64,
    #[serde(default = "default_one_f64")]
    led_gamma: f64,
    #[serde(default = "default_balance")]
    color_balance: [f64; 3],
}

fn default_fps() -> u32 {
    60
}
fn default_true() -> bool {
    true
}
fn default_one_f64() -> f64 {
    1.0
}
fn default_balance() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}

pub async fn post_device(
    State(app): State<Arc<AppState>>,
    Json(req): Json<DeviceUpsertReq>,
) -> Response {
    let rec = DeviceRecord {
        id: new_device_id(),
        display_name: req.display_name,
        kind: req.kind,
        device_uid: req.device_uid,
        esp_ip: req.esp_ip,
        mdns_hostname: req.mdns_hostname,
        layout_id: req.layout_id,
        output_fps: req.output_fps,
        pixel_format: req.pixel_format,
        low_latency: req.low_latency,
        master_brightness: req.master_brightness,
        front_yaw_deg: req.front_yaw_deg,
        led_gamma: req.led_gamma,
        color_balance: req.color_balance,
    };
    if let Err(e) = app.with_registry_mut(|reg| reg.upsert(rec.clone(), &app.compiled_dir)) {
        return err_resp(StatusCode::BAD_REQUEST, e);
    }
    if let Err(e) = app.spawn_or_update_actor(rec.clone()) {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    (
        StatusCode::CREATED,
        Json(json!({ "createdDeviceId": rec.id, "devices": build_device_list(&app) })),
    )
        .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevicePatchReq {
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    kind: Option<DeviceKind>,
    #[serde(default)]
    device_uid: Option<String>,
    #[serde(default)]
    esp_ip: Option<String>,
    #[serde(default)]
    mdns_hostname: Option<String>,
    #[serde(default)]
    layout_id: Option<String>,
    #[serde(default)]
    output_fps: Option<u32>,
    #[serde(default)]
    pixel_format: Option<PixelFormat>,
    #[serde(default)]
    low_latency: Option<bool>,
    #[serde(default)]
    master_brightness: Option<f64>,
    #[serde(default)]
    front_yaw_deg: Option<f64>,
    #[serde(default)]
    led_gamma: Option<f64>,
    #[serde(default)]
    color_balance: Option<[f64; 3]>,
}

pub async fn patch_device(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(req): Json<DevicePatchReq>,
) -> Response {
    let existing = match app.registry_snapshot() {
        Ok(reg) => reg.devices().iter().find(|d| d.id == device_id).cloned(),
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    };
    let Some(mut rec) = existing else {
        return err_resp(
            StatusCode::NOT_FOUND,
            format!("unknown device: {device_id}"),
        );
    };
    if let Some(v) = req.display_name {
        rec.display_name = v;
    }
    if let Some(v) = req.kind {
        rec.kind = v;
    }
    if req.device_uid.is_some() {
        rec.device_uid = req.device_uid;
    }
    if req.esp_ip.is_some() {
        rec.esp_ip = req.esp_ip;
    }
    if req.mdns_hostname.is_some() {
        rec.mdns_hostname = req.mdns_hostname;
    }
    if let Some(v) = req.layout_id {
        rec.layout_id = v;
    }
    if let Some(v) = req.output_fps {
        rec.output_fps = v;
    }
    if let Some(v) = req.pixel_format {
        rec.pixel_format = v;
    }
    if let Some(v) = req.low_latency {
        rec.low_latency = v;
    }
    if let Some(v) = req.master_brightness {
        rec.master_brightness = v;
    }
    if let Some(v) = req.front_yaw_deg {
        rec.front_yaw_deg = v;
    }
    if let Some(v) = req.led_gamma {
        rec.led_gamma = v;
    }
    if let Some(v) = req.color_balance {
        rec.color_balance = v;
    }
    if let Err(e) = app.with_registry_mut(|reg| reg.upsert(rec.clone(), &app.compiled_dir)) {
        return err_resp(StatusCode::BAD_REQUEST, e);
    }
    if let Err(e) = app.spawn_or_update_actor(rec) {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    (StatusCode::OK, Json(build_device_list(&app))).into_response()
}

pub async fn delete_device(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> Response {
    if let Err(e) = app.with_registry_mut(|reg| reg.remove(&device_id).map(|_| ())) {
        return err_resp(StatusCode::BAD_REQUEST, e);
    }
    app.remove_actor(&device_id);
    (StatusCode::OK, Json(build_device_list(&app))).into_response()
}

pub async fn get_device_scene(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::SceneGet {
            device_id: device_opt(&device_id),
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotQuery {
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    yaw_offset_deg: Option<f32>,
}

pub async fn get_device_snapshot(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Query(q): Query<SnapshotQuery>,
) -> Response {
    let view = q
        .view
        .as_deref()
        .map(SnapshotView::parse)
        .unwrap_or(SnapshotView::Front);
    let yaw = q.yaw_offset_deg.unwrap_or(0.0);
    match render_device_snapshot(&app, device_opt(&device_id).as_deref(), view, yaw) {
        Ok(png) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/png")
            .header(header::CACHE_CONTROL, "no-store")
            .body(Body::from(png))
            .unwrap()
            .into_response(),
        Err(e) => err_resp(StatusCode::NOT_FOUND, e),
    }
}

pub async fn get_device_uv(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> Response {
    let h = match app.resolve_device(device_opt(&device_id).as_deref()) {
        Ok(h) => h,
        Err(e) => return err_resp(StatusCode::NOT_FOUND, e),
    };
    let rec = h.record_snapshot();
    match layouts::load_layout_uv(&app.compiled_dir, &rec.layout_id) {
        Ok(mut layout) => {
            for p in &mut layout.leds {
                p.u = crate::sphere::apply_front_yaw_u(p.u, rec.front_yaw_deg as f32);
            }
            (StatusCode::OK, Json(layout)).into_response()
        }
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct BrightnessBody {
    brightness: f64,
}

pub async fn post_device_brightness(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(b): Json<BrightnessBody>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::DeviceSetBrightness {
            device_id: device_opt(&device_id),
            brightness: b.brightness,
        },
    )
    .await
}

#[derive(Deserialize)]
pub struct IdentifyBody {
    #[serde(default = "default_true")]
    enable: bool,
}

pub async fn post_device_identify(
    State(app): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(b): Json<IdentifyBody>,
) -> Response {
    run_ctrl(
        &app,
        ControlRequest::DeviceIdentify {
            device_id: device_opt(&device_id),
            enable: b.enable,
        },
    )
    .await
}
