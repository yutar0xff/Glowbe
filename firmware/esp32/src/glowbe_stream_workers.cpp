#include "glowbe_stream_workers.h"

#include <ESPmDNS.h>
#include <cstring>

#include "glowbe_dither.h"
#include "glowbe_frame_queue.h"
#include "glowbe_local_playout.h"
#include "glowbe_sensor.h"
#include "glowbe_udp.h"
#include "glowbe_wire_v2.h"
#include "led_driver.h"

#if __has_include("wifi_config.h")
#include "wifi_config.h"
#endif

#ifndef GLOWBE_MDNS_HOSTNAME
#define GLOWBE_MDNS_HOSTNAME "glowbe-proto"
#endif

#ifdef GLOWBE_ENV_MDNS_HOSTNAME
constexpr const char* kMdnsHostname = GLOWBE_ENV_MDNS_HOSTNAME;
#else
constexpr const char* kMdnsHostname = GLOWBE_MDNS_HOSTNAME;
#endif

#ifndef GLOWBE_LINK_ECONOMY_AFTER_MS
#define GLOWBE_LINK_ECONOMY_AFTER_MS 2500
#endif

#ifndef GLOWBE_FW_MAJOR
#define GLOWBE_FW_MAJOR 2
#endif

#ifndef GLOWBE_FW_MINOR
#define GLOWBE_FW_MINOR 1
#endif

