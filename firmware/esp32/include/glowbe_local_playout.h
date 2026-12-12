#pragma once

#include <Arduino.h>
#include <stdint.h>

namespace glowbe::local {

constexpr uint8_t kModeStream = 0;
constexpr uint8_t kModeAmbientOrb = 1;
constexpr uint8_t kModeRainbowSweep = 2;

bool active();
uint8_t mode();
void setMode(uint8_t new_mode);
void setBrightnessU8(uint8_t brightness_u8);
uint8_t brightnessU8();
void renderFrame(uint8_t* rgb, uint16_t led_count, uint32_t now_ms);
void resetClock(uint32_t now_ms);
uint32_t framesRendered();

}  // namespace glowbe::local
