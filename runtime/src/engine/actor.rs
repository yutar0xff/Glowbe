//! Per-device Render Actor: exclusive scene ownership, zero-lock render loop,
//! instant wake-up, watch preview stream, broadcast events, and Wire v2 UDP output.

use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use fontdue::Font;
use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use tokio::sync::{broadcast, oneshot, watch, Notify};
use tracing::{info, warn};

use crate::agent::{
    build_agent_state_cue, build_express_cue, build_notify_cue, AgentStateKind, AgentTheme,
    NotifyLevel, SetAgentStateArgs,
};
use crate::audio::AudioEngine;
use crate::device::wire_v2::{
    encode_control, encode_frame_packets, format_uid, ControlTlv, HelloPacket, StatusPacket,
    CAP_SRGB_DITHER, FLAG_LOW_LATENCY, FLAG_SRGB_LINEARIZE, STATUS_FLAG_SRGB_DITHER,
};
use crate::devices::{DeviceKind, DeviceRecord, PixelFormat};
use crate::discover;
use crate::geometry::SphereGeometry;
use crate::scene::cue::{CueAction, CueScheduler, CueSpec};
use crate::scene::layer::{LayerPatch, LayerSummary, LayerUpsert};
use crate::scene::Compositor;
use crate::signals::SignalBus;
use crate::sources::avatar::{AvatarEmotion, AvatarPalette};
use crate::sources::fx::FxPulseSpec;
use crate::sources::stream::StreamHub;