namespace glowbe::stream {
namespace {

constexpr uint16_t kUdpPort = 49152;
constexpr uint16_t kStatusPort = 49153;
constexpr uint32_t kLinkStaleLogMs = 10000;
constexpr uint16_t kMaxPacketsPerRecvBurst = 64;
constexpr uint16_t kMaxFps = 200;

glowbe::wire_v2::FrameAssembler<GLOWBE_LED_COUNT> assembler;
glowbe::frame_queue::Queue g_frame_queue;
glowbe::frame_queue::FrameSlot g_led_slot;
glowbe::frame_queue::FrameSlot g_next_slot;
glowbe::dither::SpatialAblDither<GLOWBE_LED_COUNT> g_dither;

TaskHandle_t g_udp_task = nullptr;
TaskHandle_t g_led_task = nullptr;
portMUX_TYPE g_peer_mux = portMUX_INITIALIZER_UNLOCKED;

volatile uint32_t frames_rx = 0;
volatile uint32_t frames_applied = 0;
volatile uint32_t drops = 0;
volatile uint32_t udp_errors = 0;
volatile uint32_t last_udp_rx_ms = 0;
volatile uint32_t fps_window_start = 0;
volatile uint16_t fps_window_count = 0;
volatile uint16_t fps_rx_x10 = 0;
volatile uint32_t acked_ctrl_seq = 0;
volatile uint32_t last_frame_ts_us = 0;
volatile uint32_t identify_until_ms = 0;
volatile uint32_t input_event_seq = 0;
volatile bool link_economy = false;
volatile uint32_t wifi_ready_ms = 0;
volatile int8_t link_mode_request = -1;
volatile uint32_t fallback_timeout_ms = GLOWBE_LINK_ECONOMY_AFTER_MS;
volatile uint8_t configured_offline_mode = glowbe::local::kModeStream;
alignas(4) uint8_t last_applied_buf[glowbe::wire_v2::FrameAssembler<GLOWBE_LED_COUNT>::kMaxBytes];
size_t last_applied_len = 0;
uint8_t last_applied_brightness = 255;
uint8_t last_applied_flags = 0;
uint8_t last_applied_format = 255;

bool stream_up = false;

IPAddress last_peer;
volatile bool have_last_peer = false;

uint64_t deviceUid() {
  uint64_t mac = ESP.getEfuseMac();
  return mac;
}

void closeUdp() {
  if (glowbe::udp::fd() >= 0) {
    close(glowbe::udp::fd());
    glowbe::udp::fd() = -1;
  }
}

bool listenUdp(bool force_rebind) {
  if (WiFi.status() != WL_CONNECTED) {
    return false;
  }
  if (!force_rebind && glowbe::udp::fd() >= 0) {
    return true;
  }
  if (!glowbe::udp::listen(kUdpPort)) {
    Serial.printf("UDP listen failed on port %u (errno=%d)\n", kUdpPort, errno);
    return false;
  }
  Serial.printf("UDP v2 %s:%u (fd=%d)\n", WiFi.localIP().toString().c_str(), kUdpPort,
                glowbe::udp::fd());
  return true;
}

void flushFpsWindow(uint32_t now) {
  if (fps_window_start == 0 || now - fps_window_start < 1000) {
    return;
  }
  fps_rx_x10 = static_cast<uint16_t>((fps_window_count * 1000UL * 10) / (now - fps_window_start));
  fps_window_start = now;
  fps_window_count = 0;
}

void noteFrameRx(uint32_t frame_ts_us) {
  frames_rx++;
  last_frame_ts_us = frame_ts_us;
  const uint32_t now = millis();
  if (fps_window_start == 0) {
    fps_window_start = now;
  }
  fps_window_count++;
  flushFpsWindow(now);
  last_udp_rx_ms = now;
}

void applyLinkEconomy(bool economy) {
  if (link_economy == economy) {
    return;
  }
  link_economy = economy;
  // Mains-powered sphere: keep Wi-Fi modem sleep disabled so AP never stalls incoming UDP bursts.
  WiFi.setSleep(false);
  Serial.printf("link: %s\n", economy ? "economy" : "active");
}

void requestLinkEconomy(bool economy) { link_mode_request = economy ? 1 : 0; }

void noteLinkTraffic() {
  last_udp_rx_ms = millis();
  if (link_economy) {
    requestLinkEconomy(false);
  }
}

void deliverCompleteFrame() {
  const uint8_t fmt = assembler.pixel_format();
  const uint8_t bright = assembler.brightness();
  const uint8_t flags = assembler.flags();
  const uint32_t ts_us = assembler.timestamp_us();
  const uint8_t* payload = assembler.buffer();
  const size_t len = assembler.expected_bytes();

  if (flags & glowbe::wire_v2::kFlagClearQueue) {
    g_frame_queue.reset();
  }
  g_frame_queue.push(fmt, bright, flags, ts_us, payload, len);
  noteFrameRx(ts_us);
}

void processUdpPacket(const uint8_t* buf, int n, const IPAddress& from) {
  portENTER_CRITICAL(&g_peer_mux);
  last_peer = from;
  have_last_peer = true;
  portEXIT_CRITICAL(&g_peer_mux);

  noteLinkTraffic();

  if (!glowbe::wire_v2::isWireV2Header(buf, static_cast<size_t>(n))) {
    drops++;
    return;
  }

  const uint8_t msg_type = buf[3];
  if (msg_type == glowbe::wire_v2::kMsgControl) {
    glowbe::wire_v2::ControlUpdate ctrl;
    if (!glowbe::wire_v2::parseControl(buf, static_cast<size_t>(n), ctrl)) {
      drops++;
      return;
    }
    if (ctrl.has_link_mode) {
      requestLinkEconomy(!ctrl.link_active);
    }
    if (ctrl.has_offline_mode) {
      configured_offline_mode = ctrl.offline_mode;
      if (ctrl.offline_mode == glowbe::local::kModeStream) {
        glowbe::local::setMode(glowbe::local::kModeStream);
      }
    }
    if (ctrl.has_fallback_timeout && ctrl.fallback_timeout_ms >= 500) {
      fallback_timeout_ms = ctrl.fallback_timeout_ms;
    }
    if (ctrl.has_brightness) {
      glowbe::local::setBrightnessU8(ctrl.brightness);
    }
    if (ctrl.has_identify) {
      identify_until_ms = ctrl.identify ? (millis() + 3000) : 0;
    }
    if (ctrl.ctrl_seq != acked_ctrl_seq) {
      acked_ctrl_seq = ctrl.ctrl_seq;
      sendStatusToPeer();
    }
    return;
  }

  if (msg_type == glowbe::wire_v2::kMsgFrame) {
    // Live frame cancels fallback local mode immediately
    if (glowbe::local::active()) {
      glowbe::local::setMode(glowbe::local::kModeStream);
    }
    glowbe::wire_v2::FrameHeader hdr;
    if (glowbe::wire_v2::parseFrameHeader(buf, static_cast<size_t>(n), hdr)) {
      const uint8_t* payload = buf + glowbe::wire_v2::kFrameHeaderSize;
      const size_t payload_len = static_cast<size_t>(n) - glowbe::wire_v2::kFrameHeaderSize;
      if (assembler.ingest(hdr, payload, payload_len)) {
        deliverCompleteFrame();
      }
    } else {
      drops++;
    }
    return;
  }

  drops++;
}

void udpRecvTask(void*) {
  uint8_t buf[glowbe::wire_v2::kFrameHeaderSize + glowbe::wire_v2::kMaxChunkPayload];
  IPAddress from;

  for (;;) {
    if (WiFi.status() != WL_CONNECTED || glowbe::udp::fd() < 0) {
      vTaskDelay(pdMS_TO_TICKS(50));
      continue;
    }

    // Block in lwIP select() until packet arrives (sub-ms wake latency) or 20ms timeout.
    const int first = glowbe::udp::recvBlocking(buf, sizeof(buf), 20, &from);
    if (first == -2) {
      udp_errors++;
      listenUdp(true);
      continue;
    }
    if (first <= 0) {
      continue;
    }
    processUdpPacket(buf, first, from);

    // Drain any queued burst packets immediately without sleeping.
    uint16_t burst = 1;
    while (burst < kMaxPacketsPerRecvBurst) {
      const int n = glowbe::udp::recv(buf, sizeof(buf), &from);
      if (n == -2) {
        udp_errors++;
        listenUdp(true);
        break;
      }
      if (n <= 0) {
        break;
      }
      processUdpPacket(buf, n, from);
      burst++;
    }
  }
}

void ledDisplayTask(void*) {
  constexpr uint32_t kLocalFramePeriodUs = 16667;  // 60 fps flicker-free local orb
  alignas(4) static uint8_t local_rgb[static_cast<size_t>(GLOWBE_LED_COUNT) * 3U];
  alignas(4) static uint8_t dither_out[static_cast<size_t>(GLOWBE_LED_COUNT) * 3U];
  g_dither.init();

  for (;;) {
    const uint32_t now_ms = millis();
    if (identify_until_ms != 0 && static_cast<int32_t>(identify_until_ms - now_ms) > 0) {
      last_applied_len = 0;
      const uint8_t pulse = ((now_ms / 150U) % 2U == 0U) ? 200 : 16;
      for (size_t i = 0; i < sizeof(local_rgb); i += 3) {
        local_rgb[i] = 0;
        local_rgb[i + 1] = pulse;
        local_rgb[i + 2] = pulse;
      }
      g_dither.renderFrame(local_rgb, glowbe::wire_v2::kFmtRgb888, 255,
                           glowbe::wire_v2::kFlagSrgbLinearize, dither_out);
      glowbe_led_write_raw_and_show(dither_out);
      vTaskDelay(pdMS_TO_TICKS(25));
      continue;
    }

    if (glowbe::local::active()) {
      last_applied_len = 0;
      const uint32_t start_us = micros();
      glowbe::local::renderFrame(local_rgb, GLOWBE_LED_COUNT, now_ms);
      g_dither.renderFrame(local_rgb, glowbe::wire_v2::kFmtRgb888, glowbe::local::brightnessU8(),
                           glowbe::wire_v2::kFlagSrgbLinearize, dither_out);
      glowbe_led_write_raw_and_show(dither_out);
      frames_applied++;
      const uint32_t spent = micros() - start_us;
      if (spent < kLocalFramePeriodUs) {
        vTaskDelay(pdMS_TO_TICKS(1));
      }
      continue;
    }

    if (!g_frame_queue.pop(g_led_slot, pdMS_TO_TICKS(20))) {
      continue;
    }
    // Drain any newer queued frames immediately for minimal latency.
    while (g_frame_queue.pop(g_next_slot, 0)) {
      g_led_slot = g_next_slot;
    }

    const size_t payload_len =
        g_led_slot.format == glowbe::wire_v2::kFmtRgb565
            ? static_cast<size_t>(GLOWBE_LED_COUNT) * 2U
            : static_cast<size_t>(GLOWBE_LED_COUNT) * 3U;

    if (last_applied_len == payload_len && last_applied_format == g_led_slot.format &&
        last_applied_brightness == g_led_slot.brightness &&
        last_applied_flags == g_led_slot.flags &&
        memcmp(g_led_slot.data, last_applied_buf, payload_len) == 0) {
      continue;
    }

    g_dither.renderFrame(g_led_slot.data, g_led_slot.format, g_led_slot.brightness,
                         g_led_slot.flags, dither_out);
    glowbe_led_write_raw_and_show(dither_out);

    memcpy(last_applied_buf, g_led_slot.data, payload_len);
    last_applied_len = payload_len;
    last_applied_format = g_led_slot.format;
    last_applied_brightness = g_led_slot.brightness;
    last_applied_flags = g_led_slot.flags;
    frames_applied++;
  }
}

void startWorkers() {
  if (g_udp_task != nullptr || g_led_task != nullptr) {
    return;
  }
  if (!g_frame_queue.init()) {
    Serial.println("frame queue init failed");
    return;
  }
  if (xTaskCreatePinnedToCore(udpRecvTask, "glowbe_udp_v2", 8192, nullptr, 3, &g_udp_task, 0) !=
      pdPASS) {
    Serial.println("udp task create failed");
    return;
  }
  if (xTaskCreatePinnedToCore(ledDisplayTask, "glowbe_led_v2", 8192, nullptr, 2, &g_led_task, 1) !=
      pdPASS) {
    Serial.println("led task create failed");
    return;
  }
  Serial.println("workers v2: udp=core0(select) led=core1");
}

}  // namespace

void reset() {
  assembler.reset();
  g_frame_queue.reset();
  last_applied_len = 0;
  link_mode_request = -1;
}

void bringUp() {
  if (stream_up) {
    return;
  }
  wifi_ready_ms = millis();
  applyLinkEconomy(false);
  if (!listenUdp(false)) {
    return;
  }
  startWorkers();
  if (g_udp_task == nullptr) {
    closeUdp();
    return;
  }
  stream_up = true;
  sendHelloToPeerOrBroadcast();
}

bool startMdns() {
  if (kMdnsHostname[0] == '\0') {
    return false;
  }
  if (!MDNS.begin(kMdnsHostname)) {
    Serial.println("mDNS: begin failed");
    return false;
  }
  MDNS.addService("glowbe", "udp", kUdpPort);
  Serial.printf("mDNS: %s.local (port %u)\n", kMdnsHostname, kUdpPort);
  return true;
}

void onWifiGotIp() {
  if (!stream_up) {
    bringUp();
    return;
  }
  wifi_ready_ms = millis();
  reset();
  applyLinkEconomy(false);
  listenUdp(true);
  sendHelloToPeerOrBroadcast();
}

void onWifiDisconnected() {
  stream_up = false;
  closeUdp();
  portENTER_CRITICAL(&g_peer_mux);
  have_last_peer = false;
  portEXIT_CRITICAL(&g_peer_mux);
  last_udp_rx_ms = 0;
}

void service(uint32_t now_ms) {
  flushFpsWindow(now_ms);

  if (link_mode_request >= 0) {
    const bool economy = link_mode_request != 0;
    link_mode_request = -1;
    applyLinkEconomy(economy);
  }

  const uint32_t anchor = last_udp_rx_ms > 0 ? last_udp_rx_ms : wifi_ready_ms;
  if (anchor != 0 && now_ms - anchor >= fallback_timeout_ms) {
    if (!link_economy) {
      applyLinkEconomy(true);
    }
    if (configured_offline_mode != glowbe::local::kModeStream && !glowbe::local::active()) {
      glowbe::local::resetClock(now_ms);
      glowbe::local::setMode(configured_offline_mode);
    }
  }
}

Diag snapshotDiag() {
  const uint32_t now = millis();
  const bool link_stale = last_udp_rx_ms > 0 && (now - last_udp_rx_ms >= kLinkStaleLogMs);
  return Diag{frames_rx,
              frames_applied,
              drops,
              assembler.incomplete_frame_aborts(),
              g_frame_queue.queue_drops(),
              udp_errors,
              acked_ctrl_seq,
              fps_rx_x10,
              link_economy,
              link_stale};
}

void sendHelloToPeerOrBroadcast() {
  IPAddress peer;
  bool have_peer = false;
  portENTER_CRITICAL(&g_peer_mux);
  peer = last_peer;
  have_peer = have_last_peer;
  portEXIT_CRITICAL(&g_peer_mux);

  uint8_t pkt[96] = {};
  const uint32_t caps = glowbe::sensor::capsMask() | glowbe::wire_v2::kCapSrgbDither;
  const size_t len = glowbe::wire_v2::encodeHello(
      pkt, sizeof(pkt), deviceUid(), GLOWBE_LAYOUT_HASH, GLOWBE_LED_COUNT, kMaxFps, caps,
      GLOWBE_FW_MAJOR, GLOWBE_FW_MINOR, GLOWBE_LAYOUT_ID);
  if (len > 0) {
    glowbe::udp::send(pkt, len, have_peer ? peer : IPAddress(255, 255, 255, 255), kStatusPort);
  }
}

void sendStatusToPeer() {
  IPAddress peer;
  bool have_peer = false;
  portENTER_CRITICAL(&g_peer_mux);
  peer = last_peer;
  have_peer = have_last_peer;
  portEXIT_CRITICAL(&g_peer_mux);

  uint8_t state_flags = 0;
  if (link_economy) state_flags |= 0x01;
  if (glowbe::local::active()) state_flags |= 0x02;
  state_flags |= 0x04;  // low latency capable
  state_flags |= glowbe::wire_v2::kStatusFlagSrgbDither;

  uint8_t pkt[glowbe::wire_v2::kStatusSize] = {};
  glowbe::wire_v2::encodeStatus(
      pkt, deviceUid(), frames_rx, fps_rx_x10, static_cast<uint16_t>(drops),
      static_cast<uint16_t>(assembler.incomplete_frame_aborts()),
      static_cast<uint16_t>(g_frame_queue.queue_drops()), acked_ctrl_seq, last_frame_ts_us,
      static_cast<int8_t>(WiFi.RSSI()), state_flags, 0, 0, GLOWBE_LAYOUT_HASH);
  glowbe::udp::send(pkt, sizeof(pkt), have_peer ? peer : IPAddress(255, 255, 255, 255),
                    kStatusPort);
}

void emitInputEvent(uint8_t sensor_kind, const uint8_t* payload, uint8_t payload_len) {
  IPAddress peer;
  bool have_peer = false;
  portENTER_CRITICAL(&g_peer_mux);
  peer = last_peer;
  have_peer = have_last_peer;
  portEXIT_CRITICAL(&g_peer_mux);

  uint8_t pkt[64] = {};
  const uint32_t seq = ++input_event_seq;
  const size_t len = glowbe::wire_v2::encodeInputEvent(
      pkt, sizeof(pkt), deviceUid(), seq, micros(), sensor_kind, payload, payload_len);
  if (len > 0) {
    glowbe::udp::send(pkt, len, have_peer ? peer : IPAddress(255, 255, 255, 255), kStatusPort);
  }
}

}  // namespace glowbe::stream
