//! Model Context Protocol (MCP) server over Streamable HTTP (`POST /mcp`) and stdio.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use base64::Engine;
use serde_json::{json, Value};

use crate::engine::app::AppState;
use crate::engine::snapshot::SnapshotView;
use crate::protocol::{
    build_catalog, build_device_list, dispatch_control, render_device_snapshot, ControlRequest,
};

pub async fn mcp_http_handler(
    State(app): State<Arc<AppState>>,
    Json(req): Json<Value>,
) -> impl IntoResponse {
    match handle_mcp_jsonrpc(&app, &req).await {
        Some(resp) => (StatusCode::OK, Json(resp)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

pub async fn handle_mcp_jsonrpc(app: &Arc<AppState>, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    if method.starts_with("notifications/") && id.is_none() {
        return None;
    }

    let result: Result<Value, (i32, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {
                "tools": { "listChanged": false },
                "resources": { "subscribe": false, "listChanged": false }
            },
            "serverInfo": {
                "name": "glowbe-v2",
                "version": env!("CARGO_PKG_VERSION")
            },
            "instructions": "Glowbe is a 3D spherical LED display. Use glowbe_set_agent_state / glowbe_express for embodiment, glowbe_run_shader or glowbe_draw_canvas for generative/structured visuals, and glowbe_get_snapshot to visually inspect your rendered output."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": mcp_tools_schema() })),
        "tools/call" => call_mcp_tool(app, &params).await.map_err(|e| (-32000, e)),
        "resources/list" => Ok(json!({ "resources": mcp_resources_list(app) })),
        "resources/read" => read_mcp_resource(app, &params)
            .await
            .map_err(|e| (-32000, e)),
        other => Err((-32601, format!("method not found: {other}"))),
    };

    let id = id?;
    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err((code, msg)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } })
        }
    })
}

async fn call_mcp_tool(app: &Arc<AppState>, params: &Value) -> Result<Value, String> {
    let name = params
        .get("name")
        .and_then(|n| n.as_str())
        .ok_or_else(|| "missing tool name".to_string())?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    if name == "glowbe_get_snapshot" {
        let device_id = args.get("deviceId").and_then(|v| v.as_str());
        let view = args
            .get("view")
            .and_then(|v| v.as_str())
            .map(SnapshotView::parse)
            .unwrap_or(SnapshotView::Front);
        let yaw = args
            .get("yawOffsetDeg")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0) as f32;
        let png = render_device_snapshot(app, device_id, view, yaw)?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        return Ok(json!({
            "content": [
                {
                    "type": "image",
                    "data": b64,
                    "mimeType": "image/png"
                }
            ],
            "isError": false
        }));
    }

    let req: ControlRequest = match name {
        "glowbe_list_devices" => ControlRequest::DeviceList,
        "glowbe_get_scene" => serde_json::from_value(json!({
            "method": "scene.get",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_set_agent_state" => serde_json::from_value(json!({
            "method": "agent.setState",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_express" => serde_json::from_value(json!({
            "method": "agent.express",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_look_at" => {
            let yaw = args.get("yawDeg").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let pitch = args.get("pitchDeg").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let device_id = args.get("deviceId").cloned().unwrap_or(Value::Null);
            serde_json::from_value(json!({
                "method": "layer.patch",
                "params": {
                    "deviceId": device_id,
                    "patch": {
                        "id": "agent.base",
                        "sourcePatch": {
                            "lookYawDeg": yaw,
                            "lookPitchDeg": pitch
                        }
                    }
                }
            }))
            .map_err(|e| e.to_string())?
        }
        "glowbe_notify" => serde_json::from_value(json!({
            "method": "agent.notify",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_run_shader" => serde_json::from_value(json!({
            "method": "shader.run",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_draw_canvas" => serde_json::from_value(json!({
            "method": "canvas.draw",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_upsert_layer" => serde_json::from_value(json!({
            "method": "layer.upsert",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_remove_layer" => serde_json::from_value(json!({
            "method": "layer.remove",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_run_cue" => serde_json::from_value(json!({
            "method": "cue.run",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        "glowbe_set_signals" => serde_json::from_value(json!({
            "method": "signal.set",
            "params": args
        }))
        .map_err(|e| e.to_string())?,
        other => return Err(format!("unknown tool: {other}")),
    };

    match dispatch_control(app, req, "mcp").await {
        Ok(val) => Ok(json!({
            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val).unwrap_or_default() }],
            "isError": false
        })),
        Err(e) => Ok(json!({
            "content": [{ "type": "text", "text": format!("error: {e}") }],
            "isError": true
        })),
    }
}

fn mcp_resources_list(app: &AppState) -> Vec<Value> {
    let mut resources = vec![
        json!({
            "uri": "glowbe://devices",
            "name": "Glowbe Devices & Coverage",
            "description": "Registered physical & virtual spherical displays with LED geometry bounds",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "glowbe://catalog",
            "name": "Glowbe Expression & Shader Catalog",
            "description": "Supported emotions, palettes, agent states, themes, and shader presets",
            "mimeType": "application/json"
        }),
    ];
    for h in app.devices_ordered() {
        let rec = h.record_snapshot();
        resources.push(json!({
            "uri": format!("glowbe://devices/{}/scene", rec.id),
            "name": format!("{} Scene", rec.display_name),
            "mimeType": "application/json"
        }));
        resources.push(json!({
            "uri": format!("glowbe://devices/{}/snapshot", rec.id),
            "name": format!("{} Snapshot PNG", rec.display_name),
            "mimeType": "image/png"
        }));
    }
    resources
}

async fn read_mcp_resource(app: &Arc<AppState>, params: &Value) -> Result<Value, String> {
    let uri = params
        .get("uri")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing uri".to_string())?;

    if uri == "glowbe://devices" {
        let payload = build_device_list(app);
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
            }]
        }));
    }
    if uri == "glowbe://catalog" {
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&build_catalog()).unwrap_or_default()
            }]
        }));
    }
    if let Some(rest) = uri.strip_prefix("glowbe://devices/") {
        if let Some(dev_id) = rest.strip_suffix("/scene") {
            let id_opt = (dev_id != "default").then_some(dev_id);
            let h = app.resolve_device(id_opt)?;
            let scene = h.get_scene().await?;
            return Ok(json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": serde_json::to_string_pretty(&scene).unwrap_or_default()
                }]
            }));
        }
        if let Some(dev_id) = rest.strip_suffix("/snapshot") {
            let id_opt = (dev_id != "default").then_some(dev_id);
            let png = render_device_snapshot(app, id_opt, SnapshotView::Front, 0.0)?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
            return Ok(json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "image/png",
                    "blob": b64
                }]
            }));
        }
    }
    Err(format!("unknown resource uri: {uri}"))
}

