//! Pure-Rust OSC 1.0 UDP receiver routing DAW / TouchDesigner / Max messages into SignalBus & Scenes.

use std::sync::Arc;
use std::time::Duration;

use tokio::net::UdpSocket;
use tracing::{info, warn};

use crate::agent::{AgentStateKind, SetAgentStateArgs};
use crate::engine::app::AppState;
use crate::sources::avatar::AvatarEmotion;
use crate::sources::fx::{FxKind, FxPulseSpec};

#[derive(Debug, Clone, PartialEq)]
pub enum OscArg {
    Int(i32),
    Float(f32),
    String(String),
}

impl OscArg {
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Self::Float(f) => Some(*f),
            Self::Int(i) => Some(*i as f32),
            Self::String(s) => s.parse().ok(),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

pub fn parse_osc_packet(pkt: &[u8]) -> Option<(String, Vec<OscArg>)> {
    if pkt.starts_with(b"#bundle") {
        return None;
    }
    let (addr, mut pos) = read_osc_string(pkt, 0)?;
    if !addr.starts_with('/') {
        return None;
    }
    let (tags, next) = read_osc_string(pkt, pos)?;
    pos = next;
    let mut args = Vec::new();
    for ch in tags.chars().skip_while(|&c| c == ',') {
        match ch {
            'i' => {
                if pos + 4 > pkt.len() {
                    break;
                }
                let v = i32::from_be_bytes(pkt[pos..pos + 4].try_into().ok()?);
                pos += 4;
                args.push(OscArg::Int(v));
            }
            'f' => {
                if pos + 4 > pkt.len() {
                    break;
                }
                let v = f32::from_be_bytes(pkt[pos..pos + 4].try_into().ok()?);
                pos += 4;
                args.push(OscArg::Float(v));
            }
            's' => {
                let (s, n) = read_osc_string(pkt, pos)?;
                pos = n;
                args.push(OscArg::String(s));
            }
            'T' => args.push(OscArg::Int(1)),
            'F' => args.push(OscArg::Int(0)),
            _ => break,
        }
    }
    Some((addr, args))
}

fn read_osc_string(buf: &[u8], start: usize) -> Option<(String, usize)> {
    let mut end = start;
    while end < buf.len() && buf[end] != 0 {
        end += 1;
    }
    if end >= buf.len() {
        return None;
    }
    let s = std::str::from_utf8(&buf[start..end]).ok()?.to_string();
    let padded = ((end + 1) + 3) & !3;
    Some((s, padded.min(buf.len())))
}

pub async fn run_osc_server(port: u16, app: Arc<AppState>) {
    let bind_addr = format!("0.0.0.0:{port}");
    let sock = match UdpSocket::bind(&bind_addr).await {
        Ok(s) => s,
        Err(e) => {
            warn!("OSC bind {bind_addr} failed: {e}");
            return;
        }
    };
    info!("OSC server listening on {bind_addr}");
    let mut buf = [0u8; 2048];
    loop {
        match sock.recv_from(&mut buf).await {
            Ok((n, _from)) => {
                if let Some((addr, args)) = parse_osc_packet(&buf[..n]) {
                    handle_osc_message(&app, &addr, &args).await;
                }
            }
            Err(e) => {
                warn!("OSC recv: {e}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

async fn handle_osc_message(app: &Arc<AppState>, addr: &str, args: &[OscArg]) {
    let Ok(handle) = app.resolve_device(None) else {
        return;
    };
    if let Some(sig_name) = addr.strip_prefix("/glowbe/signal/") {
        if let Some(val) = args.first().and_then(OscArg::as_f32) {
            let normalized = sig_name.replace('/', ".");
            handle.signals.set(&normalized, val, None);
            handle.wake_render();
        }
        return;
    }
    match addr {
        "/glowbe/brightness" => {
            if let Some(v) = args.first().and_then(OscArg::as_f32) {
                let _ = handle.set_brightness(f64::from(v));
            }
        }
        "/glowbe/agent/state" => {
            if let Some(s) = args
                .first()
                .and_then(OscArg::as_str)
                .and_then(AgentStateKind::parse)
            {
                let _ = handle
                    .set_agent_state(
                        SetAgentStateArgs {
                            state: s,
                            theme: None,
                            palette: None,
                            message: None,
                            progress: None,
                            ttl_ms: None,
                        },
                        "osc",
                    )
                    .await;
            }
        }
        "/glowbe/avatar/emotion" => {
            if let Some(e) = args
                .first()
                .and_then(OscArg::as_str)
                .and_then(AvatarEmotion::parse)
            {
                let _ = handle.express(e, None, None, None, "osc").await;
            }
        }
        "/glowbe/avatar/look" => {
            let yaw = args.first().and_then(OscArg::as_f32).unwrap_or(0.0);
            let pitch = args.get(1).and_then(OscArg::as_f32).unwrap_or(0.0);
            let _ = handle
                .patch_layer(crate::scene::LayerPatch {
                    id: "agent.base".into(),
                    source_patch: Some(serde_json::json!({
                        "lookYawDeg": yaw,
                        "lookPitchDeg": pitch,
                    })),
                    ..Default::default()
                })
                .await;
        }
        "/glowbe/fx/ring" => {
            let yaw = args.first().and_then(OscArg::as_f32).unwrap_or(0.0);
            let pitch = args.get(1).and_then(OscArg::as_f32).unwrap_or(0.0);
            let color = args
                .get(2)
                .and_then(OscArg::as_str)
                .unwrap_or("#38bdf8")
                .to_string();
            let _ = handle.trigger_fx(
                "fx".into(),
                400,
                FxPulseSpec {
                    kind: FxKind::Ring,
                    yaw_deg: yaw,
                    pitch_deg: pitch,
                    color,
                    amplitude: 1.15,
                    speed: 1.1,
                    duration_ms: 800,
                    sigma_deg: 16.0,
                },
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_osc_float_and_string_packets() {
        // "/glowbe/signal/speech.level\0" (28 bytes), ",f\0\0" (4 bytes), 0.75f32 BE
        let mut pkt = Vec::new();
        pkt.extend_from_slice(b"/glowbe/signal/speech.level\0");
        pkt.extend_from_slice(b",f\0\0");
        pkt.extend_from_slice(&0.75f32.to_be_bytes());
        let (addr, args) = parse_osc_packet(&pkt).unwrap();
        assert_eq!(addr, "/glowbe/signal/speech.level");
        assert_eq!(args, vec![OscArg::Float(0.75)]);
    }
}
