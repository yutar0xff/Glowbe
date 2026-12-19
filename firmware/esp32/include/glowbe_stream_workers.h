#pragma once

#include <Arduino.h>
#include <WiFi.h>

namespace glowbe::stream {

struct Diag {
  uint32_t frames_rx;
  uint32_t frames_applied;
  uint32_t drops;
  uint32_t frame_aborts;
  uint32_t queue_drops;
  uint32_t udp_errors;
  uint32_t acked_ctrl_seq;
  uint16_t fps_rx_x10;
  bool link_economy;
  bool link_stale;
};

void reset();
void bringUp();
bool startMdns();

void onWifiGotIp();
void onWifiDisconnected();

void service(uint32_t now_ms);
Diag snapshotDiag();
void sendHelloToPeerOrBroadcast();
void sendStatusToPeer();
void emitInputEvent(uint8_t sensor_kind, const uint8_t* payload, uint8_t payload_len);

}  // namespace glowbe::stream
