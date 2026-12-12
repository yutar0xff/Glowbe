use std::fs;
use std::path::Path;

use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub output: Output,
    pub server: Server,
    #[serde(default)]
    pub ingest: Ingest,
    #[serde(default)]
    pub assets: Assets,
    #[serde(default)]
    pub audio: Audio,
    #[serde(default)]
    pub defaults: Defaults,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Output {
    #[serde(default = "default_udp_port")]
    pub udp_port: u16,
    #[serde(default = "default_status_port")]
    pub status_port: u16,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            udp_port: default_udp_port(),
            status_port: default_status_port(),
        }
    }
}

fn default_udp_port() -> u16 {
    49152
}

fn default_status_port() -> u16 {
    49153
}

#[derive(Debug, Clone, Deserialize)]
pub struct Server {
    #[serde(default = "default_bind")]
    pub bind: String,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            bind: default_bind(),
        }
    }
}

fn default_bind() -> String {
    "0.0.0.0:8748".into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct Ingest {
    #[serde(default = "default_udp_stream_port")]
    pub udp_stream_port: u16,
    #[serde(default = "default_osc_port")]
    pub osc_port: u16,
    #[serde(default = "default_osc_enabled")]
    pub osc_enabled: bool,
}

impl Default for Ingest {
    fn default() -> Self {
        Self {
            udp_stream_port: default_udp_stream_port(),
            osc_port: default_osc_port(),
            osc_enabled: default_osc_enabled(),
        }
    }
}

fn default_udp_stream_port() -> u16 {
    49160
}

fn default_osc_port() -> u16 {
    9000
}

fn default_osc_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Assets {
    #[serde(default)]
    pub compiled_dir: Option<String>,
    #[serde(default)]
    pub media_library_dir: Option<String>,
    #[serde(default)]
    pub themes_dir: Option<String>,
    #[serde(default)]
    pub devices_path: Option<String>,
    #[serde(default)]
    pub text_font_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Audio {
    #[serde(default)]
    pub default_input: Option<String>,
    #[serde(default = "default_analysis_hz")]
    pub analysis_hz: u32,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            default_input: None,
            analysis_hz: default_analysis_hz(),
        }
    }
}

fn default_analysis_hz() -> u32 {
    60
}

#[derive(Debug, Clone, Deserialize)]
pub struct Defaults {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_agent_state")]
    pub agent_state: String,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            agent_state: default_agent_state(),
        }
    }
}

fn default_theme() -> String {
    "agent".into()
}

fn default_agent_state() -> String {
    "idle".into()
}

pub fn load(path: &Path) -> Result<Config> {
    let raw = fs::read_to_string(path)?;
    let cfg: Config = toml::from_str(&raw)?;
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_config_ok() {
        let raw = r#"
[output]
udp_port = 49152
[server]
bind = "0.0.0.0:8748"
"#;
        let cfg: Config = toml::from_str(raw).unwrap();
        assert_eq!(cfg.output.udp_port, 49152);
        assert_eq!(cfg.ingest.osc_port, 9000);
        assert_eq!(cfg.ingest.udp_stream_port, 49160);
        assert_eq!(cfg.defaults.theme, "agent");
    }

    #[test]
    fn ignores_retired_asset_dir_keys() {
        let raw = r#"
[output]
udp_port = 49152
[server]
bind = "0.0.0.0:8748"
[assets]
clips_dir = "assets/clips"
sources_dir = "assets/sources"
uploads_dir = "assets/uploads"
media_library_dir = "assets/media_library"
"#;
        let cfg: Config = toml::from_str(raw).unwrap();
        assert_eq!(
            cfg.assets.media_library_dir.as_deref(),
            Some("assets/media_library")
        );
    }
}
