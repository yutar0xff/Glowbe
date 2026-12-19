//! Persistent device registry (`devices.json`) supporting physical ESP32 and virtual spheres.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use uuid::{Uuid, Version};

use crate::config::Config;
use crate::master_tone::clamp_brightness;

pub use crate::master_tone::DEFAULT_MASTER_BRIGHTNESS;

pub const DEFAULT_OUTPUT_FPS: u32 = 120;
pub const FRONT_YAW_DEG_MIN: f64 = -180.0;
pub const FRONT_YAW_DEG_MAX: f64 = 180.0;
pub const DEFAULT_LED_GAMMA: f64 = 1.0;
pub const DEFAULT_COLOR_BALANCE: [f64; 3] = [1.0, 1.0, 1.0];

pub fn clamp_led_gamma(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.4, 3.0)
    } else {
        DEFAULT_LED_GAMMA
    }
}

pub fn clamp_color_balance(cb: [f64; 3]) -> [f64; 3] {
    [
        if cb[0].is_finite() {
            cb[0].clamp(0.1, 1.5)
        } else {
            1.0
        },
        if cb[1].is_finite() {
            cb[1].clamp(0.1, 1.5)
        } else {
            1.0
        },
        if cb[2].is_finite() {
            cb[2].clamp(0.1, 1.5)
        } else {
            1.0
        },
    ]
}

pub fn clamp_front_yaw_deg(deg: f64) -> f64 {
    if deg.is_finite() {
        deg.clamp(FRONT_YAW_DEG_MIN, FRONT_YAW_DEG_MAX)
    } else {
        0.0
    }
}

pub fn new_device_id() -> String {
    Uuid::now_v7().to_string()
}

pub fn is_uuid_v7(id: &str) -> bool {
    Uuid::parse_str(id)
        .ok()
        .is_some_and(|u| u.get_version() == Some(Version::SortRand))
}

