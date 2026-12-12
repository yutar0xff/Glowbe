use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tracing::info;

use glowbe_runtime::audio::AudioEngine;
use glowbe_runtime::config;
use glowbe_runtime::device::udp_v2;
use glowbe_runtime::devices::{devices_json_path, DeviceRegistry};
use glowbe_runtime::engine::app::AppState;
use glowbe_runtime::layouts;
use glowbe_runtime::transport::{http, mcp, osc, udp_ingest};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let is_mcp_stdio = args.first().is_some_and(|a| a == "mcp-stdio");

    if is_mcp_stdio {
        tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| "glowbe_runtime=warn".into()),
            )
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| "glowbe_runtime=info".into()),
            )
            .init();
    }

    let config_path = if is_mcp_stdio {
        args.get(1).cloned().unwrap_or_else(|| "config.toml".into())
    } else {
        args.first()
            .cloned()
            .unwrap_or_else(|| "config.toml".into())
    };
    let config = config::load(Path::new(&config_path))
        .with_context(|| format!("load config {}", config_path))?;

    let compiled_dir = resolve_asset_dir(config.assets.compiled_dir.as_deref(), "assets/compiled")?;
    let repo_root = find_repo_root()?;
    layouts::ensure_preset_compiled(&repo_root, &compiled_dir).context("preset layouts")?;
    let media_library_dir = resolve_asset_dir(
        config.assets.media_library_dir.as_deref(),
        "assets/media_library",
    )?;
    std::fs::create_dir_all(&media_library_dir)?;

    let devices_path = devices_json_path(&config).context("devices path")?;
    let registry = DeviceRegistry::load_or_seed(devices_path, &compiled_dir).context("devices")?;

    let text_font = load_text_font(&config);
    let audio = AudioEngine::new();
    if let Some(ref id) = config.audio.default_input {
        if let Err(e) = audio.select_input(Some(id.as_str())) {
            tracing::warn!("audio default_input '{id}': {e}");
        }
    }

    let app = AppState::init(
        config.clone(),
        registry,
        repo_root,
        compiled_dir,
        media_library_dir,
        text_font,
        audio,
    )
    .context("init app state")?;

    if is_mcp_stdio {
        return run_mcp_stdio(app).await;
    }

    // Spawn Wire v2 uplink listener (HELLO / STATUS / INPUT_EVENT)
    tokio::spawn(udp_v2::run_uplink_listener(
        config.output.status_port,
        Arc::clone(&app),
    ));

    // Spawn Local UDP GB2B binary frame ingest
    tokio::spawn(udp_ingest::run_udp_ingest(
        config.ingest.udp_stream_port,
        Arc::clone(&app),
    ));

    // Spawn OSC UDP server
    if config.ingest.osc_enabled {
        tokio::spawn(osc::run_osc_server(
            config.ingest.osc_port,
            Arc::clone(&app),
        ));
    }

    let bind: SocketAddr = config.server.bind.parse().context("server.bind")?;
    let router = http::router(Arc::clone(&app));
    let listener = TcpListener::bind(bind).await.context("bind http")?;
    info!(
        "Glowbe v2 runtime listening on http://{bind} (WS: /v2/ws, MCP: /mcp, OpenAPI: /v2/openapi.json)"
    );

    axum::serve(listener, router)
        .with_graceful_shutdown(wait_for_shutdown())
        .await
        .context("http serve")?;
    Ok(())
}

async fn run_mcp_stdio(app: Arc<AppState>) -> Result<()> {
    let stdin = BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    let mut lines = stdin.lines();
    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        if let Some(resp) = mcp::handle_mcp_jsonrpc(&app, &req).await {
            let out = serde_json::to_string(&resp)? + "\n";
            stdout.write_all(out.as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

async fn wait_for_shutdown() {
    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::error!("failed to listen for Ctrl+C: {e}");
            return;
        }
        info!("received Ctrl+C, shutting down");
    };

    #[cfg(unix)]
    let other = async {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = signal(SignalKind::terminate()).ok();
        let mut sighup = signal(SignalKind::hangup()).ok();
        tokio::select! {
            _ = async { if let Some(ref mut s) = sigterm { let _ = s.recv().await; } else { std::future::pending::<()>().await; } } => {
                info!("received SIGTERM, shutting down");
            }
            _ = async { if let Some(ref mut s) = sighup { let _ = s.recv().await; } else { std::future::pending::<()>().await; } } => {
                info!("received SIGHUP, shutting down");
            }
        }
    };

    #[cfg(not(unix))]
    let other = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = other => {},
    }
}

fn resolve_asset_dir(cfg_val: Option<&str>, default_rel: &str) -> Result<PathBuf> {
    if let Some(p) = cfg_val {
        let pb = PathBuf::from(p);
        if pb.is_absolute() {
            return Ok(pb);
        }
        return Ok(std::env::current_dir().context("cwd")?.join(pb));
    }
    find_repo_root().map(|r| r.join(default_rel))
}

fn text_font_path(config: &config::Config) -> Result<PathBuf> {
    resolve_asset_dir(
        config.assets.text_font_path.as_deref(),
        "assets/text/NotoSansJP.ttf",
    )
}

fn load_text_font(config: &config::Config) -> Option<Arc<fontdue::Font>> {
    let path = text_font_path(config).ok()?;
    let bytes = std::fs::read(&path).ok()?;
    match fontdue::Font::from_bytes(bytes.as_slice(), fontdue::FontSettings::default()) {
        Ok(font) => {
            info!("text font loaded: {}", path.display());
            Some(Arc::new(font))
        }
        Err(e) => {
            tracing::warn!("text font parse failed ({}): {e}", path.display());
            None
        }
    }
}

fn find_repo_root() -> Result<PathBuf> {
    let mut dir = std::env::current_dir().context("cwd")?;
    loop {
        if dir.join("assets/compiled").is_dir() {
            return Ok(dir);
        }
        if !dir.pop() {
            anyhow::bail!("could not find repo root (assets/compiled)");
        }
    }
}