fn mcp_tools_schema() -> Vec<Value> {
    vec![
        json!({
            "name": "glowbe_list_devices",
            "description": "List all virtual and physical Glowbe spherical displays, including LED count, angular pitch, and visible elevation range.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "glowbe_get_scene",
            "description": "Get active Z-ordered layers, telemetry, and device metadata.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "deviceId": { "type": "string", "description": "Optional device UUID; omits to use default device" }
                }
            }
        }),
        json!({
            "name": "glowbe_set_agent_state",
            "description": "Set the high-level AI agent operational state on the sphere (idle, listening, thinking, working, speaking, waiting, success, warning, error, sleeping).",
            "inputSchema": {
                "type": "object",
                "required": ["state"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "state": { "type": "string", "enum": crate::agent::AgentStateKind::ALL.iter().map(|s| s.as_str()).collect::<Vec<_>>() },
                    "theme": { "type": "string", "enum": ["agent", "orb"] },
                    "palette": { "type": "string", "enum": crate::sources::avatar::AvatarPalette::ALL.iter().map(|p| p.as_str()).collect::<Vec<_>>() },
                    "message": { "type": "string", "description": "Optional short scrolling message" },
                    "progress": { "type": "number", "minimum": 0, "maximum": 1 },
                    "ttlMs": { "type": "integer", "minimum": 100 }
                }
            }
        }),
        json!({
            "name": "glowbe_express",
            "description": "Express an AI agent avatar emotion and optional gaze direction.",
            "inputSchema": {
                "type": "object",
                "required": ["emotion"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "emotion": { "type": "string", "enum": crate::sources::avatar::AvatarEmotion::ALL.iter().map(|e| e.as_str()).collect::<Vec<_>>() },
                    "palette": { "type": "string", "enum": crate::sources::avatar::AvatarPalette::ALL.iter().map(|p| p.as_str()).collect::<Vec<_>>() },
                    "lookYawDeg": { "type": "number", "minimum": -55, "maximum": 55 },
                    "lookPitchDeg": { "type": "number", "minimum": -40, "maximum": 40 }
                }
            }
        }),
        json!({
            "name": "glowbe_look_at",
            "description": "Direct the avatar's eyes and head toward a direction in degrees (yaw -55..55, pitch -40..40).",
            "inputSchema": {
                "type": "object",
                "required": ["yawDeg", "pitchDeg"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "yawDeg": { "type": "number" },
                    "pitchDeg": { "type": "number" }
                }
            }
        }),
        json!({
            "name": "glowbe_notify",
            "description": "Show a non-destructive transient geodesic ring + optional text notification overlay that auto-expires.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "deviceId": { "type": "string" },
                    "message": { "type": "string" },
                    "level": { "type": "string", "enum": ["info","success","warning","error"] },
                    "ttlMs": { "type": "integer", "default": 4500 }
                }
            }
        }),
        json!({
            "name": "glowbe_run_shader",
            "description": "Compile and run a spherical shader program (GLSL-like expression returning vec3 linear RGB or preset id like 'aurora-borealis', 'solar-plasma', 'ocean-calm', 'thinking-vortex', 'earth-daynight', 'audio-nebula'). Uniforms: dir(vec3), x,y,z, u,v, az, el, t, pitch, rms, bass, mid, high, onset, speech, p0..p7. Functions: sin,cos,mix,smoothstep,clamp,hsv(h,s,v),noise3(p),fbm3(p),length,dot,cross.",
            "inputSchema": {
                "type": "object",
                "required": ["codeOrPreset"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "id": { "type": "string", "default": "shader" },
                    "z": { "type": "integer", "default": 0 },
                    "codeOrPreset": { "type": "string" },
                    "params": { "type": "array", "items": { "type": "number" }, "maxItems": 8 },
                    "ttlMs": { "type": "integer" }
                }
            }
        }),
        json!({
            "name": "glowbe_draw_canvas",
            "description": "Draw declarative spherical vector/SDF primitives (dot, ring, polyline, fillBand, progressRing, gradientCap) onto a layer.",
            "inputSchema": {
                "type": "object",
                "required": ["primitives"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "id": { "type": "string", "default": "canvas" },
                    "z": { "type": "integer", "default": 200 },
                    "background": { "type": "string" },
                    "backgroundAlpha": { "type": "number" },
                    "primitives": { "type": "array", "items": { "type": "object" } },
                    "ttlMs": { "type": "integer" }
                }
            }
        }),
        json!({
            "name": "glowbe_upsert_layer",
            "description": "Create or replace a composable scene layer with blend mode, transform, TTL lease, signal bindings, and any source.",
            "inputSchema": {
                "type": "object",
                "required": ["layer"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "layer": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "glowbe_remove_layer",
            "description": "Remove a layer by id with optional smooth fade-out.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "id": { "type": "string" },
                    "fadeOutMs": { "type": "integer" }
                }
            }
        }),
        json!({
            "name": "glowbe_run_cue",
            "description": "Schedule a timed sequence of layer/fx/avatar/signal actions executed on the runtime monotonic clock.",
            "inputSchema": {
                "type": "object",
                "required": ["cue"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "cue": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "glowbe_set_signals",
            "description": "Push named real-time signals into the SignalBus (e.g. speech.level, viseme.open, custom metrics).",
            "inputSchema": {
                "type": "object",
                "required": ["signals"],
                "properties": {
                    "deviceId": { "type": "string" },
                    "signals": { "type": "object", "additionalProperties": { "type": "number" } },
                    "decayPerSec": { "type": "number" }
                }
            }
        }),
        json!({
            "name": "glowbe_get_snapshot",
            "description": "Render and return a PNG image of the current spherical LED display so you can visually verify your output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "deviceId": { "type": "string" },
                    "view": { "type": "string", "enum": ["front", "equirect"], "default": "front" },
                    "yawOffsetDeg": { "type": "number", "default": 0 }
                }
            }
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_tools_schema_lists_13_tools() {
        let tools = mcp_tools_schema();
        assert_eq!(tools.len(), 13);
        assert!(tools.iter().any(|t| t["name"] == "glowbe_get_snapshot"));
        assert!(tools.iter().any(|t| t["name"] == "glowbe_run_shader"));
        let express = tools
            .iter()
            .find(|t| t["name"] == "glowbe_express")
            .unwrap();
        let emotions: Vec<&str> = express["inputSchema"]["properties"]["emotion"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert_eq!(emotions.len(), 15);
        assert!(emotions.contains(&"love"));
        assert!(!emotions.contains(&"attentive"));
        assert!(!emotions.contains(&"curious"));
        let palettes = express["inputSchema"]["properties"]["palette"]["enum"]
            .as_array()
            .unwrap();
        assert_eq!(palettes.len(), 10);
    }
}
