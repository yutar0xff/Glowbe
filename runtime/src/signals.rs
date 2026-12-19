//! Reactive Signal Bus connecting audio analysis, voice/viseme, sensors, and OSC/WS inputs
//! to layer bindings and shaders.

use std::collections::BTreeMap;
use std::sync::RwLock;
use std::time::Instant;

use crate::audio::BAND_COUNT;

#[derive(Debug, Clone)]
pub struct SignalEntry {
    pub value: f32,
    pub decay_per_sec: f32,
    pub updated_at: Instant,
}

#[derive(Debug, Clone)]
pub struct SignalSnapshot {
    pub rms: f32,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub centroid: f32,
    pub flux: f32,
    pub onset: f32,
    pub bands: [f32; BAND_COUNT],
    pub speech_level: f32,
    pub viseme_open: f32,
    pub viseme_width: f32,
    pub imu_yaw: f32,
    pub imu_pitch: f32,
    pub imu_roll: f32,
    pub touch_active: f32,
    pub touch_yaw: f32,
    pub touch_pitch: f32,
    pub custom: BTreeMap<String, f32>,
}

impl Default for SignalSnapshot {
    fn default() -> Self {
        Self {
            rms: 0.0,
            low: 0.0,
            mid: 0.0,
            high: 0.0,
            centroid: 0.0,
            flux: 0.0,
            onset: 0.0,
            bands: [0.0; BAND_COUNT],
            speech_level: 0.0,
            viseme_open: 0.0,
            viseme_width: 0.6,
            imu_yaw: 0.0,
            imu_pitch: 0.0,
            imu_roll: 0.0,
            touch_active: 0.0,
            touch_yaw: 0.0,
            touch_pitch: 0.0,
            custom: BTreeMap::new(),
        }
    }
}

impl SignalSnapshot {
    pub fn get(&self, name: &str) -> Option<f32> {
        match name {
            "audio.rms" | "rms" => Some(self.rms),
            "audio.low" | "low" | "bass" => Some(self.low),
            "audio.mid" | "mid" => Some(self.mid),
            "audio.high" | "high" => Some(self.high),
            "audio.centroid" | "centroid" => Some(self.centroid),
            "audio.flux" | "flux" => Some(self.flux),
            "audio.onset" | "onset" => Some(self.onset),
            "speech.level" | "speech" => Some(self.speech_level),
            "speech.viseme_open" | "viseme.open" => Some(self.viseme_open),
            "speech.viseme_width" | "viseme.width" => Some(self.viseme_width),
            "imu.yaw" => Some(self.imu_yaw),
            "imu.pitch" => Some(self.imu_pitch),
            "imu.roll" => Some(self.imu_roll),
            "touch.active" => Some(self.touch_active),
            "touch.yaw" => Some(self.touch_yaw),
            "touch.pitch" => Some(self.touch_pitch),
            other => {
                if let Some(rest) = other.strip_prefix("audio.bands.") {
                    if let Ok(idx) = rest.parse::<usize>() {
                        return self.bands.get(idx).copied();
                    }
                }
                self.custom.get(other).copied()
            }
        }
    }

    pub fn to_map(&self) -> BTreeMap<String, f32> {
        let mut map = BTreeMap::new();
        map.insert("audio.rms".into(), self.rms);
        map.insert("audio.low".into(), self.low);
        map.insert("audio.mid".into(), self.mid);
        map.insert("audio.high".into(), self.high);
        map.insert("audio.centroid".into(), self.centroid);
        map.insert("audio.flux".into(), self.flux);
        map.insert("audio.onset".into(), self.onset);
        map.insert("speech.level".into(), self.speech_level);
        map.insert("speech.viseme_open".into(), self.viseme_open);
        map.insert("speech.viseme_width".into(), self.viseme_width);
        map.insert("imu.yaw".into(), self.imu_yaw);
        map.insert("imu.pitch".into(), self.imu_pitch);
        map.insert("imu.roll".into(), self.imu_roll);
        map.insert("touch.active".into(), self.touch_active);
        map.insert("touch.yaw".into(), self.touch_yaw);
        map.insert("touch.pitch".into(), self.touch_pitch);
        for (k, &v) in &self.custom {
            map.insert(k.clone(), v);
        }
        map
    }
}

struct BusInner {
    snap: SignalSnapshot,
    custom_entries: BTreeMap<String, SignalEntry>,
    last_tick: Instant,
}

pub struct SignalBus {
    inner: RwLock<BusInner>,
}

impl Default for SignalBus {
    fn default() -> Self {
        Self::new()
    }
}

