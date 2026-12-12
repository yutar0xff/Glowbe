/**
 * Glowbe Firmware v2 — Wire v2 RGB888/RGB565 receiver, low-latency select(), and sensor uplink.
 */
#include <Arduino.h>
#include <WiFi.h>
#include <esp_heap_caps.h>
#include <esp_wifi.h>

#include "glowbe_brightness.h"
#include "glowbe_layout.h"
#include "glowbe_local_playout.h"
#include "glowbe_sensor.h"
#include "glowbe_stream_workers.h"
#include "led_driver.h"

#if __has_include("wifi_config.h")
#include "wifi_config.h"
#else
#error "Copy include/wifi_config.h.example to include/wifi_config.h and set credentials."
#endif

namespace {

constexpr uint32_t kStatusIntervalActiveMs = 1000;
constexpr uint32_t kStatusIntervalEconomyMs = 5000;
constexpr uint32_t kHelloIntervalMs = 5000;
constexpr uint32_t kDiagIntervalMs = 5000;

void onWifiEvent(WiFiEvent_t event) {
  switch (event) {
    case ARDUINO_EVENT_WIFI_STA_GOT_IP:
      Serial.println(WiFi.localIP());
      glowbe::stream::onWifiGotIp();
      break;
    case ARDUINO_EVENT_WIFI_STA_DISCONNECTED:
      glowbe::stream::onWifiDisconnected();
      break;
    default:
      break;
  }
}

void onSensorEmit(uint8_t sensor_kind, const uint8_t* payload, uint8_t payload_len) {
  glowbe::stream::emitInputEvent(sensor_kind, payload, payload_len);
}

}  // namespace

void setup() {
  Serial.begin(115200);
  delay(400);
  Serial.printf("Glowbe FW v2 layout=%s leds=%d lines=%d driver=%s\n", GLOWBE_LAYOUT_ID,
                GLOWBE_LED_COUNT, GLOWBE_DATA_LINES, glowbe_led_driver_name());
  Serial.printf("brightness cap: max %umA, scale %u/255 (~%u%%)\n", kGlowbeMaxCurrentMa,
                kGlowbeLedBrightness,
                static_cast<unsigned>((static_cast<uint32_t>(kGlowbeLedBrightness) * 100u) / 255u));

  glowbe_led_init();
  glowbe_led_clear();
  Serial.printf("heap: free=%u dma=%u\n", static_cast<unsigned>(ESP.getFreeHeap()),
                static_cast<unsigned>(heap_caps_get_free_size(MALLOC_CAP_DMA)));
  glowbe::sensor::init();
  glowbe::stream::reset();

  WiFi.onEvent(onWifiEvent);
  WiFi.mode(WIFI_STA);
  WiFi.setSleep(false);
  WiFi.begin(GLOWBE_WIFI_SSID, GLOWBE_WIFI_PASSWORD);
  Serial.printf("WiFi connecting to %s\n", GLOWBE_WIFI_SSID);

  const uint32_t start = millis();
  while (WiFi.status() != WL_CONNECTED && millis() - start < 30000) {
    delay(250);
    Serial.print('.');
  }
  Serial.println();
  if (WiFi.status() != WL_CONNECTED) {
    Serial.println("WiFi failed; running offline ambient orb");
    glowbe::local::resetClock(millis());
    glowbe::local::setMode(glowbe::local::kModeAmbientOrb);
    return;
  }

  Serial.printf("MAC %s bssid=%s ch=%d mask=%s sleep=%d\n", WiFi.macAddress().c_str(),
                WiFi.BSSIDstr().c_str(), WiFi.channel(), WiFi.subnetMask().toString().c_str(),
                static_cast<int>(WiFi.getSleep()));
  esp_wifi_set_ps(WIFI_PS_NONE);
  glowbe::stream::startMdns();
  glowbe::stream::bringUp();
}

void loop() {
  const uint32_t now = millis();
  glowbe::stream::service(now);
  glowbe::sensor::poll(now, onSensorEmit);

  const glowbe::stream::Diag d = glowbe::stream::snapshotDiag();

  static uint32_t last_diag = 0;
  static uint32_t prev_applied = 0;
  if (now - last_diag >= kDiagIntervalMs) {
    const uint32_t elapsed_ms = now - last_diag;
    last_diag = now;
    const uint32_t delta_applied = d.frames_applied - prev_applied;
    prev_applied = d.frames_applied;
    const unsigned applied_hz =
        elapsed_ms > 0 ? static_cast<unsigned>((delta_applied * 1000UL + elapsed_ms / 2) / elapsed_ms)
                       : 0u;
    Serial.printf(
        "diag v2: ip=%s frames=%lu applied=%lu (%uHz) drops=%lu aborts=%lu qdrops=%lu ack=%lu "
        "fps_x10=%u rssi=%d local=%u%s%s\n",
        WiFi.localIP().toString().c_str(), static_cast<unsigned long>(d.frames_rx),
        static_cast<unsigned long>(d.frames_applied), applied_hz, static_cast<unsigned long>(d.drops),
        static_cast<unsigned long>(d.frame_aborts), static_cast<unsigned long>(d.queue_drops),
        static_cast<unsigned long>(d.acked_ctrl_seq), d.fps_rx_x10, WiFi.RSSI(),
        glowbe::local::active() ? 1u : 0u, d.link_economy ? " economy" : "",
        d.link_stale ? " stale" : "");
  }

  if (WiFi.status() == WL_CONNECTED) {
    static uint32_t last_hello = 0;
    if (now - last_hello >= kHelloIntervalMs) {
      last_hello = now;
      glowbe::stream::sendHelloToPeerOrBroadcast();
    }

    static uint32_t last_status = 0;
    const uint32_t status_interval =
        d.link_economy ? kStatusIntervalEconomyMs : kStatusIntervalActiveMs;
    if (now - last_status >= status_interval) {
      last_status = now;
      glowbe::stream::sendStatusToPeer();
    }
  }

  delay(10);
}