#[derive(Debug, Clone)]
pub struct PreviewFrame {
    pub seq: u64,
    pub led_count: u16,
    pub srgb: Arc<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RuntimeEvent {
    SceneChanged {
        device_id: String,
        layer_count: usize,
    },
    LayerExpired {
        device_id: String,
        layer_id: String,
    },
    CueCompleted {
        device_id: String,
        cue_id: String,
    },
    TelemetryUpdated {
        device_id: String,
        telemetry: TelemetrySnapshot,
    },
    DeviceInput {
        device_id: String,
        sensor: String,
        payload: serde_json::Value,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub fps_out: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps_rx: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub esp_rssi: Option<i8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub esp_drops: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub esp_frame_aborts: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub esp_queue_drops: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub esp_frames_complete: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub esp_addr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub esp_layout_hash: Option<u32>,
    pub layout_mismatch: bool,
    pub frames_sent: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caps_mask: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fw_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_mv: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSceneSnapshot {
    pub device: DeviceRecord,
    pub led_count: usize,
    pub angular_pitch_deg: f32,
    pub visible_min_el_deg: f32,
    pub visible_max_el_deg: f32,
    pub active_cues: usize,
    pub layers: Vec<LayerSummary>,
    pub telemetry: TelemetrySnapshot,
    pub uptime_sec: u64,
}

pub enum ActorCommand {
    UpsertLayer {
        spec: LayerUpsert,
        reply: oneshot::Sender<Result<(), String>>,
    },
    PatchLayer {
        patch: LayerPatch,
        reply: oneshot::Sender<Result<(), String>>,
    },
    RemoveLayer {
        id: String,
        fade_out_ms: Option<u32>,
        reply: oneshot::Sender<bool>,
    },
    ClearLayers {
        owner: Option<String>,
        reply: oneshot::Sender<()>,
    },
    RemoveDisconnectedOwner {
        owner: String,
    },
    RunCue {
        cue: CueSpec,
        reply: oneshot::Sender<Result<String, String>>,
    },
    CancelCue {
        id: String,
        reply: oneshot::Sender<bool>,
    },
    TriggerFx {
        layer_id: String,
        z: i32,
        pulse: FxPulseSpec,
    },
    SetAgentState {
        args: SetAgentStateArgs,
        owner: String,
        reply: oneshot::Sender<()>,
    },
    Express {
        emotion: AvatarEmotion,
        palette: Option<AvatarPalette>,
        look_yaw_deg: Option<f32>,
        look_pitch_deg: Option<f32>,
        owner: String,
        reply: oneshot::Sender<()>,
    },
    Blink {
        layer_id: String,
    },
    Notify {
        message: Option<String>,
        level: NotifyLevel,
        ttl_ms: u64,
        owner: String,
        reply: oneshot::Sender<()>,
    },
    GetScene {
        reply: oneshot::Sender<DeviceSceneSnapshot>,
    },
    UpdateDeviceRecord {
        record: DeviceRecord,
        geom: Arc<SphereGeometry>,
    },
    SetBrightness {
        brightness: f64,
    },
    Identify {
        enable: bool,
    },
    Shutdown,
}

pub struct DeviceHandle {
    pub id: String,
    tx: flume::Sender<ActorCommand>,
    wake: Arc<Notify>,
    pub signals: Arc<SignalBus>,
    pub preview_rx: watch::Receiver<Arc<PreviewFrame>>,
    pub events_tx: broadcast::Sender<RuntimeEvent>,
    record_cache: RwLock<DeviceRecord>,
    geom_cache: RwLock<Arc<SphereGeometry>>,
    telemetry: RwLock<TelemetrySnapshot>,
    uplink_state: RwLock<UplinkTracker>,
    last_tick_ms: RwLock<Instant>,
}

/// ESP32 は STATUS を最長 5 秒（economy）、HELLO を 5 秒間隔で送る。
/// これを超えてアップリンクが無い場合は送信先を再解決する。
const UPLINK_STALE_AFTER: Duration = Duration::from_secs(15);

#[derive(Default)]
struct UplinkTracker {
    latest_addr: Option<SocketAddr>,
    last_uplink: Option<Instant>,
    device_uid: Option<String>,
    acked_ctrl_seq: u32,
    pending_identify: Option<bool>,
}

impl DeviceHandle {
    pub fn record_snapshot(&self) -> DeviceRecord {
        self.record_cache
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn geometry(&self) -> Arc<SphereGeometry> {
        self.geom_cache
            .read()
            .map(|g| Arc::clone(&g))
            .unwrap_or_else(|e| Arc::clone(&e.into_inner()))
    }

    pub fn telemetry_snapshot(&self) -> TelemetrySnapshot {
        self.telemetry.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn tick_stale_ms(&self) -> u64 {
        self.last_tick_ms
            .read()
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(99999)
    }

    pub fn send_wake(&self, cmd: ActorCommand) -> Result<(), String> {
        self.tx
            .send(cmd)
            .map_err(|_| "device actor stopped".to_string())?;
        self.wake.notify_one();
        Ok(())
    }

    pub fn wake_render(&self) {
        self.wake.notify_one();
    }

    pub async fn upsert_layer(&self, spec: LayerUpsert) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::UpsertLayer { spec, reply: tx })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())?
    }

    pub async fn patch_layer(&self, patch: LayerPatch) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::PatchLayer { patch, reply: tx })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())?
    }

    pub async fn remove_layer(&self, id: String, fade_out_ms: Option<u32>) -> Result<bool, String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::RemoveLayer {
            id,
            fade_out_ms,
            reply: tx,
        })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())
    }

    pub async fn clear_layers(&self, owner: Option<String>) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::ClearLayers { owner, reply: tx })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())
    }

    pub async fn run_cue(&self, cue: CueSpec) -> Result<String, String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::RunCue { cue, reply: tx })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())?
    }

    pub async fn cancel_cue(&self, id: String) -> Result<bool, String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::CancelCue { id, reply: tx })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())
    }

    pub fn trigger_fx(&self, layer_id: String, z: i32, pulse: FxPulseSpec) -> Result<(), String> {
        self.send_wake(ActorCommand::TriggerFx { layer_id, z, pulse })
    }

    pub async fn set_agent_state(
        &self,
        args: SetAgentStateArgs,
        owner: &str,
    ) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::SetAgentState {
            args,
            owner: owner.to_string(),
            reply: tx,
        })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())
    }

    pub async fn express(
        &self,
        emotion: AvatarEmotion,
        palette: Option<AvatarPalette>,
        look_yaw_deg: Option<f32>,
        look_pitch_deg: Option<f32>,
        owner: &str,
    ) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::Express {
            emotion,
            palette,
            look_yaw_deg,
            look_pitch_deg,
            owner: owner.to_string(),
            reply: tx,
        })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())
    }

    pub fn blink(&self, layer_id: &str) -> Result<(), String> {
        self.send_wake(ActorCommand::Blink {
            layer_id: layer_id.to_string(),
        })
    }

    pub async fn notify(
        &self,
        message: Option<String>,
        level: NotifyLevel,
        ttl_ms: u64,
        owner: &str,
    ) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::Notify {
            message,
            level,
            ttl_ms,
            owner: owner.to_string(),
            reply: tx,
        })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())
    }

    pub async fn get_scene(&self) -> Result<DeviceSceneSnapshot, String> {
        let (tx, rx) = oneshot::channel();
        self.send_wake(ActorCommand::GetScene { reply: tx })?;
        rx.await.map_err(|_| "actor dropped reply".to_string())
    }

    pub fn set_brightness(&self, brightness: f64) -> Result<(), String> {
        let clamped = crate::master_tone::clamp_brightness(brightness);
        if let Ok(mut g) = self.record_cache.write() {
            g.master_brightness = clamped;
        }
        self.send_wake(ActorCommand::SetBrightness {
            brightness: clamped,
        })
    }

    pub fn update_device(
        &self,
        record: DeviceRecord,
        geom: Arc<SphereGeometry>,
    ) -> Result<(), String> {
        if let Ok(mut g) = self.record_cache.write() {
            *g = record.clone();
        }
        if let Ok(mut g) = self.geom_cache.write() {
            *g = Arc::clone(&geom);
        }
        self.send_wake(ActorCommand::UpdateDeviceRecord { record, geom })
    }

    pub fn remove_disconnected_owner(&self, owner: &str) {
        let _ = self.send_wake(ActorCommand::RemoveDisconnectedOwner {
            owner: owner.to_string(),
        });
    }

    /// アップリンクから学習した ESP32 の device UID（IP 変更後の照合に使う）。
    pub fn learned_uid(&self) -> Option<String> {
        self.uplink_state
            .read()
            .ok()
            .and_then(|u| u.device_uid.clone())
    }

    fn note_uplink(&self, addr: SocketAddr, device_uid: u64) {
        if let Ok(mut u) = self.uplink_state.write() {
            u.latest_addr = Some(addr);
            u.last_uplink = Some(Instant::now());
            u.device_uid = Some(format_uid(device_uid));
        }
    }

    pub fn apply_hello(&self, addr: SocketAddr, hello: HelloPacket) {
        self.note_uplink(addr, hello.device_uid);
        let expected_hash = self.geometry().layout_hash;
        if let Ok(mut t) = self.telemetry.write() {
            t.esp_addr = Some(addr.ip().to_string());
            t.esp_layout_hash = Some(hello.layout_hash);
            t.layout_mismatch = expected_hash.is_some_and(|h| h != hello.layout_hash);
            t.caps_mask = Some(hello.caps_mask);
            t.fw_version = Some(format!("{}.{}", hello.fw_major, hello.fw_minor));
        }
    }

    pub fn apply_status(&self, addr: SocketAddr, st: StatusPacket) {
        self.note_uplink(addr, st.device_uid);
        if let Ok(mut u) = self.uplink_state.write() {
            u.acked_ctrl_seq = st.acked_ctrl_seq;
        }
        let expected_hash = self.geometry().layout_hash;
        let snap = if let Ok(mut t) = self.telemetry.write() {
            t.fps_rx = Some(st.fps_rx());
            t.esp_frames_complete = Some(st.frames_complete);
            t.esp_rssi = Some(st.rssi);
            t.esp_drops = Some(st.drops);
            t.esp_frame_aborts = Some(st.frame_aborts);
            t.esp_queue_drops = Some(st.queue_drops);
            t.esp_addr = Some(addr.ip().to_string());
            t.esp_layout_hash = Some(st.layout_hash);
            t.layout_mismatch = expected_hash.is_some_and(|h| h != st.layout_hash);
            t.battery_mv = (st.battery_mv > 0).then_some(st.battery_mv);
            t.temp_c = (st.temp_c_x10 != 0).then_some(st.temp_c_x10 as f32 / 10.0);
            if (st.state_flags & STATUS_FLAG_SRGB_DITHER) != 0 {
                t.caps_mask = Some(t.caps_mask.unwrap_or(0) | CAP_SRGB_DITHER);
            }
            t.clone()
        } else {
            return;
        };
        let _ = self.events_tx.send(RuntimeEvent::TelemetryUpdated {
            device_id: self.id.clone(),
            telemetry: snap,
        });
    }

    pub fn emit_input_event(&self, sensor: String, payload: serde_json::Value) {
        self.wake.notify_one();
        let _ = self.events_tx.send(RuntimeEvent::DeviceInput {
            device_id: self.id.clone(),
            sensor,
            payload,
        });
    }
}

