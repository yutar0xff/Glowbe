//! ESP32 Wire v2 uplink listener (HELLO / STATUS / INPUT_EVENT) and discovery cache.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::net::UdpSocket;
use tracing::{debug, info, warn};

use crate::device::wire_v2::{self, format_uid, SensorKind, WireUplink};
use crate::engine::app::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredV2Device {
    pub device_uid: String,
    pub ip: String,
    pub layout_id: String,
    pub layout_hash: u32,
    pub led_count: u16,
    pub max_fps: u16,
    pub caps_mask: u32,
    pub fw_version: String,
    pub last_seen_ms_ago: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registered_device_id: Option<String>,
}

#[derive(Debug, Clone)]
struct DiscoveredEntry {
    device_uid: String,
    ip: String,
    layout_id: String,
    layout_hash: u32,
    led_count: u16,
    max_fps: u16,
    caps_mask: u32,
    fw_version: String,
    last_seen: Instant,
}

#[derive(Default)]
pub struct DiscoveryCache {
    entries: RwLock<HashMap<String, DiscoveredEntry>>,
}

impl DiscoveryCache {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn record_hello(&self, addr: SocketAddr, h: &wire_v2::HelloPacket) {
        let uid = format_uid(h.device_uid);
        let entry = DiscoveredEntry {
            device_uid: uid.clone(),
            ip: addr.ip().to_string(),
            layout_id: h.layout_id.clone(),
            layout_hash: h.layout_hash,
            led_count: h.led_count,
            max_fps: h.max_fps,
            caps_mask: h.caps_mask,
            fw_version: format!("{}.{}", h.fw_major, h.fw_minor),
            last_seen: Instant::now(),
        };
        if let Ok(mut g) = self.entries.write() {
            g.insert(uid, entry);
        }
    }

    pub fn list(&self, app: &AppState) -> Vec<DiscoveredV2Device> {
        let now = Instant::now();
        let reg = app.registry_snapshot().ok();
        let Ok(g) = self.entries.read() else {
            return Vec::new();
        };
        g.values()
            .filter(|e| now.saturating_duration_since(e.last_seen) < Duration::from_secs(60))
            .map(|e| {
                let registered_device_id = reg.as_ref().and_then(|r| {
                    r.devices()
                        .iter()
                        .find(|d| {
                            d.device_uid.as_deref() == Some(&e.device_uid)
                                || d.esp_ip_host() == Some(e.ip.as_str())
                        })
                        .map(|d| d.id.clone())
                });
                DiscoveredV2Device {
                    device_uid: e.device_uid.clone(),
                    ip: e.ip.clone(),
                    layout_id: e.layout_id.clone(),
                    layout_hash: e.layout_hash,
                    led_count: e.led_count,
                    max_fps: e.max_fps,
                    caps_mask: e.caps_mask,
                    fw_version: e.fw_version.clone(),
                    last_seen_ms_ago: now.saturating_duration_since(e.last_seen).as_millis() as u64,
                    registered_device_id,
                }
            })
            .collect()
    }
}

pub async fn run_uplink_listener(port: u16, app: Arc<AppState>) {
    let bind_addr = format!("0.0.0.0:{port}");
    let sock = match UdpSocket::bind(&bind_addr).await {
        Ok(s) => s,
        Err(e) => {
            warn!("uplink bind {bind_addr} failed: {e}");
            return;
        }
    };
    info!("wire v2 uplink listening on {bind_addr}");
    let mut buf = [0u8; 512];
    loop {
        match sock.recv_from(&mut buf).await {
            Ok((n, from)) => {
                let Some(pkt) = wire_v2::parse_uplink(&buf[..n]) else {
                    continue;
                };
                match pkt {
                    WireUplink::Hello(hello) => {
                        app.discovered.record_hello(from, &hello);
                        let uid = format_uid(hello.device_uid);
                        if let Some(handle) =
                            app.find_device_by_uid_or_ip(&uid, &from.ip().to_string())
                        {
                            handle.apply_hello(from, hello);
                        }
                    }
                    WireUplink::Status(st) => {
                        let uid = format_uid(st.device_uid);
                        if let Some(handle) =
                            app.find_device_by_uid_or_ip(&uid, &from.ip().to_string())
                        {
                            handle.apply_status(from, st);
                        } else {
                            debug!(from = %from, uid = %uid, "STATUS from unregistered ESP");
                        }
                    }
                    WireUplink::InputEvent(ev) => {
                        let uid = format_uid(ev.device_uid);
                        if let Some(handle) =
                            app.find_device_by_uid_or_ip(&uid, &from.ip().to_string())
                        {
                            handle_input_event(&handle, &ev);
                        }
                    }
                }
            }
            Err(e) => {
                warn!("uplink recv: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

fn handle_input_event(handle: &crate::engine::actor::DeviceHandle, ev: &wire_v2::InputEventPacket) {
    // Route raw sensor payloads into SignalBus + emit RuntimeEvent
    let payload_json = match ev.sensor_kind {
        SensorKind::Button => {
            let pressed = ev.payload.first().copied().unwrap_or(0) != 0;
            handle
                .signals
                .set("button.pressed", if pressed { 1.0 } else { 0.0 }, None);
            serde_json::json!({ "pressed": pressed })
        }
        SensorKind::Touch if ev.payload.len() >= 8 => {
            let active = ev.payload[0] != 0;
            let yaw = f32::from_le_bytes(ev.payload[1..5].try_into().unwrap_or([0; 4]));
            let pitch = f32::from_le_bytes(
                ev.payload[5..9.min(ev.payload.len())]
                    .try_into()
                    .unwrap_or([0; 4]),
            );
            handle
                .signals
                .set("touch.active", if active { 1.0 } else { 0.0 }, Some(2.0));
            handle.signals.set("touch.yaw", yaw, None);
            handle.signals.set("touch.pitch", pitch, None);
            serde_json::json!({ "active": active, "yawDeg": yaw, "pitchDeg": pitch })
        }
        SensorKind::Imu if ev.payload.len() >= 12 => {
            let yaw = f32::from_le_bytes(ev.payload[0..4].try_into().unwrap_or([0; 4]));
            let pitch = f32::from_le_bytes(ev.payload[4..8].try_into().unwrap_or([0; 4]));
            let roll = f32::from_le_bytes(ev.payload[8..12].try_into().unwrap_or([0; 4]));
            handle.signals.set("imu.yaw", yaw, None);
            handle.signals.set("imu.pitch", pitch, None);
            handle.signals.set("imu.roll", roll, None);
            serde_json::json!({ "yawDeg": yaw, "pitchDeg": pitch, "rollDeg": roll })
        }
        SensorKind::AmbientLight if ev.payload.len() >= 4 => {
            let lux = f32::from_le_bytes(ev.payload[0..4].try_into().unwrap_or([0; 4]));
            handle.signals.set("ambient.lux", lux, None);
            serde_json::json!({ "lux": lux })
        }
        _ => {
            serde_json::json!({ "rawHex": ev.payload.iter().map(|b| format!("{b:02x}")).collect::<String>() })
        }
    };

    handle.emit_input_event(ev.sensor_kind.as_str().to_string(), payload_json);
}
