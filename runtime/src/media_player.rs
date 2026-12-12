//! Real-time Image / Video / YouTube spherical media library & player (L1 StreamHub backed).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::AbortHandle;
use tracing::{info, warn};
use uuid::Uuid;

use crate::engine::app::AppState;
use crate::scene::layer::{BlendMode, DisconnectPolicy, EnvelopeSpec, LayerUpsert, LeaseSpec};
use crate::sources::stream::{ProjectionMode, StreamConfig};
use crate::sources::LayerSource;

const MEDIA_CHANNEL: &str = "media";
const MEDIA_LAYER_ID: &str = "media.player";
const MEDIA_LAYER_Z: i32 = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaItemKind {
    Image,
    Video,
    Youtube,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MediaPlaybackPhase {
    #[default]
    Idle,
    Resolving,
    ExtractingThumb,
    Buffering,
    Playing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectionSettings {
    #[serde(default)]
    pub projection: ProjectionMode,
    #[serde(default = "default_one")]
    pub scale: f32,
    #[serde(default)]
    pub yaw_deg: f32,
    #[serde(default)]
    pub pitch_deg: f32,
    #[serde(default = "default_true")]
    pub ambient_fill: bool,
    #[serde(default)]
    pub mirror: bool,
    #[serde(default = "default_one")]
    pub gamma: f32,
    #[serde(default = "default_one")]
    pub brightness: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
}

fn default_one() -> f32 {
    1.0
}
fn default_true() -> bool {
    true
}

impl Default for ProjectionSettings {
    fn default() -> Self {
        Self {
            projection: ProjectionMode::Window,
            scale: 1.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            ambient_fill: true,
            mirror: false,
            gamma: 1.0,
            brightness: 1.0,
            saturation: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub kind: MediaItemKind,
    pub title: String,
    pub created_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_rel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub youtube_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_rel: Option<String>,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub default_projection: ProjectionSettings,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MediaPlaybackState {
    pub playing: bool,
    pub phase: MediaPlaybackPhase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    pub frames_rendered: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<MediaItemKind>,
    pub audio_available: bool,
    pub projection: ProjectionSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_device_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct LibraryFile {
    items: Vec<MediaItem>,
}

struct ActiveStream {
    abort: AbortHandle,
    audio_source: Option<String>,
    audio_user_agent: Option<String>,
}

pub struct MediaPlayer {
    root_dir: PathBuf,
    items: RwLock<Vec<MediaItem>>,
    playback: Arc<RwLock<MediaPlaybackState>>,
    active: AsyncMutex<Option<ActiveStream>>,
}

impl MediaPlayer {
    pub fn new(root_dir: PathBuf) -> Self {
        let files_dir = root_dir.join("files");
        let thumbs_dir = root_dir.join("thumbs");
        let _ = fs::create_dir_all(&files_dir);
        let _ = fs::create_dir_all(&thumbs_dir);

        let items = load_library(&root_dir.join("library.json"));
        Self {
            root_dir,
            items: RwLock::new(items),
            playback: Arc::new(RwLock::new(MediaPlaybackState::default())),
            active: AsyncMutex::new(None),
        }
    }

    pub fn list_items(&self) -> Vec<MediaItem> {
        self.items.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn playback_state(&self) -> MediaPlaybackState {
        self.playback.read().map(|g| g.clone()).unwrap_or_default()
    }

    fn update_state(&self, f: impl FnOnce(&mut MediaPlaybackState)) {
        if let Ok(mut g) = self.playback.write() {
            f(&mut g);
        }
    }

    pub fn read_thumb(&self, item_id: &str) -> Option<(Vec<u8>, &'static str)> {
        let item = self.find_item(item_id)?;
        let rel = item
            .thumb_rel
            .as_deref()
            .or(if item.kind == MediaItemKind::Image {
                item.file_rel.as_deref()
            } else {
                None
            })?;
        let path = self.root_dir.join(rel);
        let bytes = fs::read(&path).ok()?;
        let mime = if rel.ends_with(".png") {
            "image/png"
        } else {
            "image/jpeg"
        };
        Some((bytes, mime))
    }

    fn find_item(&self, item_id: &str) -> Option<MediaItem> {
        self.items
            .read()
            .ok()
            .and_then(|g| g.iter().find(|i| i.id == item_id).cloned())
    }

    fn save_library_locked(&self, items: &[MediaItem]) -> Result<()> {
        fs::create_dir_all(&self.root_dir)?;
        let path = self.root_dir.join("library.json");
        let tmp = self.root_dir.join("library.json.tmp");
        let json = serde_json::to_string_pretty(&LibraryFile {
            items: items.to_vec(),
        })?;
        fs::write(&tmp, json)?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    fn upsert_item(&self, item: MediaItem) -> Result<()> {
        let mut g = self
            .items
            .write()
            .map_err(|_| anyhow::anyhow!("media library lock poisoned"))?;
        if let Some(pos) = g.iter().position(|x| x.id == item.id) {
            g[pos] = item;
        } else {
            g.insert(0, item);
        }
        self.save_library_locked(&g)
    }

    pub async fn upload_file(&self, filename: &str, bytes: &[u8]) -> Result<MediaItem> {
        if bytes.is_empty() {
            bail!("empty upload");
        }
        let ext = Path::new(filename)
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_else(|| "bin".into());
        let title = Path::new(filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled")
            .to_string();

        self.update_state(|s| {
            s.phase = MediaPlaybackPhase::ExtractingThumb;
            s.title = Some(title.clone());
            s.status_message = Some("Processing uploaded media...".into());
            s.error = None;
        });

        let id = Uuid::now_v7().to_string();
        let is_video = matches!(ext.as_str(), "mp4" | "webm" | "mov" | "mkv" | "avi" | "m4v");
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        if is_video {
            let file_rel = format!("files/{id}.{ext}");
            let file_path = self.root_dir.join(&file_rel);
            fs::write(&file_path, bytes).context("write uploaded video")?;

            let (w, h) = probe_video_dims(&file_path).await.unwrap_or((256, 144));
            let thumb_rel = format!("thumbs/{id}.jpg");
            let thumb_path = self.root_dir.join(&thumb_rel);
            let thumb_ok =
                extract_thumb_ffmpeg(file_path.to_str().unwrap_or_default(), None, &thumb_path)
                    .await;

            let item = MediaItem {
                id,
                kind: MediaItemKind::Video,
                title,
                created_at_ms: now_ms,
                file_rel: Some(file_rel),
                youtube_url: None,
                thumb_rel: thumb_ok.then_some(thumb_rel),
                width: w,
                height: h,
                default_projection: ProjectionSettings::default(),
            };
            self.upsert_item(item.clone())?;
            return Ok(item);
        }

        // Image path (decode via image crate, fallback to ffmpeg for webp/gif/avif)
        let img = if let Ok(dec) = image::load_from_memory(bytes) {
            dec.to_rgb8()
        } else {
            let tmp_in = self.root_dir.join(format!("files/{id}_raw.{ext}"));
            let tmp_out = self.root_dir.join(format!("files/{id}.png"));
            fs::write(&tmp_in, bytes)?;
            let status = Command::new("ffmpeg")
                .args(["-y", "-i"])
                .arg(&tmp_in)
                .args(["-vframes", "1", "-vf", "scale=512:-2"])
                .arg(&tmp_out)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
            let _ = fs::remove_file(&tmp_in);
            if !status.is_ok_and(|s| s.success()) {
                bail!("unsupported image/video format '.{ext}'");
            }
            let raw = fs::read(&tmp_out)?;
            image::load_from_memory(&raw)?.to_rgb8()
        };

        let (ow, oh) = img.dimensions();
        let resized = if ow > 512 || oh > 512 {
            let scale = 512.0 / (ow.max(oh) as f32);
            let nw = ((ow as f32 * scale).round() as u32).max(2);
            let nh = ((oh as f32 * scale).round() as u32).max(2);
            image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        let (w, h) = resized.dimensions();
        let file_rel = format!("files/{id}.png");
        let file_path = self.root_dir.join(&file_rel);
        image::DynamicImage::ImageRgb8(resized)
            .save_with_format(&file_path, image::ImageFormat::Png)
            .context("save normalized png")?;

        let item = MediaItem {
            id,
            kind: MediaItemKind::Image,
            title,
            created_at_ms: now_ms,
            file_rel: Some(file_rel),
            youtube_url: None,
            thumb_rel: None,
            width: w,
            height: h,
            default_projection: ProjectionSettings::default(),
        };
        self.upsert_item(item.clone())?;
        Ok(item)
    }

    pub async fn play_youtube(
        &self,
        app: &Arc<AppState>,
        url: &str,
        device_id: Option<&str>,
        proj: Option<ProjectionSettings>,
    ) -> Result<MediaPlaybackState> {
        let trimmed = url.trim();
        if trimmed.is_empty()
            || (!trimmed.starts_with("http://") && !trimmed.starts_with("https://"))
        {
            bail!("invalid YouTube URL");
        }

        let current_proj = proj
            .clone()
            .unwrap_or_else(|| self.playback_state().projection);
        self.update_state(|s| {
            s.playing = false;
            s.phase = MediaPlaybackPhase::Resolving;
            s.title = Some(trimmed.to_string());
            s.kind = Some(MediaItemKind::Youtube);
            s.frames_rendered = 0;
            s.error = None;
            s.status_message = Some("Resolving YouTube stream URL...".into());
            s.projection = current_proj;
        });

        let info = match resolve_youtube_metadata(trimmed).await {
            Ok(i) => i,
            Err(e) => {
                let msg = format!("{e:#}");
                self.update_state(|s| {
                    s.playing = false;
                    s.phase = MediaPlaybackPhase::Error;
                    s.error = Some(msg.clone());
                    s.status_message = None;
                });
                return Err(e);
            }
        };

        self.update_state(|s| {
            s.phase = MediaPlaybackPhase::ExtractingThumb;
            s.title = Some(info.title.clone());
            s.status_message = Some("Generating preview thumbnail...".into());
        });

        let id = Uuid::now_v7().to_string();
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let thumb_rel = format!("thumbs/{id}.jpg");
        let thumb_path = self.root_dir.join(&thumb_rel);
        let thumb_ok = extract_thumb_ffmpeg(
            &info.stream_url,
            info.video_user_agent.as_deref(),
            &thumb_path,
        )
        .await;

        let item = MediaItem {
            id: id.clone(),
            kind: MediaItemKind::Youtube,
            title: info.title,
            created_at_ms: now_ms,
            file_rel: None,
            youtube_url: Some(trimmed.to_string()),
            thumb_rel: thumb_ok.then_some(thumb_rel),
            width: info.width,
            height: info.height,
            default_projection: proj.clone().unwrap_or_default(),
        };
        self.upsert_item(item.clone())?;
        self.start_playback_resolved(
            app,
            item,
            Some(info.stream_url),
            info.video_user_agent,
            info.audio_url,
            info.audio_user_agent,
            device_id,
            proj,
        )
        .await
    }

    pub async fn play_item(
        &self,
        app: &Arc<AppState>,
        item_id: &str,
        device_id: Option<&str>,
        proj: Option<ProjectionSettings>,
    ) -> Result<MediaPlaybackState> {
        let item = self
            .find_item(item_id)
            .ok_or_else(|| anyhow::anyhow!("media item not found: {item_id}"))?;
        if item.kind == MediaItemKind::Youtube {
            let yt = item
                .youtube_url
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("missing youtube url"))?;
            self.update_state(|s| {
                s.playing = false;
                s.phase = MediaPlaybackPhase::Resolving;
                s.item_id = Some(item.id.clone());
                s.title = Some(item.title.clone());
                s.kind = Some(MediaItemKind::Youtube);
                s.frames_rendered = 0;
                s.error = None;
                s.status_message = Some("Refreshing YouTube stream URL...".into());
            });
            let info = match resolve_youtube_metadata(yt).await {
                Ok(i) => i,
                Err(e) => {
                    let msg = format!("{e:#}");
                    self.update_state(|s| {
                        s.playing = false;
                        s.phase = MediaPlaybackPhase::Error;
                        s.error = Some(msg);
                        s.status_message = None;
                    });
                    return Err(e);
                }
            };
            return self
                .start_playback_resolved(
                    app,
                    item,
                    Some(info.stream_url),
                    info.video_user_agent,
                    info.audio_url,
                    info.audio_user_agent,
                    device_id,
                    proj,
                )
                .await;
        }
        self.start_playback_resolved(app, item, None, None, None, None, device_id, proj)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_playback_resolved(
        &self,
        app: &Arc<AppState>,
        item: MediaItem,
        yt_stream_url: Option<String>,
        yt_video_ua: Option<String>,
        yt_audio_url: Option<String>,
        yt_audio_ua: Option<String>,
        device_id: Option<&str>,
        proj_override: Option<ProjectionSettings>,
    ) -> Result<MediaPlaybackState> {
        self.abort_active().await;

        let handle = app.resolve_device(device_id).map_err(anyhow::Error::msg)?;
        let proj = proj_override.unwrap_or_else(|| item.default_projection.clone());

        apply_media_layer(&handle, &proj).await?;

        let mut audio_source: Option<String> = None;

        let (initial_phase, initial_frames, initial_status) = match item.kind {
            MediaItemKind::Image => {
                let rel = item
                    .file_rel
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("missing image path"))?;
                let bytes = fs::read(self.root_dir.join(rel))?;
                let img = image::load_from_memory(&bytes)?.to_rgb8();
                let (w, h) = img.dimensions();
                app.stream_hub
                    .push_equirect(MEDIA_CHANNEL, w, h, img.into_raw());
                handle.wake_render();
                (MediaPlaybackPhase::Playing, 1u64, None)
            }
            MediaItemKind::Video | MediaItemKind::Youtube => {
                let src = match item.kind {
                    MediaItemKind::Video => {
                        let rel = item
                            .file_rel
                            .as_deref()
                            .ok_or_else(|| anyhow::anyhow!("missing video path"))?;
                        self.root_dir.join(rel).to_string_lossy().into_owned()
                    }
                    MediaItemKind::Youtube => yt_stream_url
                        .clone()
                        .ok_or_else(|| anyhow::anyhow!("missing stream url"))?,
                    MediaItemKind::Image => unreachable!(),
                };
                audio_source = Some(yt_audio_url.unwrap_or_else(|| src.clone()));
                let audio_ua = yt_audio_ua.or_else(|| yt_video_ua.clone());
                let (tw, th) = scaled_dims(item.width, item.height);
                let is_loop = item.kind == MediaItemKind::Video;
                let stream_hub = Arc::clone(&app.stream_hub);
                let handle_clone = Arc::clone(&handle);
                let playback_arc = Arc::clone(&self.playback);
                let item_id_owned = item.id.clone();

                let join = tokio::spawn(async move {
                    run_ffmpeg_video_loop(
                        &src,
                        yt_video_ua.as_deref(),
                        is_loop,
                        tw,
                        th,
                        stream_hub,
                        handle_clone,
                        playback_arc,
                        item_id_owned,
                    )
                    .await;
                });
                let abort = join.abort_handle();
                let mut g = self.active.lock().await;
                *g = Some(ActiveStream {
                    abort,
                    audio_source: audio_source.clone(),
                    audio_user_agent: audio_ua,
                });
                (
                    MediaPlaybackPhase::Buffering,
                    0u64,
                    Some("Decoding video stream (waiting for first frame)...".into()),
                )
            }
        };

        let state = MediaPlaybackState {
            playing: true,
            phase: initial_phase,
            status_message: initial_status,
            frames_rendered: initial_frames,
            item_id: Some(item.id.clone()),
            title: Some(item.title.clone()),
            kind: Some(item.kind),
            audio_available: audio_source.is_some(),
            projection: proj,
            target_device_id: Some(handle.id.clone()),
            error: None,
        };
        if let Ok(mut g) = self.playback.write() {
            *g = state.clone();
        }
        Ok(state)
    }

    pub async fn update_projection(
        &self,
        app: &Arc<AppState>,
        device_id: Option<&str>,
        proj: ProjectionSettings,
    ) -> Result<MediaPlaybackState> {
        let mut cur = self.playback_state();
        cur.projection = proj.clone();
        let target = device_id
            .map(str::to_string)
            .or_else(|| cur.target_device_id.clone());
        let handle = app
            .resolve_device(target.as_deref())
            .map_err(anyhow::Error::msg)?;
        if cur.playing {
            apply_media_layer(&handle, &proj).await?;
        }
        if let Some(ref item_id) = cur.item_id {
            if let Ok(mut g) = self.items.write() {
                if let Some(it) = g.iter_mut().find(|i| &i.id == item_id) {
                    it.default_projection = proj;
                    let _ = self.save_library_locked(&g);
                }
            }
        }
        if let Ok(mut g) = self.playback.write() {
            *g = cur.clone();
        }
        Ok(cur)
    }

    pub async fn stop(
        &self,
        app: &Arc<AppState>,
        device_id: Option<&str>,
    ) -> Result<MediaPlaybackState> {
        self.abort_active().await;
        let cur = self.playback_state();
        let target = device_id
            .map(str::to_string)
            .or(cur.target_device_id.clone());
        if let Ok(h) = app.resolve_device(target.as_deref()) {
            let _ = h.remove_layer(MEDIA_LAYER_ID.into(), Some(250)).await;
        }
        let next = MediaPlaybackState {
            playing: false,
            phase: MediaPlaybackPhase::Idle,
            projection: cur.projection,
            ..Default::default()
        };
        if let Ok(mut g) = self.playback.write() {
            *g = next.clone();
        }
        Ok(next)
    }

    pub async fn delete_item(&self, app: &Arc<AppState>, item_id: &str) -> Result<()> {
        if self.playback_state().item_id.as_deref() == Some(item_id) {
            let _ = self.stop(app, None).await;
        }
        let mut g = self
            .items
            .write()
            .map_err(|_| anyhow::anyhow!("media library lock poisoned"))?;
        if let Some(pos) = g.iter().position(|x| x.id == item_id) {
            let removed = g.remove(pos);
            if let Some(rel) = removed.file_rel {
                let _ = fs::remove_file(self.root_dir.join(rel));
            }
            if let Some(rel) = removed.thumb_rel {
                let _ = fs::remove_file(self.root_dir.join(rel));
            }
            self.save_library_locked(&g)?;
        }
        Ok(())
    }

    pub async fn spawn_audio_child(&self) -> Result<tokio::process::Child> {
        let (src, ua) = {
            let g = self.active.lock().await;
            match g.as_ref() {
                Some(a) => (a.audio_source.clone(), a.audio_user_agent.clone()),
                None => (None, None),
            }
        };
        let Some(src) = src else {
            bail!("no active audio stream");
        };
        let is_local = Path::new(&src).is_file();
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-loglevel", "error"]);
        if is_local {
            cmd.args(["-stream_loop", "-1"]);
        } else {
            if let Some(ua_str) = ua.as_deref() {
                cmd.args(["-user_agent", ua_str]);
            }
            cmd.args([
                "-reconnect",
                "1",
                "-reconnect_streamed",
                "1",
                "-reconnect_delay_max",
                "5",
            ]);
        }
        cmd.args([
            "-re", "-i", &src, "-vn", "-ac", "2", "-ar", "44100", "-b:a", "128k", "-f", "mp3",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
        cmd.spawn().context("spawn ffmpeg audio proxy")
    }

    async fn abort_active(&self) {
        let mut g = self.active.lock().await;
        if let Some(active) = g.take() {
            active.abort.abort();
        }
    }
}

async fn apply_media_layer(
    handle: &Arc<crate::engine::actor::DeviceHandle>,
    proj: &ProjectionSettings,
) -> Result<()> {
    handle
        .upsert_layer(LayerUpsert {
            id: MEDIA_LAYER_ID.into(),
            z: MEDIA_LAYER_Z,
            owner: "media-player".into(),
            enabled: true,
            opacity: 1.0,
            blend: BlendMode::Normal,
            transform: Default::default(),
            lease: LeaseSpec {
                ttl_ms: None,
                on_disconnect: DisconnectPolicy::Keep,
            },
            envelope: EnvelopeSpec {
                fade_in_ms: 200,
                fade_out_ms: 250,
            },
            bindings: vec![],
            source: LayerSource::Stream(StreamConfig {
                channel: MEDIA_CHANNEL.into(),
                stale_ms: None,
                projection: proj.projection,
                scale: proj.scale,
                yaw_deg: proj.yaw_deg,
                pitch_deg: proj.pitch_deg,
                ambient_fill: proj.ambient_fill,
                mirror: proj.mirror,
                gamma: proj.gamma,
                brightness: proj.brightness,
                saturation: proj.saturation,
            }),
        })
        .await
        .map_err(anyhow::Error::msg)
}

fn resolve_ytdlp_bin() -> PathBuf {
    if let Ok(explicit) = std::env::var("GLOWBE_YTDLP_BIN") {
        let p = PathBuf::from(explicit);
        if p.exists() {
            return p;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let p = Path::new(&home).join(".local/bin/yt-dlp");
        if p.exists() {
            return p;
        }
    }
    let user_local = PathBuf::from("/home/main/.local/bin/yt-dlp");
    if user_local.exists() {
        return user_local;
    }
    PathBuf::from("yt-dlp")
}

struct YoutubeResolved {
    title: String,
    stream_url: String,
    video_user_agent: Option<String>,
    audio_url: Option<String>,
    audio_user_agent: Option<String>,
    width: u32,
    height: u32,
}

async fn resolve_youtube_metadata(url: &str) -> Result<YoutubeResolved> {
    let ytdlp = resolve_ytdlp_bin();
    let out = Command::new(&ytdlp)
        .args([
            "--no-playlist",
            "--no-warnings",
            "-j",
            "-f",
            "bestvideo[height<=480][vcodec^=avc]+bestaudio[ext=m4a]/bestvideo[height<=480]+bestaudio/best[height<=480]/best",
            url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .with_context(|| format!("run {}", ytdlp.display()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("yt-dlp failed: {}", err.trim());
    }
    let val: serde_json::Value =
        serde_json::from_slice(&out.stdout).context("parse yt-dlp json")?;
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("YouTube")
        .to_string();

    let req_formats = val.get("requested_formats").and_then(|f| f.as_array());
    let video_obj = req_formats.and_then(|arr| arr.first()).unwrap_or(&val);
    let audio_obj = req_formats.and_then(|arr| arr.get(1));

    let width = video_obj
        .get("width")
        .and_then(|v| v.as_u64())
        .or_else(|| val.get("width").and_then(|v| v.as_u64()))
        .unwrap_or(256) as u32;
    let height = video_obj
        .get("height")
        .and_then(|v| v.as_u64())
        .or_else(|| val.get("height").and_then(|v| v.as_u64()))
        .unwrap_or(144) as u32;

    let stream_url = video_obj
        .get("url")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow::anyhow!("yt-dlp returned no stream url"))?;

    let video_user_agent = video_obj
        .get("http_headers")
        .and_then(|h| h.get("User-Agent"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            val.get("http_headers")
                .and_then(|h| h.get("User-Agent"))
                .and_then(|v| v.as_str())
        })
        .map(str::to_string);

    let audio_url = audio_obj
        .and_then(|f| f.get("url"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let audio_user_agent = audio_obj
        .and_then(|f| f.get("http_headers"))
        .and_then(|h| h.get("User-Agent"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    Ok(YoutubeResolved {
        title,
        stream_url,
        video_user_agent,
        audio_url,
        audio_user_agent,
        width: width.max(2),
        height: height.max(2),
    })
}

async fn probe_video_dims(path: &Path) -> Option<(u32, u32)> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=s=x:p=0",
        ])
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    let (w, h) = txt.trim().split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

async fn extract_thumb_ffmpeg(src: &str, user_agent: Option<&str>, dst: &Path) -> bool {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-loglevel", "error"]);
    if let Some(ua) = user_agent {
        cmd.args(["-user_agent", ua]);
    }
    cmd.args(["-i", src, "-vframes", "1", "-vf", "scale=320:-2"])
        .arg(dst)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status()
        .await
        .is_ok_and(|s| s.success())
}

fn scaled_dims(orig_w: u32, orig_h: u32) -> (u32, u32) {
    let tw = 256u32;
    let raw_h = ((tw as f64) * (orig_h.max(2) as f64) / (orig_w.max(2) as f64)).round() as u32;
    let th = (raw_h & !1).clamp(64, 256);
    (tw, th)
}

#[allow(clippy::too_many_arguments)]
async fn run_ffmpeg_video_loop(
    src: &str,
    user_agent: Option<&str>,
    is_loop: bool,
    w: u32,
    h: u32,
    stream_hub: Arc<crate::sources::stream::StreamHub>,
    handle: Arc<crate::engine::actor::DeviceHandle>,
    playback: Arc<RwLock<MediaPlaybackState>>,
    item_id: String,
) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-loglevel", "error"]);
    if is_loop {
        cmd.args(["-stream_loop", "-1"]);
    } else {
        if let Some(ua) = user_agent {
            cmd.args(["-user_agent", ua]);
        }
        cmd.args([
            "-reconnect",
            "1",
            "-reconnect_streamed",
            "1",
            "-reconnect_delay_max",
            "5",
        ]);
    }
    let vf_arg = format!("scale={w}:{h}:flags=bilinear,format=rgb24");
    cmd.args([
        "-re", "-i", src, "-an", "-vf", &vf_arg, "-r", "24", "-f", "rawvideo", "-pix_fmt", "rgb24",
        "pipe:1",
    ])
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            warn!("ffmpeg video spawn failed: {e}");
            if let Ok(mut g) = playback.write() {
                if g.item_id.as_deref() == Some(&item_id) {
                    g.playing = false;
                    g.phase = MediaPlaybackPhase::Error;
                    g.error = Some(format!("ffmpeg spawn failed: {e}"));
                }
            }
            return;
        }
    };
    let Some(mut stdout) = child.stdout.take() else {
        return;
    };
    let stderr_handle = child.stderr.take().map(|mut stderr| {
        tokio::spawn(async move {
            let mut buf = Vec::with_capacity(2048);
            let _ = (&mut stderr).take(4096).read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).trim().to_string()
        })
    });

    info!(w, h, item_id = %item_id, "started media ffmpeg video stream");
    let frame_bytes = (w * h * 3) as usize;
    let mut buf = vec![0u8; frame_bytes];
    let mut frames = 0u64;
    loop {
        if stdout.read_exact(&mut buf).await.is_err() {
            break;
        }
        frames += 1;
        stream_hub.push_equirect(MEDIA_CHANNEL, w, h, buf.clone());
        handle.wake_render();
        if frames == 1 || frames.is_multiple_of(12) {
            if let Ok(mut g) = playback.write() {
                if g.item_id.as_deref() == Some(&item_id) {
                    g.phase = MediaPlaybackPhase::Playing;
                    g.status_message = None;
                    g.error = None;
                    g.frames_rendered = frames;
                }
            }
        }
    }

    let status = child.wait().await;
    let stderr_txt = match stderr_handle {
        Some(t) => t.await.unwrap_or_default(),
        None => String::new(),
    };

    if frames == 0 || !status.as_ref().is_ok_and(|s| s.success()) {
        let err_msg = if !stderr_txt.is_empty() {
            stderr_txt
        } else {
            format!("ffmpeg ended unexpectedly after {frames} frames")
        };
        warn!(item_id = %item_id, error = %err_msg, "media video stream ended with error");
        if let Ok(mut g) = playback.write() {
            if g.item_id.as_deref() == Some(&item_id) {
                g.playing = false;
                g.phase = MediaPlaybackPhase::Error;
                g.status_message = None;
                g.error = Some(err_msg);
            }
        }
    } else if !is_loop {
        // Non-loop stream completed cleanly
        if let Ok(mut g) = playback.write() {
            if g.item_id.as_deref() == Some(&item_id) {
                g.playing = false;
                g.phase = MediaPlaybackPhase::Idle;
                g.frames_rendered = frames;
            }
        }
    }
}

fn load_library(path: &Path) -> Vec<MediaItem> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<LibraryFile>(&raw)
        .map(|f| f.items)
        .unwrap_or_default()
}