pub struct ActorSpawnConfig {
    pub record: DeviceRecord,
    pub geom: Arc<SphereGeometry>,
    pub udp_port: u16,
    pub font: Option<Arc<Font>>,
    pub stream_hub: Arc<StreamHub>,
    pub audio: Arc<AudioEngine>,
    pub default_theme: AgentTheme,
    pub default_state: AgentStateKind,
    pub events_tx: broadcast::Sender<RuntimeEvent>,
}

pub fn spawn_device_actor(
    cfg: ActorSpawnConfig,
) -> (Arc<DeviceHandle>, tokio::task::JoinHandle<()>) {
    let (tx, rx) = flume::unbounded();
    let wake = Arc::new(Notify::new());
    let signals = Arc::new(SignalBus::new());
    let init_frame = Arc::new(PreviewFrame {
        seq: 0,
        led_count: cfg.geom.led_count as u16,
        srgb: Arc::new(vec![0u8; cfg.geom.led_count * 3]),
    });
    let (preview_tx, preview_rx) = watch::channel(init_frame);

    let handle = Arc::new(DeviceHandle {
        id: cfg.record.id.clone(),
        tx,
        wake: Arc::clone(&wake),
        signals: Arc::clone(&signals),
        preview_rx,
        events_tx: cfg.events_tx.clone(),
        record_cache: RwLock::new(cfg.record.clone()),
        geom_cache: RwLock::new(Arc::clone(&cfg.geom)),
        telemetry: RwLock::new(TelemetrySnapshot::default()),
        uplink_state: RwLock::new(UplinkTracker::default()),
        last_tick_ms: RwLock::new(Instant::now()),
    });

    let actor_handle = Arc::clone(&handle);
    let join = tokio::spawn(async move {
        run_actor_loop(cfg, actor_handle, rx, wake, preview_tx).await;
    });
    (handle, join)
}

