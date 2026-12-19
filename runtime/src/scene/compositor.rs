//! Spherical Linear-RGB Layer Compositor with TTL lifecycle and zero-alloc steady state.

use std::sync::Arc;
use std::time::Instant;

use fontdue::Font;

use crate::color::{linear_rgb_to_srgb, soft_tonemap};
use crate::geometry::SphereGeometry;
use crate::signals::SignalSnapshot;
use crate::sources::canvas::CanvasPrimitive;
use crate::sources::fx::{FxPulseSpec, FxStateConfig};
use crate::sources::stream::StreamHub;
use crate::sources::{render_source, LayerSource, RenderCtx, SourceRuntimeState};

use super::layer::{BlendMode, DisconnectPolicy, Layer, LayerPatch, LayerSummary, LayerUpsert};

pub struct Compositor {
    layers: Vec<Layer>,
    accum: Vec<[f32; 3]>,
    scratch: Vec<[f32; 4]>,
    transformed_geom_cache: Option<SphereGeometry>,
}

impl Default for Compositor {
    fn default() -> Self {
        Self::new()
    }
}

impl Compositor {
    pub fn new() -> Self {
        Self {
            layers: Vec::new(),
            accum: Vec::new(),
            scratch: Vec::new(),
            transformed_geom_cache: None,
        }
    }

    pub fn upsert(&mut self, spec: LayerUpsert, now: Instant) -> Result<(), String> {
        if let Some(existing) = self.layers.iter_mut().find(|l| l.id == spec.id) {
            existing.update_from_upsert(spec, now)?;
        } else {
            let layer = Layer::from_upsert(spec, now)?;
            self.layers.push(layer);
        }
        self.sort_layers();
        Ok(())
    }

    pub fn patch(&mut self, patch: LayerPatch, now: Instant) -> Result<(), String> {
        let Some(layer) = self.layers.iter_mut().find(|l| l.id == patch.id) else {
            return Err(format!("unknown layer: {}", patch.id));
        };
        if let Some(z) = patch.z {
            layer.z = z;
        }
        if let Some(en) = patch.enabled {
            layer.enabled = en;
        }
        if let Some(op) = patch.opacity {
            layer.opacity = op.clamp(0.0, 2.0);
        }
        if let Some(bl) = patch.blend {
            layer.blend = bl;
        }
        if let Some(tr) = patch.transform {
            layer.transform = tr;
        }
        if let Some(ttl) = patch.ttl_ms {
            layer.ttl_ms = Some(ttl);
            layer.expires_at = Some(now + std::time::Duration::from_millis(ttl));
            layer.fading_out_since = None;
        }
        if let Some(b) = patch.bindings {
            layer.bindings = b;
        }
        if let Some(src_patch) = patch.source_patch {
            let mut val = serde_json::to_value(&layer.source).map_err(|e| e.to_string())?;
            merge_json(&mut val, &src_patch);
            let next: LayerSource = serde_json::from_value(val).map_err(|e| e.to_string())?;
            crate::sources::sync_runtime_state(&next, &mut layer.runtime)?;
            layer.source = next;
        }
        self.sort_layers();
        Ok(())
    }

    pub fn remove(&mut self, id: &str, fade_out_ms: Option<u32>, now: Instant) -> bool {
        let Some(layer) = self.layers.iter_mut().find(|l| l.id == id) else {
            return false;
        };
        let fade = fade_out_ms.unwrap_or(layer.envelope.fade_out_ms);
        if fade > 0 {
            layer.envelope.fade_out_ms = fade;
            if layer.fading_out_since.is_none() {
                layer.fading_out_since = Some(now);
            }
        } else {
            self.layers.retain(|l| l.id != id);
        }
        true
    }

    pub fn clear(&mut self, owner: Option<&str>) {
        match owner {
            Some(o) => self.layers.retain(|l| l.owner != o),
            None => self.layers.clear(),
        }
    }

