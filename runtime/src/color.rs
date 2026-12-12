//! Linear RGB color utilities, LUTs, tonemapping, hex parsing, and RGB565 conversion.

use std::sync::LazyLock;

/// Precomputed sRGB byte (0..255) -> linear float (0..1) lookup table.
pub static SRGB_TO_LINEAR_LUT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    let mut lut = [0.0f32; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let s = i as f32 / 255.0;
        *slot = if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        };
    }
    lut
});

#[inline]
pub fn srgb_u8_to_linear(c: u8) -> f32 {
    SRGB_TO_LINEAR_LUT[c as usize]
}

#[inline]
pub fn srgb_rgb_to_linear(rgb: [u8; 3]) -> [f32; 3] {
    [
        srgb_u8_to_linear(rgb[0]),
        srgb_u8_to_linear(rgb[1]),
        srgb_u8_to_linear(rgb[2]),
    ]
}

#[inline]
pub fn linear_to_srgb_u8(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let s = if l <= 0.0031308 {
        12.92 * l
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

#[inline]
pub fn linear_rgb_to_srgb(rgb: [f32; 3]) -> [u8; 3] {
    [
        linear_to_srgb_u8(rgb[0]),
        linear_to_srgb_u8(rgb[1]),
        linear_to_srgb_u8(rgb[2]),
    ]
}

/// Convert Linear RGB (0..1) into physical LED 8-bit PWM values.
///
/// Unlike CRT/LCD monitors, WS2812B LEDs emit light linearly with duty cycle, so omitting the
/// sRGB compression curve provides an effective perceptual gamma of ~2.2-2.4 relative to sRGB
/// inputs while preserving dark shadow detail and hue saturation. Optional `led_gamma` adjusts
/// contrast (>1 darkens midtones, <1 lifts shadows), `color_balance` scales R/G/B independently,
/// and `brightness` scales overall output.
#[inline]
pub fn linear_rgb_to_led_u8(
    linear: [f32; 3],
    brightness: f32,
    led_gamma: f32,
    color_balance: [f32; 3],
) -> [u8; 3] {
    let bright = brightness.clamp(0.0, 1.0);
    let gamma = if led_gamma.is_finite() {
        led_gamma.clamp(0.4, 3.0)
    } else {
        1.0
    };
    let use_gamma = (gamma - 1.0).abs() > 1e-4;
    let mut out = [0u8; 3];
    for i in 0..3 {
        let mut c = linear[i].clamp(0.0, 1.0);
        if use_gamma && c > 0.0 {
            c = c.powf(gamma);
        }
        let bal = if color_balance[i].is_finite() {
            color_balance[i].clamp(0.1, 1.5)
        } else {
            1.0
        };
        let v = (c * bal * bright).clamp(0.0, 1.0);
        out[i] = (v * 255.0).round() as u8;
    }
    out
}

/// Convert Linear RGB (0..1) into gamma/balance-calibrated full-scale sRGB 8-bit values.
///
/// Used when streaming to Wire v2 devices that support `FLAG_SRGB_LINEARIZE` + hardware temporal
/// dithering: omitting `brightness` pre-scaling and encoding via sRGB preserves ~10x finer
/// dark-shadow / palette gradations over the 8-bit UDP wire, while the ESP32 decodes sRGB back
/// to 16-bit linear, multiplies by `brightness * current_cap`, and ΣΔ-dithers at ~200 Hz.
#[inline]
pub fn linear_rgb_to_srgb_calibrated(
    linear: [f32; 3],
    led_gamma: f32,
    color_balance: [f32; 3],
) -> [u8; 3] {
    let gamma = if led_gamma.is_finite() {
        led_gamma.clamp(0.4, 3.0)
    } else {
        1.0
    };
    let use_gamma = (gamma - 1.0).abs() > 1e-4;
    let mut cal = [0.0f32; 3];
    for i in 0..3 {
        let mut c = linear[i].clamp(0.0, 1.0);
        if use_gamma && c > 0.0 {
            c = c.powf(gamma);
        }
        let bal = if color_balance[i].is_finite() {
            color_balance[i].clamp(0.1, 1.5)
        } else {
            1.0
        };
        cal[i] = (c * bal).clamp(0.0, 1.0);
    }
    linear_rgb_to_srgb(cal)
}

/// Hue-preserving soft tonemap: keeps exact colors in [0,1], compresses highlights > 1 smoothly.
#[inline]
pub fn soft_tonemap(rgb: [f32; 3]) -> [f32; 3] {
    let r = rgb[0].max(0.0);
    let g = rgb[1].max(0.0);
    let b = rgb[2].max(0.0);
    let peak = r.max(g).max(b);
    if peak <= 1.0 {
        return [r, g, b];
    }
    // Smooth knee above 0.85 while never exceeding 1.0
    let compressed = 1.0 - (-peak).exp();
    let scale = compressed / peak;
    [r * scale, g * scale, b * scale]
}

#[inline]
pub fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// HSV (h in 0..1 wrapping, s/v in 0..1) -> Linear RGB.
#[inline]
pub fn hsv_to_linear_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(1.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let hh = h * 6.0;
    let sector = hh.floor() as i32;
    let f = hh - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match sector.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [
        srgb_f32_to_linear(r),
        srgb_f32_to_linear(g),
        srgb_f32_to_linear(b),
    ]
}

#[inline]
pub fn srgb_f32_to_linear(s: f32) -> f32 {
    let s = s.clamp(0.0, 1.0);
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if s.len() == 3 {
        let mut out = [0u8; 3];
        for (i, ch) in s.chars().enumerate() {
            let n = ch.to_digit(16)? as u8;
            out[i] = n * 17;
        }
        return Some(out);
    }
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

pub fn parse_hex_linear(hex: &str) -> Option<[f32; 3]> {
    parse_hex_rgb(hex).map(srgb_rgb_to_linear)
}

pub fn format_hex_rgb(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// Pack RGB888 slice (`led_count * 3` bytes) into little-endian RGB565 (`led_count * 2` bytes).
pub fn encode_rgb888_to_rgb565(rgb888: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve((rgb888.len() / 3) * 2);
    for px in rgb888.chunks_exact(3) {
        let r5 = (px[0] as u16) >> 3;
        let g6 = (px[1] as u16) >> 2;
        let b5 = (px[2] as u16) >> 3;
        let packed = (r5 << 11) | (g6 << 5) | b5;
        out.extend_from_slice(&packed.to_le_bytes());
    }
}

/// Decode little-endian RGB565 (`led_count * 2` bytes) back to RGB888.
pub fn decode_rgb565_to_rgb888(rgb565: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve((rgb565.len() / 2) * 3);
    for px in rgb565.chunks_exact(2) {
        let v = u16::from_le_bytes([px[0], px[1]]);
        let r5 = ((v >> 11) & 0x1f) as u8;
        let g6 = ((v >> 5) & 0x3f) as u8;
        let b5 = (v & 0x1f) as u8;
        out.push((r5 << 3) | (r5 >> 2));
        out.push((g6 << 2) | (g6 >> 4));
        out.push((b5 << 3) | (b5 >> 2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        assert_eq!(parse_hex_rgb("#3b82f6"), Some([0x3b, 0x82, 0xf6]));
        assert_eq!(parse_hex_rgb("#fff"), Some([255, 255, 255]));
        assert_eq!(format_hex_rgb([0x3b, 0x82, 0xf6]), "#3b82f6");
        assert_eq!(parse_hex_rgb("nope"), None);
    }

    #[test]
    fn rgb565_roundtrip_is_close() {
        let src = [255u8, 128, 16, 0, 255, 64];
        let mut packed = Vec::new();
        encode_rgb888_to_rgb565(&src, &mut packed);
        assert_eq!(packed.len(), 4);
        let mut unpacked = Vec::new();
        decode_rgb565_to_rgb888(&packed, &mut unpacked);
        assert_eq!(unpacked.len(), 6);
        for (a, b) in src.iter().zip(unpacked.iter()) {
            assert!((*a as i32 - *b as i32).abs() <= 8);
        }
    }

    #[test]
    fn led_output_applies_perceptual_linearity_gamma_and_balance() {
        let mid = srgb_rgb_to_linear([128, 128, 128]);
        let lin_led = linear_rgb_to_led_u8(mid, 1.0, 1.0, [1.0, 1.0, 1.0]);
        assert!(lin_led[0] >= 52 && lin_led[0] <= 58, "got {:?}", lin_led);

        let darker = linear_rgb_to_led_u8(mid, 1.0, 1.4, [1.0, 1.0, 1.0]);
        let brighter = linear_rgb_to_led_u8(mid, 1.0, 0.7, [1.0, 1.0, 1.0]);
        assert!(darker[0] < lin_led[0]);
        assert!(brighter[0] > lin_led[0]);

        let balanced = linear_rgb_to_led_u8([1.0, 1.0, 1.0], 0.5, 1.0, [1.0, 0.8, 0.5]);
        assert_eq!(balanced, [128, 102, 64]);
    }

    #[test]
    fn calibrated_srgb_preserves_shadow_palette_detail() {
        let cobalt_bg = srgb_rgb_to_linear([10, 26, 62]);
        let wire_srgb = linear_rgb_to_srgb_calibrated(cobalt_bg, 1.0, [1.0, 1.0, 1.0]);
        assert_eq!(wire_srgb, [10, 26, 62]);

        // Pre-dimmed legacy linear output at 25% brightness collapses cobalt red/green to <= 1.
        let legacy_dimmed = linear_rgb_to_led_u8(cobalt_bg, 0.25, 1.0, [1.0, 1.0, 1.0]);
        assert!(legacy_dimmed[0] <= 1);
    }
}