async fn run_actor_loop(
    cfg: ActorSpawnConfig,
    handle: Arc<DeviceHandle>,
    rx: flume::Receiver<ActorCommand>,
    wake: Arc<Notify>,
    preview_tx: watch::Sender<Arc<PreviewFrame>>,
) {
    let mut record = cfg.record;
    let mut geom = cfg.geom;
    let udp_port = cfg.udp_port;
    let font = cfg.font;
    let stream_hub = cfg.stream_hub;
    let audio = cfg.audio;

    let started_at = Instant::now();
    let mut last_render_time = started_at;
    let mut compositor = Compositor::new();
    let mut cues = CueScheduler::new();

    // Seed initial default agent state on startup
    let init_cue = build_agent_state_cue(
        &SetAgentStateArgs {
            state: cfg.default_state,
            theme: Some(cfg.default_theme),
            palette: None,
            message: None,
            progress: None,
            ttl_ms: None,
        },
        "system",
    );
    let _ = cues.schedule(init_cue, started_at);

    let mut preview_buf = vec![0u8; geom.led_count * 3];
    let mut output_buf = vec![0u8; geom.led_count * 3];
    let mut scratch_565 = Vec::new();
    let mut preview_seq: u64 = 0;

    let mut esp_sock: Option<UdpSocket> = None;
    let mut esp_addr: Option<SocketAddr> = None;
    let mut esp_connected_at = Instant::now();
    let mut resolve_task: Option<tokio::task::JoinHandle<Option<SocketAddr>>> = None;
    let mut last_resolve_attempt = Instant::now() - Duration::from_secs(10);
    let mut frame_id: u32 = 1;
    let mut ctrl_seq: u32 = 1;
    let mut last_sent_output: Vec<u8> = Vec::new();
    let mut last_sent_brightness: u8 = 255;
    let mut last_sent_flags: u8 = 0;
    let mut static_repeat_left: u8 = 0;
    let mut sent_window: u64 = 0;
    let mut window_start = Instant::now();
    let mut last_ctrl_push = Instant::now() - Duration::from_secs(5);

    let mut frame_interval = Duration::from_secs_f64(1.0 / record.output_fps.max(1) as f64);
    let mut ticker = tokio::time::interval(frame_interval);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        let tick_fired = tokio::select! {
            _ = ticker.tick() => true,
            _ = wake.notified() => false,
        };

        let now = Instant::now();
        if let Ok(mut lt) = handle.last_tick_ms.write() {
            *lt = now;
        }
        let time_sec = now.saturating_duration_since(started_at).as_secs_f32();

        // 1. Drain all pending actor commands
        let mut scene_changed = false;
        let mut visual_dirty = false;
        let mut shutdown = false;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                ActorCommand::UpsertLayer { spec, reply } => {
                    let res = compositor.upsert(spec, now);
                    if res.is_ok() {
                        scene_changed = true;
                        static_repeat_left = 3;
                    }
                    let _ = reply.send(res);
                }
                ActorCommand::PatchLayer { patch, reply } => {
                    let res = compositor.patch(patch, now);
                    if res.is_ok() {
                        scene_changed = true;
                        static_repeat_left = 3;
                    }
                    let _ = reply.send(res);
                }
                ActorCommand::RemoveLayer {
                    id,
                    fade_out_ms,
                    reply,
                } => {
                    let removed = compositor.remove(&id, fade_out_ms, now);
                    if removed {
                        scene_changed = true;
                        static_repeat_left = 3;
                    }
                    let _ = reply.send(removed);
                }
                ActorCommand::ClearLayers { owner, reply } => {
                    compositor.clear(owner.as_deref());
                    scene_changed = true;
                    static_repeat_left = 3;
                    let _ = reply.send(());
                }
                ActorCommand::RemoveDisconnectedOwner { owner } => {
                    if compositor.remove_disconnected_owner(&owner) > 0 {
                        scene_changed = true;
                        static_repeat_left = 3;
                    }
                }
                ActorCommand::RunCue { cue, reply } => {
                    let id = cues.schedule(cue, now);
                    scene_changed = true;
                    let _ = reply.send(Ok(id));
                }
                ActorCommand::CancelCue { id, reply } => {
                    let ok = cues.cancel(&id);
                    let _ = reply.send(ok);
                }
                ActorCommand::TriggerFx { layer_id, z, pulse } => {
                    compositor.trigger_fx(&layer_id, z, pulse, now);
                    scene_changed = true;
                    static_repeat_left = 3;
                }
                ActorCommand::SetAgentState { args, owner, reply } => {
                    let cue = build_agent_state_cue(&args, &owner);
                    cues.schedule(cue, now);
                    scene_changed = true;
                    static_repeat_left = 3;
                    let _ = reply.send(());
                }
                ActorCommand::Express {
                    emotion,
                    palette,
                    look_yaw_deg,
                    look_pitch_deg,
                    owner,
                    reply,
                } => {
                    let cue =
                        build_express_cue(emotion, palette, look_yaw_deg, look_pitch_deg, &owner);
                    cues.schedule(cue, now);
                    scene_changed = true;
                    static_repeat_left = 3;
                    let _ = reply.send(());
                }
                ActorCommand::Blink { layer_id } => {
                    compositor.trigger_avatar_blink(&layer_id);
                    visual_dirty = true;
                }
                ActorCommand::Notify {
                    message,
                    level,
                    ttl_ms,
                    owner,
                    reply,
                } => {
                    let cue = build_notify_cue(message.as_deref(), level, ttl_ms, &owner);
                    cues.schedule(cue, now);
                    scene_changed = true;
                    let _ = reply.send(());
                }
                ActorCommand::GetScene { reply } => {
                    let snap = DeviceSceneSnapshot {
                        device: record.clone(),
                        led_count: geom.led_count,
                        angular_pitch_deg: geom.angular_pitch_rad.to_degrees(),
                        visible_min_el_deg: geom.visible_min_el_deg,
                        visible_max_el_deg: geom.visible_max_el_deg,
                        active_cues: cues.active_count(),
                        layers: compositor.summaries(now),
                        telemetry: handle.telemetry_snapshot(),
                        uptime_sec: now.saturating_duration_since(started_at).as_secs(),
                    };
                    let _ = reply.send(snap);
                }
                ActorCommand::UpdateDeviceRecord {
                    record: new_rec,
                    geom: new_geom,
                } => {
                    let target_changed = new_rec.esp_ip != record.esp_ip
                        || new_rec.mdns_hostname != record.mdns_hostname
                        || new_rec.kind != record.kind;
                    let fps_changed = new_rec.output_fps != record.output_fps;
                    record = new_rec;
                    geom = new_geom;
                    if target_changed {
                        esp_sock = None;
                        esp_addr = None;
                        if let Some(task) = resolve_task.take() {
                            task.abort();
                        }
                        last_resolve_attempt = now - Duration::from_secs(10);
                    }
                    if fps_changed {
                        frame_interval =
                            Duration::from_secs_f64(1.0 / record.output_fps.max(1) as f64);
                        ticker = tokio::time::interval(frame_interval);
                        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                    }
                    visual_dirty = true;
                    static_repeat_left = 3;
                }
                ActorCommand::SetBrightness { brightness } => {
                    record.master_brightness = brightness;
                    visual_dirty = true;
                    static_repeat_left = 3;
                }
                ActorCommand::Identify { enable } => {
                    if let Ok(mut u) = handle.uplink_state.write() {
                        u.pending_identify = Some(enable);
                    }
                    visual_dirty = true;
                }
                ActorCommand::Shutdown => {
                    shutdown = true;
                }
            }
        }
        if shutdown {
            break;
        }

        // 2. Step cue scheduler
        let (due_actions, completed_cues) = cues.tick(now);
        for action in due_actions {
            scene_changed = true;
            static_repeat_left = 3;
            match action {
                CueAction::UpsertLayer(spec) => {
                    if let Err(e) = compositor.upsert(spec, now) {
                        warn!(device = %record.id, "cue upsert error: {e}");
                    }
                }
                CueAction::PatchLayer(patch) => {
                    if let Err(e) = compositor.patch(patch, now) {
                        warn!(device = %record.id, "cue patch error: {e}");
                    }
                }
                CueAction::SetAvatar {
                    layer_id,
                    emotion,
                    palette,
                    look_yaw_deg,
                    look_pitch_deg,
                    viseme_open,
                    viseme_width,
                    blink,
                } => {
                    compositor.set_avatar(
                        &layer_id,
                        "agent",
                        emotion,
                        palette,
                        look_yaw_deg,
                        look_pitch_deg,
                        viseme_open,
                        viseme_width,
                        blink,
                        now,
                    );
                }
                CueAction::RemoveLayer { id, fade_out_ms } => {
                    compositor.remove(&id, fade_out_ms, now);
                }
                CueAction::ClearLayers { owner } => {
                    compositor.clear(owner.as_deref());
                }
                CueAction::TriggerFx { layer_id, z, pulse } => {
                    compositor.trigger_fx(&layer_id, z, pulse, now);
                }
                CueAction::AvatarBlink { layer_id } => {
                    compositor.trigger_avatar_blink(&layer_id);
                }
                CueAction::SetSignal {
                    name,
                    value,
                    decay_per_sec,
                } => {
                    handle.signals.set(&name, value, decay_per_sec);
                }
            }
        }
        for cue_id in completed_cues {
            let _ = handle.events_tx.send(RuntimeEvent::CueCompleted {
                device_id: record.id.clone(),
                cue_id,
            });
        }

        // 3. Step layer TTL / fade-out lifecycle
        let expired = compositor.step_lifecycle(now);
        if !expired.is_empty() {
            scene_changed = true;
            static_repeat_left = 3;
            for layer_id in expired {
                let _ = handle.events_tx.send(RuntimeEvent::LayerExpired {
                    device_id: record.id.clone(),
                    layer_id,
                });
            }
        }

        if scene_changed {
            visual_dirty = true;
            let _ = handle.events_tx.send(RuntimeEvent::SceneChanged {
                device_id: record.id.clone(),
                layer_count: compositor.layer_count(),
            });
        }

        // Respect output_fps pacing: read-only wakes (e.g. GetScene) never send extra UDP frames,
        // and mutation wakes are rate-limited against frame_interval.
        if !tick_fired
            && (!visual_dirty
                || now.saturating_duration_since(last_render_time) < frame_interval.mul_f32(0.85))
        {
            continue;
        }
        let dt = now
            .saturating_duration_since(last_render_time)
            .as_secs_f32()
            .clamp(0.001, 0.1);
        last_render_time = now;

        // 4. Update SignalBus from AudioEngine & step decays
        handle.signals.update_audio_from_engine(&audio, true);
        let signals = handle.signals.step_and_snapshot(now);

        // 5. Render composite frame (monitor sRGB for preview + perceptual Linear LED output)
        let color_balance = [
            record.color_balance[0] as f32,
            record.color_balance[1] as f32,
            record.color_balance[2] as f32,
        ];
        let srgb_dither_capable = handle
            .telemetry
            .read()
            .ok()
            .and_then(|t| t.caps_mask)
            .is_some_and(|m| (m & CAP_SRGB_DITHER) != 0);

        compositor.render(
            &geom,
            &signals,
            &stream_hub,
            font.as_deref(),
            now,
            time_sec,
            dt,
            record.master_brightness as f32,
            record.led_gamma as f32,
            color_balance,
            srgb_dither_capable,
            &mut preview_buf,
            &mut output_buf,
        );

        // 6. Publish event-driven preview frame
        preview_seq = preview_seq.wrapping_add(1);
        let _ = preview_tx.send(Arc::new(PreviewFrame {
            seq: preview_seq,
            led_count: geom.led_count as u16,
            srgb: Arc::new(preview_buf.clone()),
        }));

        // 7. Physical ESP32 Wire v2 UDP output
        if record.kind == DeviceKind::Esp32 {
            if let (Some(_), Some(cur)) = (&esp_sock, esp_addr) {
                let (latest, last_uplink) = handle
                    .uplink_state
                    .read()
                    .map(|u| (u.latest_addr, u.last_uplink))
                    .unwrap_or((None, None));
                let pinned = record.esp_ip_host().is_some();
                let moved_to = latest.filter(|l| !pinned && l.ip() != cur.ip());
                let heard_at = last_uplink.map_or(esp_connected_at, |t| t.max(esp_connected_at));
                if let Some(new_addr) = moved_to {
                    info!(device = %record.id, from = %cur, to = %new_addr, "ESP32 uplink moved; reconnecting");
                    esp_sock = None;
                    esp_addr = None;
                    last_resolve_attempt = now - Duration::from_secs(10);
                } else if now.saturating_duration_since(heard_at) >= UPLINK_STALE_AFTER {
                    warn!(device = %record.id, addr = %cur, "no ESP32 uplink; re-resolving address");
                    esp_sock = None;
                    esp_addr = None;
                    if let Ok(mut u) = handle.uplink_state.write() {
                        u.latest_addr = None;
                    }
                    if let Ok(mut t) = handle.telemetry.write() {
                        t.fps_rx = None;
                    }
                }
            }

            if esp_sock.is_none()
                && resolve_task.is_none()
                && last_resolve_attempt.elapsed() >= Duration::from_secs(3)
            {
                last_resolve_attempt = now;
                resolve_task = Some(tokio::spawn(resolve_esp_addr(
                    record.clone(),
                    Arc::clone(&handle),
                    udp_port,
                )));
            }

            let resolved = match resolve_task.take() {
                Some(task) if task.is_finished() => task.await.ok().flatten(),
                other => {
                    resolve_task = other;
                    None
                }
            };
            if esp_sock.is_none() {
                if let Some(addr) = resolved {
                    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await {
                        if sock.connect(addr).await.is_ok() {
                            info!(device = %record.id, addr = %addr, "connected Wire v2 UDP output");
                            if let Ok(mut t) = handle.telemetry.write() {
                                t.esp_addr = Some(addr.ip().to_string());
                            }
                            if let Ok(mut u) = handle.uplink_state.write() {
                                u.latest_addr = Some(addr);
                            }
                            esp_addr = Some(addr);
                            esp_sock = Some(sock);
                            esp_connected_at = now;
                            last_ctrl_push = now - Duration::from_secs(5);
                            static_repeat_left = 3;
                        }
                    }
                }
            }

            if let (Some(ref sock), Some(_addr)) = (&esp_sock, esp_addr) {
                // Send CONTROL if pending identify or periodic keepalive
                let pending_id = handle
                    .uplink_state
                    .write()
                    .ok()
                    .and_then(|mut u| u.pending_identify.take());
                if pending_id.is_some() || last_ctrl_push.elapsed() >= Duration::from_secs(2) {
                    last_ctrl_push = now;
                    let mut tlvs = vec![
                        ControlTlv::LinkMode(true),
                        ControlTlv::OfflineMode(1), // ambient orb when disconnected
                    ];
                    if let Some(en) = pending_id {
                        tlvs.push(ControlTlv::Identify(en));
                    }
                    ctrl_seq = ctrl_seq.wrapping_add(1);
                    let pkt = encode_control(ctrl_seq, &tlvs);
                    let _ = sock.send(&pkt).await;
                }

                let wire_brightness: u8 = if srgb_dither_capable {
                    (record.master_brightness.clamp(0.0, 1.0) * 255.0).round() as u8
                } else {
                    255
                };
                let mut flags = if record.low_latency {
                    FLAG_LOW_LATENCY
                } else {
                    0
                };
                if srgb_dither_capable {
                    flags |= FLAG_SRGB_LINEARIZE;
                }

                let changed = last_sent_output.as_slice() != output_buf.as_slice()
                    || wire_brightness != last_sent_brightness
                    || flags != last_sent_flags;
                if changed || static_repeat_left > 0 {
                    let ts_us = now.saturating_duration_since(started_at).as_micros() as u32;
                    let pkts = encode_frame_packets(
                        geom.led_count as u16,
                        frame_id,
                        ts_us,
                        record.pixel_format,
                        wire_brightness,
                        flags,
                        &output_buf,
                        &mut scratch_565,
                    );
                    let mut ok = true;
                    for pkt in &pkts {
                        if sock.send(pkt).await.is_err() {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        frame_id = frame_id.wrapping_add(1);
                        if last_sent_output.len() != output_buf.len() {
                            last_sent_output = output_buf.clone();
                        } else {
                            last_sent_output.copy_from_slice(&output_buf);
                        }
                        last_sent_brightness = wire_brightness;
                        last_sent_flags = flags;
                        static_repeat_left = static_repeat_left.saturating_sub(1);
                        sent_window += 1;
                        if let Ok(mut t) = handle.telemetry.write() {
                            t.frames_sent += 1;
                        }
                    }
                }
            }
        } else {
            // Virtual device counts rendered frames
            sent_window += 1;
            if let Ok(mut t) = handle.telemetry.write() {
                t.frames_sent += 1;
            }
        }

        if window_start.elapsed() >= Duration::from_secs(1) {
            let secs = window_start.elapsed().as_secs_f64().max(1e-3);
            let fps_out = sent_window as f64 / secs;
            sent_window = 0;
            window_start = Instant::now();
            if let Ok(mut t) = handle.telemetry.write() {
                t.fps_out = fps_out;
            }
        }
    }

    let _ = PixelFormat::Rgb888;
}

async fn resolve_esp_addr(
    record: DeviceRecord,
    handle: Arc<DeviceHandle>,
    udp_port: u16,
) -> Option<SocketAddr> {
    if let Some(ip) = record.esp_ip_host() {
        if let Ok(addr) = format!("{ip}:{udp_port}").parse::<SocketAddr>() {
            return Some(addr);
        }
    }
    let latest = handle.uplink_state.read().ok().and_then(|u| u.latest_addr);
    if let Some(a) = latest {
        return Some(SocketAddr::new(a.ip(), udp_port));
    }
    if let Some(host) = record.mdns_host() {
        let host_owned = host.to_string();
        if let Ok(Some(addr)) = tokio::task::spawn_blocking(move || {
            discover::glowbe_udp_by_hostname(&host_owned, Duration::from_secs(3))
        })
        .await
        {
            return Some(SocketAddr::new(addr.ip(), udp_port));
        }
    }
    None
}
