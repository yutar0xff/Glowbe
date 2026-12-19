//! Application state managing all registered device actors, shared assets, and streams.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use fontdue::Font;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::agent::{AgentStateKind, AgentTheme};
use crate::audio::AudioEngine;
use crate::config::Config;
use crate::device::udp_v2::DiscoveryCache;
use crate::devices::{DeviceKind, DeviceRecord, DeviceRegistry};
use crate::engine::actor::{spawn_device_actor, ActorSpawnConfig, DeviceHandle, RuntimeEvent};
use crate::geometry::SphereGeometry;
use crate::media_player::MediaPlayer;
use crate::sources::stream::StreamHub;

type ActorMap = HashMap<String, (Arc<DeviceHandle>, JoinHandle<()>)>;

pub struct AppState {
    registry: RwLock<DeviceRegistry>,
    actors: RwLock<ActorMap>,
    order: RwLock<Vec<String>>,
    pub default_device_id: RwLock<String>,
    pub config: Config,
    pub repo_root: PathBuf,
    pub compiled_dir: PathBuf,
    pub text_font: Option<Arc<Font>>,
    pub audio: Arc<AudioEngine>,
    pub stream_hub: Arc<StreamHub>,
    pub media_player: Arc<MediaPlayer>,
    pub discovered: Arc<DiscoveryCache>,
    pub events_tx: broadcast::Sender<RuntimeEvent>,
}

impl AppState {
    #[allow(clippy::too_many_arguments)]
    pub fn init(
        config: Config,
        registry: DeviceRegistry,
        repo_root: PathBuf,
        compiled_dir: PathBuf,
        media_library_dir: PathBuf,
        text_font: Option<Arc<Font>>,
        audio: Arc<AudioEngine>,
    ) -> Result<Arc<Self>> {
        let (events_tx, _) = broadcast::channel(512);
        let default_device_id = registry
            .devices()
            .iter()
            .find(|d| d.kind == DeviceKind::Virtual)
            .or_else(|| registry.devices().first())
            .map(|d| d.id.clone())
            .unwrap_or_default();

        let state = Arc::new(Self {
            registry: RwLock::new(registry.clone()),
            actors: RwLock::new(HashMap::new()),
            order: RwLock::new(Vec::new()),
            default_device_id: RwLock::new(default_device_id),
            config,
            repo_root,
            compiled_dir,
            text_font,
            audio,
            stream_hub: StreamHub::new(),
            media_player: Arc::new(MediaPlayer::new(media_library_dir)),
            discovered: DiscoveryCache::new(),
            events_tx,
        });

        for rec in registry.devices() {
            state.spawn_or_update_actor(rec.clone())?;
        }
        Ok(state)
    }

    pub fn spawn_or_update_actor(&self, rec: DeviceRecord) -> Result<()> {
        let geom =
            SphereGeometry::load(&self.compiled_dir, &rec.layout_id, rec.front_yaw_deg as f32)
                .with_context(|| format!("load geometry {}", rec.layout_id))?;

        let existing = self
            .actors
            .read()
            .ok()
            .and_then(|g| g.get(&rec.id).map(|(h, _)| Arc::clone(h)));

        if let Some(handle) = existing {
            handle
                .update_device(rec, geom)
                .map_err(|e| anyhow::anyhow!(e))?;
            return Ok(());
        }

        let default_theme = AgentTheme::parse(&self.config.defaults.theme).unwrap_or_default();
        let default_state =
            AgentStateKind::parse(&self.config.defaults.agent_state).unwrap_or_default();

        let (handle, join) = spawn_device_actor(ActorSpawnConfig {
            record: rec.clone(),
            geom,
            udp_port: self.config.output.udp_port,
            font: self.text_font.clone(),
            stream_hub: Arc::clone(&self.stream_hub),
            audio: Arc::clone(&self.audio),
            default_theme,
            default_state,
            events_tx: self.events_tx.clone(),
        });

        let mut actors = self
            .actors
            .write()
            .map_err(|_| anyhow::anyhow!("actors lock poisoned"))?;
        let mut order = self
            .order
            .write()
            .map_err(|_| anyhow::anyhow!("order lock poisoned"))?;
        if !order.iter().any(|x| x == &rec.id) {
            order.push(rec.id.clone());
        }
        actors.insert(rec.id, (handle, join));
        Ok(())
    }

    pub fn remove_actor(&self, id: &str) {
        if let Ok(mut actors) = self.actors.write() {
            if let Some((h, join)) = actors.remove(id) {
                let _ = h.send_wake(crate::engine::actor::ActorCommand::Shutdown);
                join.abort();
            }
        }
        if let Ok(mut order) = self.order.write() {
            order.retain(|x| x != id);
            if let Ok(mut def) = self.default_device_id.write() {
                if *def == id {
                    *def = order.first().cloned().unwrap_or_default();
                }
            }
        }
    }

    pub fn resolve_device(&self, id: Option<&str>) -> Result<Arc<DeviceHandle>, String> {
        let target_id = match id.filter(|s| !s.is_empty()) {
            Some(explicit) => explicit.to_string(),
            None => self
                .default_device_id
                .read()
                .map(|g| g.clone())
                .unwrap_or_default(),
        };
        self.actors
            .read()
            .map_err(|_| "actors lock poisoned".to_string())?
            .get(&target_id)
            .map(|(h, _)| Arc::clone(h))
            .ok_or_else(|| format!("unknown device: {target_id}"))
    }

    pub fn default_device_id(&self) -> String {
        self.default_device_id
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn devices_ordered(&self) -> Vec<Arc<DeviceHandle>> {
        let order = self.order.read().map(|g| g.clone()).unwrap_or_default();
        let Ok(actors) = self.actors.read() else {
            return Vec::new();
        };
        order
            .into_iter()
            .filter_map(|id| actors.get(&id).map(|(h, _)| Arc::clone(h)))
            .collect()
    }

    pub fn registry_snapshot(&self) -> Result<DeviceRegistry, String> {
        self.registry
            .read()
            .map(|g| g.clone())
            .map_err(|_| "registry lock poisoned".to_string())
    }

    pub fn with_registry_mut<F, T>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&mut DeviceRegistry) -> anyhow::Result<T>,
    {
        let mut g = self
            .registry
            .write()
            .map_err(|_| "registry lock poisoned".to_string())?;
        f(&mut g).map_err(|e| e.to_string())
    }

    pub fn find_device_by_uid_or_ip(&self, uid: &str, ip: &str) -> Option<Arc<DeviceHandle>> {
        let handles = self.devices_ordered();
        for h in &handles {
            let rec = h.record_snapshot();
            if rec.device_uid.as_deref() == Some(uid) {
                return Some(Arc::clone(h));
            }
        }
        for h in &handles {
            if h.learned_uid().as_deref() == Some(uid) {
                return Some(Arc::clone(h));
            }
        }
        for h in &handles {
            let rec = h.record_snapshot();
            if rec.esp_ip_host() == Some(ip) {
                return Some(Arc::clone(h));
            }
        }
        for h in &handles {
            let t = h.telemetry_snapshot();
            if t.esp_addr.as_deref() == Some(ip) {
                return Some(Arc::clone(h));
            }
        }
        None
    }

    pub fn refresh_layout_geometry(&self, layout_id: &str) {
        for h in self.devices_ordered() {
            let rec = h.record_snapshot();
            if rec.layout_id == layout_id {
                if let Ok(geom) =
                    SphereGeometry::load(&self.compiled_dir, layout_id, rec.front_yaw_deg as f32)
                {
                    let _ = h.update_device(rec, geom);
                }
            }
        }
    }
}
