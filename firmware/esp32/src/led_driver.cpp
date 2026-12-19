/**
 * ESP32 — NeoPixelBus I2S0 並列（WS2812x）。
 */
#include <Arduino.h>
#include <NeoPixelBus.h>

#include "glowbe_layout.h"
#include "led_driver.h"
#include "led_driver_parallel.h"

namespace {

#if GLOWBE_DATA_LINES > 8
using StripDblMux16Bus = NeoEsp32I2sMuxBus<
    NeoEspI2sDblBuffContext<NeoEspI2sMuxMap<uint16_t, NeoEspI2sMuxBusSize16Bit4Step>>,
    NeoEsp32I2sBusZero>;
using StripMethod =
    NeoEsp32I2sXMethodBase<NeoBitsSpeedWs2812x, StripDblMux16Bus, NeoBitsNotInverted>;
#else
using StripDblMux8Bus = NeoEsp32I2sMuxBus<
    NeoEspI2sDblBuffContext<NeoEspI2sMuxMap<uint8_t, NeoEspI2sMuxBusSize16Bit4Step>>,
    NeoEsp32I2sBusZero>;
using StripMethod =
    NeoEsp32I2sXMethodBase<NeoBitsSpeedWs2812x, StripDblMux8Bus, NeoBitsNotInverted>;
#endif

using Strip = NeoPixelBus<NeoGrbFeature, StripMethod>;

static_assert(GLOWBE_DATA_LINES > 0, "layout");
static_assert(GLOWBE_DATA_LINES <= 16, "NeoPixelBus parallel: max 16 lines (use X16 layout)");

Strip* g_lines[16];
uint8_t g_line_count = 0;

}  // namespace

void glowbe_led_init() {
  g_line_count = GLOWBE_DATA_LINES;
  for (uint8_t line = 0; line < g_line_count; line++) {
    g_lines[line] = new Strip(GLOWBE_MAX_LINE_LEDS, GLOWBE_GPIO_PINS[line]);
  }
  for (uint8_t line = 0; line < g_line_count; line++) {
    g_lines[line]->Begin();
  }
}

void glowbe_led_wait_ready() {
  glowbe::led_parallel::waitReady(g_lines, g_line_count);
}

void glowbe_led_set_rgb(const uint8_t* rgb) {
  glowbe::led_parallel::setRgbScaled(g_lines, g_line_count, rgb, 255);
}

void glowbe_led_set_rgb_scaled(const uint8_t* rgb, uint8_t brightness) {
  glowbe::led_parallel::setRgbScaled(g_lines, g_line_count, rgb, brightness);
}

void glowbe_led_set_rgb565_scaled(const uint8_t* rgb565, uint8_t brightness) {
  glowbe::led_parallel::setRgb565Scaled(g_lines, g_line_count, rgb565, brightness);
}

void glowbe_led_show() {
  glowbe::led_parallel::show(g_lines, g_line_count);
}

void glowbe_led_write_raw_and_show(const uint8_t* raw_rgb) {
  glowbe::led_parallel::writeRawAndShow(g_lines, g_line_count, raw_rgb);
}

void glowbe_led_apply_rgb(const uint8_t* rgb) {
  glowbe_led_set_rgb(rgb);
  glowbe_led_show();
}

void glowbe_led_clear() {
  glowbe::led_parallel::clear(g_lines, g_line_count);
}

const char* glowbe_led_driver_name() {
#if GLOWBE_DATA_LINES > 8
  return "esp32-neopixelbus-i2s0-x16-dbl";
#else
  return "esp32-neopixelbus-i2s0-x8-dbl";
#endif
}
