//! WebSocket `/v2/ws`: JSON-RPC 2.0 + `GB2B` binary stream/audio/preview multiplexing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::engine::actor::RuntimeEvent;
use crate::engine::app::AppState;
use crate::protocol::{
    dispatch_control, handle_gb2b_packet, ControlRequest, GB2B_MAGIC, GB2B_PREVIEW_FRAME,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsQuery {
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
}

pub async fn ws_upgrade(
    ws: WebSocketUpgrade,
    Query(q): Query<WsQuery>,
    State(app): State<Arc<AppState>>,
) -> impl IntoResponse {
    let device_id = q
        .device_id
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| app.default_device_id());
    let owner = q
        .owner
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("ws-{}", uuid::Uuid::new_v4().simple()));
    ws.on_upgrade(move |socket| ws_session(socket, app, device_id, owner))
}

async fn ws_session(mut socket: WebSocket, app: Arc<AppState>, device_id: String, owner: String) {
    let handle = match app.resolve_device(Some(&device_id)) {
        Ok(h) => h,
        Err(e) => {
            let _ = socket
                .send(Message::Text(json!({ "error": e }).to_string().into()))
                .await;
            return;
        }
    };

    let preview_sub = Arc::new(AtomicBool::new(false));
    let events_sub = Arc::new(AtomicBool::new(false));
    let mut preview_rx = handle.preview_rx.clone();
    let mut events_rx = app.events_tx.subscribe();
    let mut audio_ingested = false;

    loop {
        tokio::select! {
            res = preview_rx.changed(), if preview_sub.load(Ordering::Relaxed) => {
                if res.is_err() {
                    break;
                }
                let frame = preview_rx.borrow_and_update().clone();
                let mut buf = Vec::with_capacity(11 + frame.srgb.len());
                buf.extend_from_slice(&GB2B_MAGIC);
                buf.push(GB2B_PREVIEW_FRAME);
                buf.extend_from_slice(&(frame.seq as u32).to_le_bytes());
                buf.extend_from_slice(&frame.led_count.to_le_bytes());
                buf.extend_from_slice(&frame.srgb);
                if socket.send(Message::Binary(buf.into())).await.is_err() {
                    break;
                }
            }
            res = events_rx.recv(), if events_sub.load(Ordering::Relaxed) => {
                match res {
                    Ok(ev) => {
                        let ev_device = match &ev {
                            RuntimeEvent::SceneChanged { device_id, .. } => device_id,
                            RuntimeEvent::LayerExpired { device_id, .. } => device_id,
                            RuntimeEvent::CueCompleted { device_id, .. } => device_id,
                            RuntimeEvent::TelemetryUpdated { device_id, .. } => device_id,
                            RuntimeEvent::DeviceInput { device_id, .. } => device_id,
                        };
                        if ev_device == &handle.id {
                            if let Ok(txt) = serde_json::to_string(&json!({ "jsonrpc": "2.0", "method": "event", "params": ev })) {
                                if socket.send(Message::Text(txt.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            maybe_msg = socket.recv() => {
                let Some(Ok(msg)) = maybe_msg else {
                    break;
                };
                match msg {
                    Message::Text(text) => {
                        if let Some(reply) = handle_rpc_text(
                            &app,
                            &handle.id,
                            &owner,
                            &text,
                            &preview_sub,
                            &events_sub,
                        ).await {
                            if socket.send(Message::Text(reply.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Message::Binary(bytes) => {
                        if bytes.len() >= 5 && bytes[4] == crate::protocol::GB2B_AUDIO_PCM {
                            audio_ingested = true;
                        }
                        if let Err(e) = handle_gb2b_packet(&app, Some(&handle.id), &bytes) {
                            let err = json!({ "jsonrpc": "2.0", "error": { "code": -32602, "message": e } });
                            let _ = socket.send(Message::Text(err.to_string().into())).await;
                        }
                    }
                    Message::Ping(p) => {
                        if socket.send(Message::Pong(p)).await.is_err() {
                            break;
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        }
    }

    if audio_ingested {
        app.audio.end_ingest();
    }
    handle.remove_disconnected_owner(&owner);
}

async fn handle_rpc_text(
    app: &Arc<AppState>,
    default_device_id: &str,
    owner: &str,
    text: &str,
    preview_sub: &Arc<AtomicBool>,
    events_sub: &Arc<AtomicBool>,
) -> Option<String> {
    let val: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return Some(
                json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                })
                .to_string(),
            );
        }
    };
    let id = val.get("id").cloned();
    let method = val.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = val.get("params").cloned().unwrap_or_else(|| json!({}));

    let result: Result<Value, String> = match method {
        "ping" => Ok(json!({ "pong": true })),
        "subscribe" => {
            if let Some(p) = params.get("preview").and_then(|v| v.as_bool()) {
                preview_sub.store(p, Ordering::Relaxed);
            }
            if let Some(e) = params.get("events").and_then(|v| v.as_bool()) {
                events_sub.store(e, Ordering::Relaxed);
            }
            Ok(json!({
                "preview": preview_sub.load(Ordering::Relaxed),
                "events": events_sub.load(Ordering::Relaxed),
            }))
        }
        _ => {
            let mut merged_params = params;
            if let Value::Object(ref mut m) = merged_params {
                if !m.contains_key("deviceId") {
                    m.insert(
                        "deviceId".into(),
                        Value::String(default_device_id.to_string()),
                    );
                }
            }
            let rpc_obj = json!({ "method": method, "params": merged_params });
            match serde_json::from_value::<ControlRequest>(rpc_obj) {
                Ok(req) => dispatch_control(app, req, owner).await,
                Err(e) => Err(format!("invalid params for '{method}': {e}")),
            }
        }
    };

    let id = id?;
    let resp = match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err(msg) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": msg } })
        }
    };
    Some(resp.to_string())
}
