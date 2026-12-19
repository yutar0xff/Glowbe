/**
 * Glowbe v2 onboard offline fallback / ambient orb renderer.
 */
#include "glowbe_local_playout.h"

#include <cmath>
#include <cstring>

#include "glowbe_layout.h"
#if __has_include("glowbe_local_geom.h")
#include "glowbe_local_geom.h"
#define GLOWBE_HAS_LOCAL_GEOM 1
#else
#define GLOWBE_HAS_LOCAL_GEOM 0
#endif

#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif

namespace glowbe::local {
namespace {

volatile uint8_t g_mode = kModeStream;
volatile uint8_t g_brightness_u8 = 180;
volatile uint32_t g_frames_rendered = 0;
uint32_t g_origin_ms = 0;

inline uint8_t linToSrgbU8(float l) {
  if (l <= 0.0f) return 0;
  if (l >= 1.0f) return 255;
  const float s = l <= 0.0031308f ? (12.92f * l) : (1.055f * powf(l, 1.0f / 2.4f) - 0.055f);
  const int v = static_cast<int>(s * 255.0f + 0.5f);
  return static_cast<uint8_t>(v < 0 ? 0 : (v > 255 ? 255 : v));
}

void hsvToRgb(float h, float s, float v, uint8_t& r_out, uint8_t& g_out, uint8_t& b_out) {
  h = h - floorf(h);
  const float hh = h * 6.0f;
  const int sec = static_cast<int>(hh);
  const float f = hh - sec;
  const float p = v * (1.0f - s);
  const float q = v * (1.0f - f * s);
  const float t = v * (1.0f - (1.0f - f) * s);
  float r = 0, g = 0, b = 0;
  switch (sec % 6) {
    case 0: r = v; g = t; b = p; break;
    case 1: r = q; g = v; b = p; break;
    case 2: r = p; g = v; b = t; break;
    case 3: r = p; g = q; b = v; break;
    case 4: r = t; g = p; b = v; break;
    default: r = v; g = p; b = q; break;
  }
  r_out = linToSrgbU8(r * r);
  g_out = linToSrgbU8(g * g);
  b_out = linToSrgbU8(b * b);
}

}  // namespace

bool active() { return g_mode != kModeStream; }

uint8_t mode() { return g_mode; }

void setMode(uint8_t new_mode) { g_mode = new_mode; }

void setBrightnessU8(uint8_t brightness_u8) { g_brightness_u8 = brightness_u8; }

uint8_t brightnessU8() { return g_brightness_u8; }

void resetClock(uint32_t now_ms) { g_origin_ms = now_ms; }

uint32_t framesRendered() { return g_frames_rendered; }

void renderFrame(uint8_t* rgb, uint16_t led_count, uint32_t now_ms) {
  const float t = static_cast<float>(now_ms - g_origin_ms) * 0.001f;
  const float scale = static_cast<float>(g_brightness_u8) / 255.0f;
  const uint8_t m = g_mode;

  for (uint16_t i = 0; i < led_count; i++) {
#if GLOWBE_HAS_LOCAL_GEOM
    const float u = pgm_read_float(&glowbe::local_geom::kUv[i * 2]);
    const float v = pgm_read_float(&glowbe::local_geom::kUv[i * 2 + 1]);
#else
    const float u = static_cast<float>(i) / static_cast<float>(led_count);
    const float v = 0.5f;
#endif
    uint8_t r = 0, g = 0, b = 0;
    if (m == kModeRainbowSweep) {
      hsvToRgb(u + v * 0.25f + t * 0.14f, 0.88f, 0.85f * scale, r, g, b);
    } else {
      // Calm breathing cobalt/cyan polar orb
      const float breath = 0.55f + 0.45f * sinf(t * 1.4f - v * 2.4f);
      const float polar = 1.0f - v;
      const float hue = 0.56f + 0.08f * sinf(u * static_cast<float>(M_PI) * 2.0f + t * 0.4f);
      hsvToRgb(hue, 0.82f, (0.18f + 0.48f * polar * breath) * scale, r, g, b);
    }
    const size_t o = static_cast<size_t>(i) * 3U;
    rgb[o] = r;
    rgb[o + 1] = g;
    rgb[o + 2] = b;
  }
  g_frames_rendered++;
}

}  // namespace glowbe::local
