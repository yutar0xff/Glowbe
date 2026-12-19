//! Integration tests for Glowbe v2 HTTP REST, Snapshot PNG, MCP, and GB2B ingest.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};

use glowbe_runtime::audio::AudioEngine;
use glowbe_runtime::config::Config;
use glowbe_runtime::devices::{DeviceKind, DeviceRecord, DeviceRegistry, PixelFormat};
use glowbe_runtime::engine::app::AppState;
use glowbe_runtime::protocol::{
    handle_gb2b_packet, GB2B_MAGIC, GB2B_SIGNAL_BATCH, GB2B_STREAM_LED_RGB,
};
use glowbe_runtime::transport::http;

fn test_app() -> Arc<AppState> {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let compiled_dir = repo_root.join("assets/compiled");
    let tmp = std::env::temp_dir().join(format!("glowbe-int-{}", uuid::Uuid::now_v7().simple()));
    std::fs::create_dir_all(&tmp).unwrap();

    let devices_path = tmp.join("devices.json");
    let mut reg = DeviceRegistry::load_or_seed(devices_path, &compiled_dir).unwrap();
    let v_id = reg
        .devices()
        .iter()
        .find(|d| d.kind == DeviceKind::Virtual)
        .map(|d| d.id.clone())
        .unwrap_or_else(|| {
            let rec = DeviceRecord {
                id: "01900000-0000-7000-8000-000000000099".into(),
                display_name: "Test Virtual".into(),
                kind: DeviceKind::Virtual,
                device_uid: None,
                esp_ip: None,
                mdns_hostname: None,
                layout_id: "geodesic-2v-60".into(),
                output_fps: 60,
                pixel_format: PixelFormat::Rgb888,
                low_latency: true,
                master_brightness: 1.0,
                front_yaw_deg: 0.0,
                led_gamma: 1.0,
                color_balance: [1.0, 1.0, 1.0],
            };
            reg.upsert(rec.clone(), &compiled_dir).unwrap();
            rec.id
        });
    let _ = v_id;

    let cfg = Config {
        output: Default::default(),
        server: Default::default(),
        ingest: Default::default(),
        assets: Default::default(),
        audio: Default::default(),
        defaults: Default::default(),
    };

    AppState::init(
        cfg,
        reg,
        repo_root,
        compiled_dir,
        tmp.join("media_library"),
        None,
        AudioEngine::new(),
    )
    .unwrap()
}