impl SignalBus {
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(BusInner {
                snap: SignalSnapshot::default(),
                custom_entries: BTreeMap::new(),
                last_tick: Instant::now(),
            }),
        }
    }

    pub fn set(&self, name: &str, value: f32, decay_per_sec: Option<f32>) {
        if !value.is_finite() {
            return;
        }
        let Ok(mut g) = self.inner.write() else {
            return;
        };
        let now = Instant::now();
        match name {
            "audio.rms" | "rms" => g.snap.rms = value,
            "audio.low" | "low" | "bass" => g.snap.low = value,
            "audio.mid" | "mid" => g.snap.mid = value,
            "audio.high" | "high" => g.snap.high = value,
            "audio.centroid" | "centroid" => g.snap.centroid = value,
            "audio.flux" | "flux" => g.snap.flux = value,
            "audio.onset" | "onset" => g.snap.onset = value,
            "speech.level" | "speech" => g.snap.speech_level = value.clamp(0.0, 1.0),
            "speech.viseme_open" | "viseme.open" => g.snap.viseme_open = value.clamp(0.0, 1.0),
            "speech.viseme_width" | "viseme.width" => g.snap.viseme_width = value.clamp(0.0, 1.0),
            "imu.yaw" => g.snap.imu_yaw = value,
            "imu.pitch" => g.snap.imu_pitch = value,
            "imu.roll" => g.snap.imu_roll = value,
            "touch.active" => g.snap.touch_active = value.clamp(0.0, 1.0),
            "touch.yaw" => g.snap.touch_yaw = value,
            "touch.pitch" => g.snap.touch_pitch = value,
            other => {
                g.snap.custom.insert(other.to_string(), value);
                g.custom_entries.insert(
                    other.to_string(),
                    SignalEntry {
                        value,
                        decay_per_sec: decay_per_sec.unwrap_or(0.0).max(0.0),
                        updated_at: now,
                    },
                );
            }
        }
    }

    pub fn set_many<'a>(&self, pairs: impl IntoIterator<Item = (&'a str, f32)>) {
        let Ok(mut g) = self.inner.write() else {
            return;
        };
        let now = Instant::now();
        for (name, value) in pairs {
            if !value.is_finite() {
                continue;
            }
            match name {
                "speech.level" | "speech" => g.snap.speech_level = value.clamp(0.0, 1.0),
                "speech.viseme_open" | "viseme.open" => {
                    g.snap.viseme_open = value.clamp(0.0, 1.0);
                }
                "speech.viseme_width" | "viseme.width" => {
                    g.snap.viseme_width = value.clamp(0.0, 1.0);
                }
                "imu.yaw" => g.snap.imu_yaw = value,
                "imu.pitch" => g.snap.imu_pitch = value,
                "imu.roll" => g.snap.imu_roll = value,
                "touch.active" => g.snap.touch_active = value.clamp(0.0, 1.0),
                "touch.yaw" => g.snap.touch_yaw = value,
                "touch.pitch" => g.snap.touch_pitch = value,
                other => {
                    g.snap.custom.insert(other.to_string(), value);
                    g.custom_entries.insert(
                        other.to_string(),
                        SignalEntry {
                            value,
                            decay_per_sec: 0.0,
                            updated_at: now,
                        },
                    );
                }
            }
        }
    }

    pub fn update_audio_from_engine(
        &self,
        audio: &crate::audio::AudioEngine,
        speech_from_audio: bool,
    ) {
        audio.tick_analyze(0.35, 0.14);
        let (frame, bands) = audio.analysis_levels();
        let Ok(mut g) = self.inner.write() else {
            return;
        };
        g.snap.rms = frame.rms;
        g.snap.low = frame.low;
        g.snap.mid = frame.mid;
        g.snap.high = frame.high;
        g.snap.centroid = frame.centroid;
        g.snap.flux = frame.flux;
        g.snap.onset = frame.onset;
        for (i, b) in bands.iter().take(BAND_COUNT).enumerate() {
            g.snap.bands[i] = *b;
        }
        if speech_from_audio && audio.is_connected() {
            g.snap.speech_level = (frame.rms * 1.45).clamp(0.0, 1.0);
        }
    }

    /// Advance decaying signals and return an immutable snapshot for the current frame.
    pub fn step_and_snapshot(&self, now: Instant) -> SignalSnapshot {
        let Ok(mut g) = self.inner.write() else {
            return SignalSnapshot::default();
        };
        let dt = now
            .saturating_duration_since(g.last_tick)
            .as_secs_f32()
            .min(0.2);
        g.last_tick = now;
        if dt > 0.0 {
            let mut updates = Vec::new();
            for (k, entry) in &mut g.custom_entries {
                if entry.decay_per_sec > 0.0 && entry.value != 0.0 {
                    let sign = entry.value.signum();
                    let next = (entry.value.abs() - entry.decay_per_sec * dt).max(0.0) * sign;
                    entry.value = next;
                    updates.push((k.clone(), next));
                }
            }
            for (k, v) in updates {
                g.snap.custom.insert(k, v);
            }
        }
        g.snap.clone()
    }

    pub fn snapshot(&self) -> SignalSnapshot {
        self.inner
            .read()
            .map(|g| g.snap.clone())
            .unwrap_or_default()
    }
}