pub fn normalize_mdns_hostname(raw: &str) -> Option<String> {
    let mut s = raw.trim().trim_end_matches('.').to_string();
    if s.is_empty() {
        return None;
    }
    if let Some(stripped) = s.strip_suffix(".local") {
        s = stripped.trim_end_matches('.').to_string();
    }
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn mdns_hosts_match(a: &str, b: &str) -> bool {
    match (normalize_mdns_hostname(a), normalize_mdns_hostname(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

fn validate_device_id(id: &str) -> Result<()> {
    if !is_uuid_v7(id) {
        anyhow::bail!("device id must be UUID version 7");
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    #[default]
    Esp32,
    Virtual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PixelFormat {
    #[default]
    Rgb888,
    Rgb565,
}

impl PixelFormat {
    pub fn as_wire_code(self) -> u8 {
        match self {
            Self::Rgb888 => 0,
            Self::Rgb565 => 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRecord {
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub kind: DeviceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_uid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub esp_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mdns_hostname: Option<String>,
    pub layout_id: String,
    pub output_fps: u32,
    #[serde(default)]
    pub pixel_format: PixelFormat,
    #[serde(default = "default_low_latency")]
    pub low_latency: bool,
    #[serde(default = "default_master_brightness")]
    pub master_brightness: f64,
    #[serde(default)]
    pub front_yaw_deg: f64,
    #[serde(default = "default_led_gamma")]
    pub led_gamma: f64,
    #[serde(default = "default_color_balance")]
    pub color_balance: [f64; 3],
}

fn default_low_latency() -> bool {
    true
}

fn default_master_brightness() -> f64 {
    DEFAULT_MASTER_BRIGHTNESS
}

fn default_led_gamma() -> f64 {
    DEFAULT_LED_GAMMA
}

fn default_color_balance() -> [f64; 3] {
    DEFAULT_COLOR_BALANCE
}

fn clamp_record(rec: &mut DeviceRecord) {
    rec.master_brightness = clamp_brightness(rec.master_brightness);
    rec.front_yaw_deg = clamp_front_yaw_deg(rec.front_yaw_deg);
    rec.output_fps = rec.output_fps.clamp(1, 165);
    rec.led_gamma = clamp_led_gamma(rec.led_gamma);
    rec.color_balance = clamp_color_balance(rec.color_balance);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DevicesFile {
    format: String,
    version: u32,
    devices: Vec<DeviceRecord>,
}

impl DevicesFile {
    fn from_devices(devices: Vec<DeviceRecord>) -> Self {
        Self {
            format: "glowbe-devices".into(),
            version: 2,
            devices,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeviceRegistry {
    path: PathBuf,
    devices: Vec<DeviceRecord>,
}

impl DeviceRegistry {
    pub fn devices(&self) -> &[DeviceRecord] {
        &self.devices
    }

    pub fn load_or_seed(path: PathBuf, compiled_dir: &Path) -> Result<Self> {
        if path.exists() {
            let raw =
                fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
            let file: DevicesFile =
                serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
            if file.format != "glowbe-devices" || (file.version != 1 && file.version != 2) {
                anyhow::bail!("unsupported devices file format/version");
            }
            let mut devices = file.devices;
            let mut changed = file.version != 2;
            for d in &mut devices {
                if !is_uuid_v7(&d.id) {
                    d.id = new_device_id();
                    changed = true;
                }
                let prev_b = d.master_brightness;
                clamp_record(d);
                if d.master_brightness != prev_b {
                    changed = true;
                }
            }
            // Ensure at least one virtual device exists when migrating from v1 so AI/Studio always
            // has a software-renderable target even when hardware is powered off.
            if file.version == 1 && !devices.iter().any(|d| d.kind == DeviceKind::Virtual) {
                devices.insert(0, default_virtual_device());
                changed = true;
            }
            let reg = Self { path, devices };
            reg.validate_all(compiled_dir)?;
            if changed {
                reg.save()?;
            }
            return Ok(reg);
        }

        tracing::info!(
            path = %path.display(),
            "creating devices.json with default v2 devices"
        );
        let reg = Self {
            path,
            devices: default_demo_devices(),
        };
        reg.validate_all(compiled_dir)?;
        reg.save()?;
        Ok(reg)
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create dir {}", parent.display()))?;
        }
        let file = DevicesFile::from_devices(self.devices.clone());
        let tmp = self.path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(&file).context("serialize devices")?;
        fs::write(&tmp, &json).with_context(|| format!("write {}", tmp.display()))?;
        if self.path.exists() {
            let bak = self.path.with_extension("json.bak");
            let _ = fs::copy(&self.path, &bak);
        }
        fs::rename(&tmp, &self.path).with_context(|| format!("rename {}", self.path.display()))?;
        Ok(())
    }

    pub fn upsert(&mut self, mut rec: DeviceRecord, compiled_dir: &Path) -> Result<()> {
        rec.mdns_hostname = rec
            .mdns_hostname
            .as_deref()
            .and_then(normalize_mdns_hostname);
        clamp_record(&mut rec);
        validate_record(&rec, compiled_dir)?;
        let replace_id = self
            .devices
            .iter()
            .any(|d| d.id == rec.id)
            .then_some(rec.id.as_str());
        validate_unique_ips(&self.devices, &rec, replace_id)?;
        if let Some(i) = self.devices.iter().position(|d| d.id == rec.id) {
            self.devices[i] = rec;
        } else {
            self.devices.push(rec);
        }
        self.save()
    }

    pub fn update_master_brightness(&mut self, id: &str, brightness: f64) -> Result<()> {
        let pos = self
            .devices
            .iter()
            .position(|d| d.id == id)
            .ok_or_else(|| anyhow::anyhow!("device not found: {id}"))?;
        self.devices[pos].master_brightness = clamp_brightness(brightness);
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<DeviceRecord> {
        if self.devices.len() <= 1 {
            anyhow::bail!("cannot remove the last registered device");
        }
        let pos = self
            .devices
            .iter()
            .position(|d| d.id == id)
            .ok_or_else(|| anyhow::anyhow!("device not found: {id}"))?;
        let removed = self.devices.remove(pos);
        self.save()?;
        Ok(removed)
    }

    pub fn validate_all(&self, compiled_dir: &Path) -> Result<()> {
        let mut seen_id = HashMap::new();
        let mut seen_ip = HashMap::new();
        for d in &self.devices {
            validate_record(d, compiled_dir)?;
            if seen_id.insert(d.id.clone(), true).is_some() {
                anyhow::bail!("duplicate device id: {}", d.id);
            }
            if let Some(ip) = d.esp_ip_host() {
                if seen_ip.insert(ip.to_string(), d.id.clone()).is_some() {
                    anyhow::bail!("duplicate esp_ip: {ip}");
                }
            }
        }
        Ok(())
    }
}

impl DeviceRecord {
    pub fn esp_ip_host(&self) -> Option<&str> {
        self.esp_ip
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    pub fn mdns_host(&self) -> Option<&str> {
        self.mdns_hostname
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

fn default_virtual_device() -> DeviceRecord {
    DeviceRecord {
        id: "01900000-0000-7000-8000-000000000000".into(),
        display_name: "Virtual Sphere (60 panels)".into(),
        kind: DeviceKind::Virtual,
        device_uid: None,
        esp_ip: None,
        mdns_hostname: None,
        layout_id: "geodesic-2v-60".into(),
        output_fps: 60,
        pixel_format: PixelFormat::Rgb888,
        low_latency: true,
        master_brightness: DEFAULT_MASTER_BRIGHTNESS,
        front_yaw_deg: 0.0,
        led_gamma: DEFAULT_LED_GAMMA,
        color_balance: DEFAULT_COLOR_BALANCE,
    }
}

fn default_demo_devices() -> Vec<DeviceRecord> {
    vec![
        default_virtual_device(),
        DeviceRecord {
            id: "01900000-0000-7000-8000-000000000002".into(),
            display_name: "60 panels".into(),
            kind: DeviceKind::Esp32,
            device_uid: None,
            esp_ip: None,
            mdns_hostname: Some("glowbe-60panels".into()),
            layout_id: "geodesic-2v-60".into(),
            output_fps: DEFAULT_OUTPUT_FPS,
            pixel_format: PixelFormat::Rgb565,
            low_latency: true,
            master_brightness: DEFAULT_MASTER_BRIGHTNESS,
            front_yaw_deg: 0.0,
            led_gamma: DEFAULT_LED_GAMMA,
            color_balance: DEFAULT_COLOR_BALANCE,
        },
        DeviceRecord {
            id: "01900000-0000-7000-8000-000000000001".into(),
            display_name: "15 panels".into(),
            kind: DeviceKind::Esp32,
            device_uid: None,
            esp_ip: None,
            mdns_hostname: Some("glowbe-15panels".into()),
            layout_id: "icosahedron-15".into(),
            output_fps: 60,
            pixel_format: PixelFormat::Rgb888,
            low_latency: true,
            master_brightness: DEFAULT_MASTER_BRIGHTNESS,
            front_yaw_deg: 0.0,
            led_gamma: DEFAULT_LED_GAMMA,
            color_balance: DEFAULT_COLOR_BALANCE,
        },
    ]
}

fn validate_record(rec: &DeviceRecord, compiled_dir: &Path) -> Result<()> {
    validate_device_id(&rec.id)?;
    if rec.layout_id.is_empty() || rec.layout_id.contains('/') || rec.layout_id.contains('\\') {
        anyhow::bail!("layout_id invalid");
    }
    if rec.output_fps == 0 {
        anyhow::bail!("output_fps must be at least 1");
    }
    let meta = compiled_dir.join(format!("{}.meta.json", rec.layout_id));
    if !meta.is_file() {
        anyhow::bail!("unknown layout_id: {}", rec.layout_id);
    }
    Ok(())
}

fn validate_unique_ips(
    existing: &[DeviceRecord],
    new_rec: &DeviceRecord,
    replace_id: Option<&str>,
) -> Result<()> {
    let Some(ip) = new_rec.esp_ip_host() else {
        return Ok(());
    };
    for d in existing {
        if replace_id == Some(d.id.as_str()) {
            continue;
        }
        if d.esp_ip_host() == Some(ip) {
            anyhow::bail!("esp_ip already used by device {}", d.id);
        }
    }
    Ok(())
}

pub fn devices_json_path(config: &Config) -> Result<PathBuf> {
    if let Some(ref p) = config.assets.devices_path {
        let pb = PathBuf::from(p);
        if pb.is_absolute() {
            return Ok(pb);
        }
        return Ok(std::env::current_dir().context("cwd")?.join(pb));
    }
    find_repo_root().map(|r| r.join("assets/devices.json"))
}

fn find_repo_root() -> Result<PathBuf> {
    let mut dir = std::env::current_dir().context("cwd")?;
    loop {
        if dir.join("assets/compiled").is_dir() {
            return Ok(dir);
        }
        if !dir.pop() {
            anyhow::bail!("could not find repo root; set [assets].devices_path");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_demo_devices_validate_and_include_virtual() {
        let demos = default_demo_devices();
        assert_eq!(demos.len(), 3);
        assert_eq!(demos[0].kind, DeviceKind::Virtual);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        for d in &demos {
            assert!(validate_record(d, &dir).is_ok());
        }
    }

    #[test]
    fn load_or_seed_creates_v2_devices_json() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let tmp = std::env::temp_dir().join(format!(
            "glowbe-v2-devices-{}.json",
            Uuid::now_v7().simple()
        ));
        let _ = fs::remove_file(&tmp);
        let reg = DeviceRegistry::load_or_seed(tmp.clone(), &dir).unwrap();
        assert_eq!(reg.devices().len(), 3);
        assert!(tmp.is_file());
        let _ = fs::remove_file(&tmp);
    }
}
