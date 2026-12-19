#pragma once

#include <Arduino.h>
#include <NeoPixelBus.h>

#include <freertos/FreeRTOS.h>
#include <freertos/task.h>

#include "glowbe_dim.h"
#include "glowbe_layout.h"

#ifndef GLOWBE_MAX_LINE_LEDS
#error "GLOWBE_MAX_LINE_LEDS is missing — run tools/layout-compile.ts for this layout"
#endif

namespace glowbe::led_parallel {

constexpr uint32_t kLatchSettleUs = 280;

inline RgbColor dimRgbScaled(uint8_t r, uint8_t g, uint8_t b, uint8_t scale) {
  const uint32_t factor = static_cast<uint32_t>(scale) * static_cast<uint32_t>(kGlowbeLedBrightness);
  return RgbColor(static_cast<uint8_t>((static_cast<uint32_t>(r) * factor) / 65025u),
                  static_cast<uint8_t>((static_cast<uint32_t>(g) * factor) / 65025u),
                  static_cast<uint8_t>((static_cast<uint32_t>(b) * factor) / 65025u));
}

template <typename Strip>
void waitReady(Strip* const* lines, uint8_t line_count) {
  for (;;) {
    bool all = true;
    for (uint8_t line = 0; line < line_count; line++) {
      if (!lines[line]->CanShow()) {
        all = false;
        break;
      }
    }
    if (all) {
      delayMicroseconds(kLatchSettleUs);
      return;
    }
    vTaskDelay(pdMS_TO_TICKS(1));
  }
}

/// Pipelined double-buffered push: with `NeoEspI2sDblBuffContext`, `SetPixelColor` and
/// `lines[0..line_count-2]->Show()` encode into `I2sEditBuffer` WHILE the previous 4.41 ms
/// DMA frame is actively shifting out! We yield via `vTaskDelay(1)` only right before the
/// final `Show()` if DMA hasn't finished yet, eliminating serial CPU+DMA stalls (~190 Hz).
template <typename Strip>
void writeRawAndShow(Strip* const* lines, uint8_t line_count, const uint8_t* raw_rgb) {
  static const RgbColor black(0, 0, 0);
  size_t offset = 0;
  for (uint8_t line = 0; line < line_count; line++) {
    Strip* strip = lines[line];
    const uint16_t n = GLOWBE_LINE_LED_COUNTS[line];
    for (uint16_t i = 0; i < n; i++) {
      strip->SetPixelColor(i, RgbColor(raw_rgb[offset], raw_rgb[offset + 1], raw_rgb[offset + 2]));
      offset += 3;
    }
    for (uint16_t i = n; i < GLOWBE_MAX_LINE_LEDS; i++) {
      strip->SetPixelColor(i, black);
    }
  }
  for (uint8_t line = 0; line + 1 < line_count; line++) {
    lines[line]->Show();
  }
  if (line_count > 0) {
    while (!lines[line_count - 1]->CanShow()) {
      vTaskDelay(pdMS_TO_TICKS(1));
    }
    lines[line_count - 1]->Show();
  }
}

template <typename Strip>
void setRgbScaled(Strip* const* lines, uint8_t line_count, const uint8_t* rgb, uint8_t scale) {
  waitReady(lines, line_count);
  static const RgbColor black(0, 0, 0);
  size_t offset = 0;
  for (uint8_t line = 0; line < line_count; line++) {
    Strip* strip = lines[line];
    const uint16_t n = GLOWBE_LINE_LED_COUNTS[line];
    for (uint16_t i = 0; i < n; i++) {
      strip->SetPixelColor(i, dimRgbScaled(rgb[offset], rgb[offset + 1], rgb[offset + 2], scale));
      offset += 3;
    }
    for (uint16_t i = n; i < GLOWBE_MAX_LINE_LEDS; i++) {
      strip->SetPixelColor(i, black);
    }
  }
}

template <typename Strip>
void setRgb565Scaled(Strip* const* lines, uint8_t line_count, const uint8_t* rgb565,
                     uint8_t scale) {
  waitReady(lines, line_count);
  static const RgbColor black(0, 0, 0);
  size_t offset = 0;
  for (uint8_t line = 0; line < line_count; line++) {
    Strip* strip = lines[line];
    const uint16_t n = GLOWBE_LINE_LED_COUNTS[line];
    for (uint16_t i = 0; i < n; i++) {
      const uint16_t v =
          static_cast<uint16_t>(rgb565[offset]) | (static_cast<uint16_t>(rgb565[offset + 1]) << 8);
      const uint8_t r5 = static_cast<uint8_t>((v >> 11) & 0x1fu);
      const uint8_t g6 = static_cast<uint8_t>((v >> 5) & 0x3fu);
      const uint8_t b5 = static_cast<uint8_t>(v & 0x1fu);
      const uint8_t r = static_cast<uint8_t>((r5 << 3) | (r5 >> 2));
      const uint8_t g = static_cast<uint8_t>((g6 << 2) | (g6 >> 4));
      const uint8_t b = static_cast<uint8_t>((b5 << 3) | (b5 >> 2));
      strip->SetPixelColor(i, dimRgbScaled(r, g, b, scale));
      offset += 2;
    }
    for (uint16_t i = n; i < GLOWBE_MAX_LINE_LEDS; i++) {
      strip->SetPixelColor(i, black);
    }
  }
}

template <typename Strip>
void show(Strip* const* lines, uint8_t line_count) {
  for (uint8_t line = 0; line < line_count; line++) {
    lines[line]->Show();
  }
  waitReady(lines, line_count);
}

template <typename Strip>
void clear(Strip* const* lines, uint8_t line_count) {
  waitReady(lines, line_count);
  for (uint8_t line = 0; line < line_count; line++) {
    lines[line]->ClearTo(RgbColor(0, 0, 0));
  }
  show(lines, line_count);
}

}  // namespace glowbe::led_parallel
