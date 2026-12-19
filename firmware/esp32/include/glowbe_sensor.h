#pragma once

#include <Arduino.h>
#include <stdint.h>

namespace glowbe::sensor {

// Capability mask bits matching Wire v2 HELLO.caps_mask
constexpr uint32_t kCapButton = 1U << 0;
constexpr uint32_t kCapTouch = 1U << 1;
constexpr uint32_t kCapImu = 1U << 2;
constexpr uint32_t kCapProximity = 1U << 3;
constexpr uint32_t kCapAmbientLight = 1U << 4;
constexpr uint32_t kCapBattery = 1U << 5;

constexpr uint8_t kKindButton = 1;
constexpr uint8_t kKindTouch = 2;
constexpr uint8_t kKindImu = 3;
constexpr uint8_t kKindProximity = 4;
constexpr uint8_t kKindAmbientLight = 5;

using EmitInputFn = void (*)(uint8_t sensor_kind, const uint8_t* payload, uint8_t payload_len);

/// Compile-time capability mask of sensors attached to this board.
inline uint32_t capsMask() {
  uint32_t mask = 0;
#ifdef GLOWBE_BUTTON_PIN
  mask |= kCapButton;
#endif
  return mask;
}

inline void init() {
#ifdef GLOWBE_BUTTON_PIN
  pinMode(GLOWBE_BUTTON_PIN, INPUT_PULLUP);
#endif
}

inline void poll(uint32_t now_ms, EmitInputFn emit) {
#ifdef GLOWBE_BUTTON_PIN
  static bool last_pressed = false;
  static uint32_t last_edge_ms = 0;
  const bool pressed = digitalRead(GLOWBE_BUTTON_PIN) == LOW;
  if (pressed != last_pressed && (now_ms - last_edge_ms) >= 25) {
    last_pressed = pressed;
    last_edge_ms = now_ms;
    const uint8_t payload[1] = {static_cast<uint8_t>(pressed ? 1 : 0)};
    emit(kKindButton, payload, 1);
  }
#else
  (void)now_ms;
  (void)emit;
#endif
}

}  // namespace glowbe::sensor