    pub fn remove_disconnected_owner(&mut self, owner: &str) -> usize {
        let before = self.layers.len();
        self.layers
            .retain(|l| !(l.owner == owner && l.on_disconnect == DisconnectPolicy::Remove));
        before - self.layers.len()
    }

    pub fn trigger_fx(&mut self, layer_id: &str, z: i32, pulse: FxPulseSpec, now: Instant) {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == layer_id) {
            if let SourceRuntimeState::Fx(ref mut fx_state) = layer.runtime {
                fx_state.push(&pulse, now);
                layer.fading_out_since = None;
                return;
            }
        }
        let mut fx_state = crate::sources::fx::FxState::default();
        fx_state.push(&pulse, now);
        self.layers.push(Layer {
            id: layer_id.to_string(),
            z,
            owner: "fx".into(),
            enabled: true,
            opacity: 1.0,
            blend: BlendMode::Add,
            transform: Default::default(),
            on_disconnect: DisconnectPolicy::Keep,
            ttl_ms: None,
            envelope: Default::default(),
            bindings: Vec::new(),
            source: LayerSource::Fx(FxStateConfig { auto_remove: true }),
            runtime: SourceRuntimeState::Fx(fx_state),
            created_at: now,
            expires_at: None,
            fading_out_since: None,
        });
        self.sort_layers();
    }

    pub fn trigger_avatar_blink(&mut self, layer_id: &str) -> bool {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == layer_id) {
            if let SourceRuntimeState::Avatar(ref mut st) = layer.runtime {
                st.trigger_blink();
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_avatar(
        &mut self,
        layer_id: &str,
        owner: &str,
        emotion: Option<crate::sources::avatar::AvatarEmotion>,
        palette: Option<crate::sources::avatar::AvatarPalette>,
        look_yaw_deg: Option<f32>,
        look_pitch_deg: Option<f32>,
        viseme_open: Option<f32>,
        viseme_width: Option<f32>,
        blink: bool,
        now: Instant,
    ) {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == layer_id) {
            if let LayerSource::Avatar(ref mut cfg) = layer.source {
                if let Some(e) = emotion {
                    cfg.emotion = e;
                }
                if let Some(p) = palette {
                    cfg.palette = p;
                }
                if let Some(y) = look_yaw_deg {
                    cfg.look_yaw_deg = y;
                }
                if let Some(p) = look_pitch_deg {
                    cfg.look_pitch_deg = p;
                }
                if let Some(vo) = viseme_open {
                    cfg.viseme_open = vo.clamp(0.0, 1.0);
                }
                if let Some(vw) = viseme_width {
                    cfg.viseme_width = vw.clamp(0.1, 1.5);
                }
                if blink {
                    if let SourceRuntimeState::Avatar(ref mut st) = layer.runtime {
                        st.trigger_blink();
                    }
                }
                return;
            }
        }

        let mut cfg = crate::sources::avatar::AvatarConfig::default();
        if let Some(e) = emotion {
            cfg.emotion = e;
        }
        if let Some(p) = palette {
            cfg.palette = p;
        }
        if let Some(y) = look_yaw_deg {
            cfg.look_yaw_deg = y;
        }
        if let Some(p) = look_pitch_deg {
            cfg.look_pitch_deg = p;
        }
        if let Some(vo) = viseme_open {
            cfg.viseme_open = vo.clamp(0.0, 1.0);
        }
        if let Some(vw) = viseme_width {
            cfg.viseme_width = vw.clamp(0.1, 1.5);
        }
        let _ = self.upsert(
            LayerUpsert {
                id: layer_id.to_string(),
                z: 0,
                owner: owner.to_string(),
                enabled: true,
                opacity: 1.0,
                blend: BlendMode::Normal,
                transform: Default::default(),
                lease: Default::default(),
                envelope: super::layer::EnvelopeSpec {
                    fade_in_ms: 150,
                    fade_out_ms: 300,
                },
                bindings: vec![super::layer::SignalBinding {
                    target: "avatar.visemeOpen".into(),
                    signal: "speech.level".into(),
                    in_min: 0.0,
                    in_max: 1.0,
                    out_min: 0.0,
                    out_max: 0.95,
                    clamp: true,
                }],
                source: LayerSource::Avatar(cfg),
            },
            now,
        );
        if blink {
            self.trigger_avatar_blink(layer_id);
        }
    }

    pub fn summaries(&self, now: Instant) -> Vec<LayerSummary> {
        self.layers.iter().map(|l| l.summary(now)).collect()
    }

    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    /// Advance TTLs/fades and return expired layer IDs removed during this step.
    pub fn step_lifecycle(&mut self, now: Instant) -> Vec<String> {
        let mut expired = Vec::new();
        for layer in &mut self.layers {
            if layer.fading_out_since.is_none() {
                if let Some(exp) = layer.expires_at {
                    if now >= exp {
                        if layer.envelope.fade_out_ms > 0 {
                            layer.fading_out_since = Some(now);
                        } else {
                            expired.push(layer.id.clone());
                        }
                    }
                }
            } else if let Some(start) = layer.fading_out_since {
                let elapsed_ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
                if elapsed_ms >= layer.envelope.fade_out_ms.max(1) as f32 {
                    expired.push(layer.id.clone());
                }
            }
        }
        if !expired.is_empty() {
            self.layers.retain(|l| !expired.contains(&l.id));
        }

        // Auto-remove idle FX layers
        let mut fx_done = Vec::new();
        for layer in &mut self.layers {
            if let (LayerSource::Fx(cfg), SourceRuntimeState::Fx(st)) =
                (&layer.source, &mut layer.runtime)
            {
                if cfg.auto_remove && !st.retain_active(now) {
                    fx_done.push(layer.id.clone());
                }
            }
        }
        if !fx_done.is_empty() {
            self.layers.retain(|l| !fx_done.contains(&l.id));
            expired.extend(fx_done);
        }
        expired
    }

    /// Render the composited scene into:
    /// - `preview_srgb`: pre-brightness monitor sRGB (`led_count * 3`)
    /// - `output_led`: perceptual Linear RGB + `led_gamma` + `color_balance` + `master_brightness` (`led_count * 3`)
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        geom: &SphereGeometry,
        signals: &SignalSnapshot,
        stream_hub: &Arc<StreamHub>,
        font: Option<&Font>,
        now: Instant,
        time_sec: f32,
        dt: f32,
        master_brightness: f32,
        led_gamma: f32,
        color_balance: [f32; 3],
        srgb_wire_mode: bool,
        preview_srgb: &mut Vec<u8>,
        output_led: &mut Vec<u8>,
    ) {
        let n = geom.led_count;
        if self.accum.len() != n {
            self.accum.resize(n, [0.0; 3]);
        }
        if self.scratch.len() != n {
            self.scratch.resize(n, [0.0; 4]);
        }
        self.accum.fill([0.0, 0.0, 0.0]);

        for idx in 0..self.layers.len() {
            let layer = &mut self.layers[idx];
            if !layer.enabled {
                continue;
            }
            let env_alpha = layer.effective_envelope_alpha(now);
            let mut layer_opacity = layer.opacity * env_alpha;
            let mut transform = layer.transform;
            let bound_source = if layer.bindings.is_empty() {
                None
            } else {
                let mut src_clone = layer.source.clone();
                apply_bindings(
                    &layer.bindings,
                    signals,
                    &mut layer_opacity,
                    &mut transform,
                    &mut src_clone,
                );
                layer_opacity *= env_alpha;
                Some(src_clone)
            };
            if layer_opacity <= 1e-5 {
                continue;
            }
            let source_ref = bound_source.as_ref().unwrap_or(&layer.source);

            let effective_geom: &SphereGeometry = if transform.is_identity() {
                geom
            } else {
                let mat = SphereGeometry::layer_rotation_matrix(
                    transform.yaw_deg,
                    transform.pitch_deg,
                    transform.roll_deg,
                );
                let cache = self
                    .transformed_geom_cache
                    .get_or_insert_with(|| geom.clone());
                if cache.led_count != geom.led_count {
                    *cache = geom.clone();
                }
                for (i, &d) in geom.dirs.iter().enumerate() {
                    let rd = SphereGeometry::apply_rot(&mat, d);
                    cache.dirs[i] = rd;
                    let el = rd[1].clamp(-1.0, 1.0).asin();
                    let az = -rd[2].atan2(rd[0]);
                    cache.az_el[i] = [az, el];
                    let (u, v) = crate::sphere::equirect_uv_from_unit_dir_y_up(rd[0], rd[1], rd[2]);
                    cache.uvs[i] = [u, v];
                }
                cache
            };

            let ctx = RenderCtx {
                geom: effective_geom,
                signals,
                stream_hub,
                font,
                now,
                time_sec,
                dt,
            };
            render_source(source_ref, &mut layer.runtime, &ctx, &mut self.scratch);

            let blend = layer.blend;
            let op = layer_opacity.clamp(0.0, 2.0);
            for (dst, src) in self.accum.iter_mut().zip(self.scratch.iter()) {
                let a = (src[3] * op).clamp(0.0, 1.0);
                if a <= 1e-5 && blend != BlendMode::Multiply && blend != BlendMode::AlphaMask {
                    continue;
                }
                match blend {
                    BlendMode::Normal => {
                        let inv = 1.0 - a;
                        dst[0] = dst[0] * inv + src[0] * op;
                        dst[1] = dst[1] * inv + src[1] * op;
                        dst[2] = dst[2] * inv + src[2] * op;
                    }
                    BlendMode::Add => {
                        dst[0] += src[0] * op;
                        dst[1] += src[1] * op;
                        dst[2] += src[2] * op;
                    }
                    BlendMode::Screen => {
                        let sr = (src[0] * op).clamp(0.0, 1.0);
                        let sg = (src[1] * op).clamp(0.0, 1.0);
                        let sb = (src[2] * op).clamp(0.0, 1.0);
                        dst[0] = 1.0 - (1.0 - dst[0].clamp(0.0, 1.0)) * (1.0 - sr);
                        dst[1] = 1.0 - (1.0 - dst[1].clamp(0.0, 1.0)) * (1.0 - sg);
                        dst[2] = 1.0 - (1.0 - dst[2].clamp(0.0, 1.0)) * (1.0 - sb);
                    }
                    BlendMode::Multiply => {
                        let mr = 1.0 + (src[0].clamp(0.0, 2.0) - 1.0) * op;
                        let mg = 1.0 + (src[1].clamp(0.0, 2.0) - 1.0) * op;
                        let mb = 1.0 + (src[2].clamp(0.0, 2.0) - 1.0) * op;
                        dst[0] *= mr;
                        dst[1] *= mg;
                        dst[2] *= mb;
                    }
                    BlendMode::AlphaMask => {
                        let mask = src[3].clamp(0.0, 1.0) * op.clamp(0.0, 1.0);
                        dst[0] *= mask;
                        dst[1] *= mask;
                        dst[2] *= mask;
                    }
                }
            }
        }

        let target_bytes = n * 3;
        if preview_srgb.len() != target_bytes {
            preview_srgb.resize(target_bytes, 0);
        }
        if output_led.len() != target_bytes {
            output_led.resize(target_bytes, 0);
        }
        let bright = master_brightness.clamp(0.0, 1.0);
        for (i, &lin) in self.accum.iter().enumerate() {
            let tm = soft_tonemap(lin);
            let p_srgb = linear_rgb_to_srgb(tm);
            let o = i * 3;
            preview_srgb[o..o + 3].copy_from_slice(&p_srgb);
            let led_rgb = if srgb_wire_mode {
                crate::color::linear_rgb_to_srgb_calibrated(tm, led_gamma, color_balance)
            } else {
                crate::color::linear_rgb_to_led_u8(tm, bright, led_gamma, color_balance)
            };
            output_led[o..o + 3].copy_from_slice(&led_rgb);
        }
    }

    fn sort_layers(&mut self) {
        self.layers
            .sort_by(|a, b| a.z.cmp(&b.z).then_with(|| a.id.cmp(&b.id)));
    }
}