#[tokio::test]
async fn http_v2_mcp_and_snapshot_end_to_end() {
    let app = test_app();
    let router = http::router(Arc::clone(&app));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    // Wait a moment for the virtual device actor to tick at least once
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;

    let (st, body) = raw_http(&addr.to_string(), "GET", "/v2/catalog", None).await;
    assert_eq!(st, 200);
    let cat: Value = serde_json::from_slice(&body).unwrap();
    let emotions: Vec<&str> = cat["emotions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert_eq!(emotions.len(), 15);
    assert!(emotions.contains(&"love"));
    assert!(!emotions.contains(&"attentive"));
    assert!(!emotions.contains(&"curious"));
    assert_eq!(cat["shaderPresets"].as_array().unwrap().len(), 6);

    let (st, devs_body) = raw_http(&addr.to_string(), "GET", "/v2/devices", None).await;
    assert_eq!(st, 200);
    let devs_json: Value = serde_json::from_slice(&devs_body).unwrap();
    let v_id = devs_json["defaultDeviceId"].as_str().unwrap();

    let (st, patched) = raw_http(
        &addr.to_string(),
        "PATCH",
        &format!("/v2/devices/{v_id}"),
        Some(json!({
            "pixelFormat": "rgb565",
            "ledGamma": 1.15,
            "colorBalance": [1.0, 0.88, 0.76]
        })),
    )
    .await;
    assert_eq!(st, 200);
    let patched_json: Value = serde_json::from_slice(&patched).unwrap();
    assert_eq!(patched_json["devices"][0]["pixelFormat"], "rgb565");
    assert!((patched_json["devices"][0]["ledGamma"].as_f64().unwrap() - 1.15).abs() < 1e-6);

    let (st, _) = raw_http(
        &addr.to_string(),
        "POST",
        "/v2/devices/default/agent/state",
        Some(json!({ "state": "thinking", "theme": "agent" })),
    )
    .await;
    assert_eq!(st, 200);

    let (st, _) = raw_http(
        &addr.to_string(),
        "POST",
        "/v2/devices/default/agent/express",
        Some(json!({ "emotion": "love", "palette": "cobalt" })),
    )
    .await;
    assert_eq!(st, 200);

    for removed in ["attentive", "curious"] {
        let (st, _) = raw_http(
            &addr.to_string(),
            "POST",
            "/v2/devices/default/agent/express",
            Some(json!({ "emotion": removed })),
        )
        .await;
        assert_ne!(st, 200, "removed emotion {removed} must be rejected");
    }

    let (st, _) = raw_http(
        &addr.to_string(),
        "POST",
        "/v2/devices/default/agent/express",
        Some(json!({ "emotion": "happy", "palette": "mint", "lookYawDeg": 15 })),
    )
    .await;
    assert_eq!(st, 200);

    let (st, _) = raw_http(
        &addr.to_string(),
        "POST",
        "/v2/devices/default/shader",
        Some(json!({ "id": "bg-shader", "z": -10, "codeOrPreset": "aurora-borealis" })),
    )
    .await;
    assert_eq!(st, 200);

    let (st, _) = raw_http(
        &addr.to_string(),
        "POST",
        "/v2/devices/default/canvas",
        Some(json!({
            "id": "hud",
            "z": 200,
            "primitives": [
                { "kind": "progressRing", "pitchDeg": 60, "progress": 0.7, "thicknessDeg": 8, "activeColor": "#38bdf8" }
            ]
        })),
    )
    .await;
    assert_eq!(st, 200);

    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    let (st, png) = raw_http(
        &addr.to_string(),
        "GET",
        "/v2/devices/default/snapshot.png",
        None,
    )
    .await;
    assert_eq!(st, 200);
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");

    // MCP initialize -> tools/list -> tools/call glowbe_get_snapshot
    let (st, init_raw) = raw_http(
        &addr.to_string(),
        "POST",
        "/mcp",
        Some(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} })),
    )
    .await;
    assert_eq!(st, 200);
    let init_val: Value = serde_json::from_slice(&init_raw).unwrap();
    assert_eq!(init_val["result"]["serverInfo"]["name"], "glowbe-v2");

    let (st, snap_raw) = raw_http(
        &addr.to_string(),
        "POST",
        "/mcp",
        Some(json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "glowbe_get_snapshot", "arguments": {} }
        })),
    )
    .await;
    assert_eq!(st, 200);
    let snap_val: Value = serde_json::from_slice(&snap_raw).unwrap();
    assert_eq!(snap_val["result"]["content"][0]["type"], "image");
    assert_eq!(snap_val["result"]["content"][0]["mimeType"], "image/png");

    // GB2B signal batch & raw LED stream ingest
    let mut sig_pkt = Vec::new();
    sig_pkt.extend_from_slice(&GB2B_MAGIC);
    sig_pkt.push(GB2B_SIGNAL_BATCH);
    sig_pkt.extend_from_slice(&1u16.to_le_bytes());
    let sname = b"speech.level";
    sig_pkt.push(sname.len() as u8);
    sig_pkt.extend_from_slice(sname);
    sig_pkt.extend_from_slice(&0.85f32.to_le_bytes());
    handle_gb2b_packet(&app, None, &sig_pkt).unwrap();
    let h = app.resolve_device(None).unwrap();
    assert!((h.signals.snapshot().speech_level - 0.85).abs() < 1e-4);

    let mut led_pkt = Vec::new();
    led_pkt.extend_from_slice(&GB2B_MAGIC);
    led_pkt.push(GB2B_STREAM_LED_RGB);
    led_pkt.push(7);
    led_pkt.extend_from_slice(b"default");
    led_pkt.extend(vec![200u8; 1260 * 3]);
    handle_gb2b_packet(&app, None, &led_pkt).unwrap();
    assert!(app.stream_hub.latest("default").is_some());
}

async fn raw_http(
    host_port: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Vec<u8>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(host_port).await.unwrap();
    let payload = body
        .map(|v| serde_json::to_vec(&v).unwrap())
        .unwrap_or_default();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n");
    if !payload.is_empty() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    if !payload.is_empty() {
        stream.write_all(&payload).await.unwrap();
    }
    stream.flush().await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = std::str::from_utf8(&raw[..split]).unwrap();
    let status: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, raw[split + 4..].to_vec())
}
