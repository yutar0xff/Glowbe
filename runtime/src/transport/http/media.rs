use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::engine::app::AppState;

use super::err_resp;

pub async fn get_media_library(State(app): State<Arc<AppState>>) -> Response {
    let items = app.media_player.list_items();
    let playback = app.media_player.playback_state();
    (
        StatusCode::OK,
        Json(json!({ "items": items, "playback": playback })),
    )
        .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaUploadQuery {
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    auto_play: Option<bool>,
    #[serde(default)]
    projection: Option<crate::sources::stream::ProjectionMode>,
}

pub async fn post_media_library_upload(
    State(app): State<Arc<AppState>>,
    Query(q): Query<MediaUploadQuery>,
    mut multipart: Multipart,
) -> Response {
    let mut file_name: Option<String> = None;
    let mut file_bytes: Option<Vec<u8>> = None;
    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() == Some("file") || field.file_name().is_some() {
            file_name = field.file_name().map(str::to_string);
            match field.bytes().await {
                Ok(b) => file_bytes = Some(b.to_vec()),
                Err(e) => return err_resp(StatusCode::BAD_REQUEST, format!("read upload: {e}")),
            }
            break;
        }
    }
    let Some(bytes) = file_bytes else {
        return err_resp(StatusCode::BAD_REQUEST, "missing file field");
    };
    let name = file_name.unwrap_or_else(|| "upload.bin".into());
    let item = match app.media_player.upload_file(&name, &bytes).await {
        Ok(it) => it,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    };
    let mut playback = app.media_player.playback_state();
    if q.auto_play.unwrap_or(true) {
        let proj = q
            .projection
            .map(|p| crate::media_player::ProjectionSettings {
                projection: p,
                ..Default::default()
            });
        match app
            .media_player
            .play_item(&app, &item.id, q.device_id.as_deref(), proj)
            .await
        {
            Ok(pb) => playback = pb,
            Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
        }
    }
    (
        StatusCode::OK,
        Json(json!({ "item": item, "playback": playback })),
    )
        .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaYoutubeReq {
    url: String,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    projection: Option<crate::sources::stream::ProjectionMode>,
    #[serde(default)]
    scale: Option<f32>,
    #[serde(default)]
    yaw_deg: Option<f32>,
    #[serde(default)]
    pitch_deg: Option<f32>,
    #[serde(default)]
    ambient_fill: Option<bool>,
    #[serde(default)]
    mirror: Option<bool>,
    #[serde(default)]
    gamma: Option<f32>,
    #[serde(default)]
    brightness: Option<f32>,
    #[serde(default)]
    saturation: Option<f32>,
}

pub async fn post_media_youtube(
    State(app): State<Arc<AppState>>,
    Json(req): Json<MediaYoutubeReq>,
) -> Response {
    let proj = crate::media_player::ProjectionSettings {
        projection: req
            .projection
            .unwrap_or(crate::sources::stream::ProjectionMode::Window),
        scale: req.scale.unwrap_or(1.0),
        yaw_deg: req.yaw_deg.unwrap_or(0.0),
        pitch_deg: req.pitch_deg.unwrap_or(0.0),
        ambient_fill: req.ambient_fill.unwrap_or(true),
        mirror: req.mirror.unwrap_or(false),
        gamma: req.gamma.unwrap_or(1.0),
        brightness: req.brightness.unwrap_or(1.0),
        saturation: req.saturation.unwrap_or(1.0),
    };
    match app
        .media_player
        .play_youtube(&app, &req.url, req.device_id.as_deref(), Some(proj))
        .await
    {
        Ok(pb) => (StatusCode::OK, Json(pb)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaPlayReq {
    item_id: String,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    projection: Option<crate::sources::stream::ProjectionMode>,
    #[serde(default)]
    scale: Option<f32>,
    #[serde(default)]
    yaw_deg: Option<f32>,
    #[serde(default)]
    pitch_deg: Option<f32>,
    #[serde(default)]
    ambient_fill: Option<bool>,
    #[serde(default)]
    mirror: Option<bool>,
    #[serde(default)]
    gamma: Option<f32>,
    #[serde(default)]
    brightness: Option<f32>,
    #[serde(default)]
    saturation: Option<f32>,
}

pub async fn post_media_play(
    State(app): State<Arc<AppState>>,
    Json(req): Json<MediaPlayReq>,
) -> Response {
    let has_proj = req.projection.is_some()
        || req.scale.is_some()
        || req.yaw_deg.is_some()
        || req.pitch_deg.is_some()
        || req.ambient_fill.is_some()
        || req.mirror.is_some()
        || req.gamma.is_some()
        || req.brightness.is_some()
        || req.saturation.is_some();
    let proj = has_proj.then(|| crate::media_player::ProjectionSettings {
        projection: req
            .projection
            .unwrap_or(crate::sources::stream::ProjectionMode::Window),
        scale: req.scale.unwrap_or(1.0),
        yaw_deg: req.yaw_deg.unwrap_or(0.0),
        pitch_deg: req.pitch_deg.unwrap_or(0.0),
        ambient_fill: req.ambient_fill.unwrap_or(true),
        mirror: req.mirror.unwrap_or(false),
        gamma: req.gamma.unwrap_or(1.0),
        brightness: req.brightness.unwrap_or(1.0),
        saturation: req.saturation.unwrap_or(1.0),
    });
    match app
        .media_player
        .play_item(&app, &req.item_id, req.device_id.as_deref(), proj)
        .await
    {
        Ok(pb) => (StatusCode::OK, Json(pb)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaProjectionPatchReq {
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    projection: Option<crate::sources::stream::ProjectionMode>,
    #[serde(default)]
    scale: Option<f32>,
    #[serde(default)]
    yaw_deg: Option<f32>,
    #[serde(default)]
    pitch_deg: Option<f32>,
    #[serde(default)]
    ambient_fill: Option<bool>,
    #[serde(default)]
    mirror: Option<bool>,
    #[serde(default)]
    gamma: Option<f32>,
    #[serde(default)]
    brightness: Option<f32>,
    #[serde(default)]
    saturation: Option<f32>,
}

pub async fn patch_media_projection(
    State(app): State<Arc<AppState>>,
    Json(req): Json<MediaProjectionPatchReq>,
) -> Response {
    let mut proj = app.media_player.playback_state().projection;
    if let Some(p) = req.projection {
        proj.projection = p;
    }
    if let Some(s) = req.scale {
        proj.scale = s;
    }
    if let Some(y) = req.yaw_deg {
        proj.yaw_deg = y;
    }
    if let Some(p) = req.pitch_deg {
        proj.pitch_deg = p;
    }
    if let Some(a) = req.ambient_fill {
        proj.ambient_fill = a;
    }
    if let Some(m) = req.mirror {
        proj.mirror = m;
    }
    if let Some(g) = req.gamma {
        proj.gamma = g;
    }
    if let Some(b) = req.brightness {
        proj.brightness = b;
    }
    if let Some(sat) = req.saturation {
        proj.saturation = sat;
    }
    match app
        .media_player
        .update_projection(&app, req.device_id.as_deref(), proj)
        .await
    {
        Ok(pb) => (StatusCode::OK, Json(pb)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStopReq {
    #[serde(default)]
    device_id: Option<String>,
}

pub async fn post_media_stop(
    State(app): State<Arc<AppState>>,
    Json(req): Json<MediaStopReq>,
) -> Response {
    match app.media_player.stop(&app, req.device_id.as_deref()).await {
        Ok(pb) => (StatusCode::OK, Json(pb)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn delete_media_library_item(
    State(app): State<Arc<AppState>>,
    Path(item_id): Path<String>,
) -> Response {
    match app.media_player.delete_item(&app, &item_id).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn get_media_library_thumb(
    State(app): State<Arc<AppState>>,
    Path(item_id): Path<String>,
) -> Response {
    let Some((bytes, mime)) = app.media_player.read_thumb(&item_id) else {
        return err_resp(StatusCode::NOT_FOUND, "thumbnail not found");
    };
    ([(header::CONTENT_TYPE, mime)], bytes).into_response()
}

struct ChildStdoutStream {
    child: tokio::process::Child,
    stdout: tokio::process::ChildStdout,
    buf: Vec<u8>,
}

impl futures_core::Stream for ChildStdoutStream {
    type Item = Result<Vec<u8>, std::io::Error>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        use tokio::io::AsyncRead;
        let this = &mut *self;
        let mut read_buf = tokio::io::ReadBuf::new(&mut this.buf);
        match std::pin::Pin::new(&mut this.stdout).poll_read(cx, &mut read_buf) {
            std::task::Poll::Pending => std::task::Poll::Pending,
            std::task::Poll::Ready(Err(e)) => std::task::Poll::Ready(Some(Err(e))),
            std::task::Poll::Ready(Ok(())) => {
                let n = read_buf.filled().len();
                if n == 0 {
                    let _ = this.child.start_kill();
                    std::task::Poll::Ready(None)
                } else {
                    std::task::Poll::Ready(Some(Ok(read_buf.filled().to_vec())))
                }
            }
        }
    }
}

pub async fn get_media_player_audio(State(app): State<Arc<AppState>>) -> Response {
    let mut child = match app.media_player.spawn_audio_child().await {
        Ok(c) => c,
        Err(e) => return err_resp(StatusCode::NOT_FOUND, format!("{e:#}")),
    };
    let Some(stdout) = child.stdout.take() else {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, "missing audio stdout");
    };
    let stream = ChildStdoutStream {
        child,
        stdout,
        buf: vec![0u8; 8192],
    };
    let body = Body::from_stream(stream);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "audio/mpeg")
        .header(header::CACHE_CONTROL, "no-store")
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