fn apply_bindings(
    bindings: &[super::layer::SignalBinding],
    signals: &SignalSnapshot,
    opacity: &mut f32,
    transform: &mut super::layer::SphereTransform,
    source: &mut LayerSource,
) {
    for b in bindings {
        let Some(v) = b.eval(signals) else {
            continue;
        };
        match b.target.as_str() {
            "opacity" => *opacity = v.clamp(0.0, 2.0),
            "transform.yawDeg" => transform.yaw_deg = v,
            "transform.pitchDeg" => transform.pitch_deg = v,
            "transform.rollDeg" => transform.roll_deg = v,
            other => match source {
                LayerSource::Avatar(cfg) => match other {
                    "avatar.visemeOpen" => cfg.viseme_open = v.clamp(0.0, 1.0),
                    "avatar.visemeWidth" => cfg.viseme_width = v.clamp(0.1, 1.5),
                    "avatar.auraIntensity" => cfg.aura_intensity = v.clamp(0.0, 2.0),
                    "avatar.lookYawDeg" => cfg.look_yaw_deg = v.clamp(-60.0, 60.0),
                    "avatar.lookPitchDeg" => cfg.look_pitch_deg = v.clamp(-45.0, 45.0),
                    _ => {}
                },
                LayerSource::Shader(cfg) => {
                    if let Some(idx_str) = other.strip_prefix("shader.p") {
                        if let Ok(idx) = idx_str.parse::<usize>() {
                            if idx < 8 {
                                cfg.params[idx] = v;
                            }
                        }
                    }
                }
                LayerSource::Canvas(cfg) => {
                    if other == "canvas.progress" {
                        for p in &mut cfg.primitives {
                            if let CanvasPrimitive::ProgressRing { progress, .. } = p {
                                *progress = v.clamp(0.0, 1.0);
                            }
                        }
                    }
                }
                LayerSource::AudioViz(cfg) => match other {
                    "audioViz.intensity" => cfg.intensity = v.clamp(0.1, 3.0),
                    "audioViz.motion" => cfg.motion = v.clamp(0.0, 3.0),
                    _ => {}
                },
                _ => {}
            },
        }
    }
}

