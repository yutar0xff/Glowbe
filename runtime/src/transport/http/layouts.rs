use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::engine::app::AppState;
use crate::layouts;

use super::err_resp;

pub async fn get_layout_catalog(State(app): State<Arc<AppState>>) -> Response {
    let usage = match app.registry_snapshot() {
        Ok(reg) => reg
            .devices()
            .iter()
            .map(|d| (d.id.clone(), d.layout_id.clone()))
            .collect::<Vec<_>>(),
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    match layouts::list_layout_catalog(&app.repo_root, &app.compiled_dir, &usage) {
        Ok(list) => (StatusCode::OK, Json(list)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn get_layout_uv_by_id(
    State(app): State<Arc<AppState>>,
    Path(layout_id): Path<String>,
) -> Response {
    match layouts::load_layout_uv(&app.compiled_dir, &layout_id) {
        Ok(layout) => (StatusCode::OK, Json(layout)).into_response(),
        Err(e) => err_resp(StatusCode::NOT_FOUND, format!("{e:#}")),
    }
}

pub async fn get_layout_source(
    State(app): State<Arc<AppState>>,
    Path(layout_id): Path<String>,
) -> Response {
    match layouts::get_layout_source(&app.repo_root, &layout_id) {
        Ok(src) => (StatusCode::OK, Json(src)).into_response(),
        Err(e) => err_resp(StatusCode::NOT_FOUND, format!("{e:#}")),
    }
}

pub async fn post_layout_create(
    State(app): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Response {
    match layouts::create_layout(&app.repo_root, &app.compiled_dir, body) {
        Ok(res) => {
            app.refresh_layout_geometry(&res.layout_id);
            (
                StatusCode::CREATED,
                Json(json!({
                    "layoutId": res.layout_id,
                    "layoutHash": res.layout_hash,
                    "ledCount": res.led_count,
                    "dataLineCount": res.data_line_count,
                    "gpios": res.gpios,
                })),
            )
                .into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn put_layout_source(
    State(app): State<Arc<AppState>>,
    Path(layout_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    match layouts::update_layout_source(&app.repo_root, &app.compiled_dir, &layout_id, body) {
        Ok(res) => {
            app.refresh_layout_geometry(&res.layout_id);
            (
                StatusCode::OK,
                Json(json!({
                    "layoutId": res.layout_id,
                    "layoutHash": res.layout_hash,
                    "ledCount": res.led_count,
                    "dataLineCount": res.data_line_count,
                    "gpios": res.gpios,
                })),
            )
                .into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn delete_layout(
    State(app): State<Arc<AppState>>,
    Path(layout_id): Path<String>,
) -> Response {
    let usage = match app.registry_snapshot() {
        Ok(reg) => reg
            .devices()
            .iter()
            .map(|d| (d.id.clone(), d.layout_id.clone()))
            .collect::<Vec<_>>(),
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    match layouts::delete_user_layout(&app.repo_root, &app.compiled_dir, &layout_id, &usage) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutImportReq {
    studio_layout: Value,
    variant: String,
}

pub async fn post_layout_import(
    State(app): State<Arc<AppState>>,
    Json(req): Json<LayoutImportReq>,
) -> Response {
    match layouts::import_studio_layout(
        &app.repo_root,
        &app.compiled_dir,
        &req.studio_layout,
        &req.variant,
    ) {
        Ok((layout, res)) => (
            StatusCode::CREATED,
            Json(json!({
                "layout": layout,
                "layoutId": res.layout_id,
                "layoutHash": res.layout_hash,
                "ledCount": res.led_count,
                "dataLineCount": res.data_line_count,
                "gpios": res.gpios,
            })),
        )
            .into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutDuplicateReq {
    new_id: Option<String>,
    display_name: Option<String>,
}

pub async fn post_layout_duplicate(
    State(app): State<Arc<AppState>>,
    Path(layout_id): Path<String>,
    Json(req): Json<LayoutDuplicateReq>,
) -> Response {
    match layouts::duplicate_preset_to_user(
        &app.repo_root,
        &app.compiled_dir,
        &layout_id,
        req.new_id.as_deref(),
        req.display_name.as_deref(),
    ) {
        Ok((layout, res)) => (
            StatusCode::CREATED,
            Json(json!({
                "layout": layout,
                "layoutId": res.layout_id,
                "layoutHash": res.layout_hash,
                "ledCount": res.led_count,
                "dataLineCount": res.data_line_count,
                "gpios": res.gpios,
            })),
        )
            .into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}