fn merge_json(base: &mut serde_json::Value, patch: &serde_json::Value) {
    match (base, patch) {
        (serde_json::Value::Object(b), serde_json::Value::Object(p)) => {
            for (k, v) in p {
                merge_json(b.entry(k.clone()).or_insert(serde_json::Value::Null), v);
            }
        }
        (b, p) => *b = p.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::solid::SolidConfig;
    use std::path::PathBuf;
    use std::time::Duration;

    #[test]
    fn z_order_ttl_and_signal_binding_work() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let geom = SphereGeometry::load(&dir, "icosahedron-15", 0.0).unwrap();
        let hub = StreamHub::new();
        let mut comp = Compositor::new();
        let now = Instant::now();

        comp.upsert(
            LayerUpsert {
                id: "bg".into(),
                z: 0,
                owner: "test".into(),
                enabled: true,
                opacity: 1.0,
                blend: BlendMode::Normal,
                transform: Default::default(),
                lease: Default::default(),
                envelope: Default::default(),
                bindings: vec![],
                source: LayerSource::Solid(SolidConfig {
                    color: "#ff0000".into(),
                    alpha: 1.0,
                }),
            },
            now,
        )
        .unwrap();

        comp.upsert(
            LayerUpsert {
                id: "overlay".into(),
                z: 10,
                owner: "test".into(),
                enabled: true,
                opacity: 0.0,
                blend: BlendMode::Add,
                transform: Default::default(),
                lease: crate::scene::layer::LeaseSpec {
                    ttl_ms: Some(100),
                    on_disconnect: DisconnectPolicy::Remove,
                },
                envelope: Default::default(),
                bindings: vec![crate::scene::layer::SignalBinding {
                    target: "opacity".into(),
                    signal: "speech.level".into(),
                    in_min: 0.0,
                    in_max: 1.0,
                    out_min: 0.0,
                    out_max: 1.0,
                    clamp: true,
                }],
                source: LayerSource::Solid(SolidConfig {
                    color: "#00ff00".into(),
                    alpha: 1.0,
                }),
            },
            now,
        )
        .unwrap();

        let signals = SignalSnapshot {
            speech_level: 1.0,
            ..Default::default()
        };

        let mut preview = Vec::new();
        let mut out = Vec::new();
        comp.render(
            &geom,
            &signals,
            &hub,
            None,
            now,
            0.0,
            0.016,
            1.0,
            1.0,
            [1.0, 1.0, 1.0],
            false,
            &mut preview,
            &mut out,
        );
        // Red + Green via Add binding = yellow (both R and G high)
        assert!(preview[0] > 200 && preview[1] > 200 && preview[2] < 10);

        let expired = comp.step_lifecycle(now + Duration::from_millis(120));
        assert_eq!(expired, vec!["overlay".to_string()]);
        assert_eq!(comp.layer_count(), 1);
    }

    #[test]
    fn shader_layer_respects_led_gamma_and_color_balance() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let geom = SphereGeometry::load(&dir, "icosahedron-15", 0.0).unwrap();
        let hub = StreamHub::new();
        let mut comp = Compositor::new();
        let now = Instant::now();

        comp.upsert(
            LayerUpsert {
                id: "shader.lab".into(),
                z: 10,
                owner: "test".into(),
                enabled: true,
                opacity: 1.0,
                blend: BlendMode::Normal,
                transform: Default::default(),
                lease: Default::default(),
                envelope: Default::default(),
                bindings: vec![],
                source: LayerSource::Shader(crate::sources::shader::ShaderConfig {
                    code: "vec3(0.25, 0.5, 0.5)".into(),
                    params: [0.0; 8],
                }),
            },
            now,
        )
        .unwrap();

        let signals = SignalSnapshot::default();
        let mut preview = Vec::new();
        let mut led_default = Vec::new();
        let mut led_tuned = Vec::new();

        comp.render(
            &geom,
            &signals,
            &hub,
            None,
            now,
            0.0,
            0.016,
            1.0,
            1.0,
            [1.0, 1.0, 1.0],
            false,
            &mut preview,
            &mut led_default,
        );
        comp.render(
            &geom,
            &signals,
            &hub,
            None,
            now,
            0.0,
            0.016,
            1.0,
            1.4,
            [1.0, 0.5, 0.25],
            false,
            &mut preview,
            &mut led_tuned,
        );

        assert!(
            led_tuned[0] < led_default[0],
            "gamma 1.4 should darken midtone"
        );
        assert!(led_tuned[2] < led_tuned[1], "blue balance 0.25 < green 0.5");

        let mut srgb_wire = Vec::new();
        comp.render(
            &geom,
            &signals,
            &hub,
            None,
            now,
            0.0,
            0.016,
            0.25,
            1.0,
            [1.0, 1.0, 1.0],
            true,
            &mut preview,
            &mut srgb_wire,
        );
        assert_eq!(&srgb_wire[0..3], &preview[0..3]);
    }
}
