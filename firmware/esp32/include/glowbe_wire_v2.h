#pragma once

#include <Arduino.h>
#include <cstring>

namespace glowbe::wire_v2 {

constexpr uint8_t kMagic0 = 0x47;
constexpr uint8_t kMagic1 = 0x42;
constexpr uint8_t kVersion = 2;

constexpr uint8_t kMsgFrame = 0x01;
constexpr uint8_t kMsgControl = 0x02;
constexpr uint8_t kMsgHello = 0x10;
constexpr uint8_t kMsgStatus = 0x11;
constexpr uint8_t kMsgInputEvent = 0x12;

constexpr size_t kFrameHeaderSize = 20;
constexpr size_t kControlHeaderSize = 12;
constexpr size_t kStatusSize = 42;
constexpr size_t kMaxChunkPayload = 1440;

constexpr uint8_t kFmtRgb888 = 0;
constexpr uint8_t kFmtRgb565 = 1;

constexpr uint8_t kFlagLowLatency = 0x01;
constexpr uint8_t kFlagClearQueue = 0x02;
constexpr uint8_t kFlagSrgbLinearize = 0x04;

constexpr uint32_t kCapSrgbDither = 1U << 16;
constexpr uint8_t kStatusFlagSrgbDither = 0x08;

constexpr uint8_t kTlvLinkMode = 0x01;
constexpr uint8_t kTlvOfflineMode = 0x02;
constexpr uint8_t kTlvFallbackTimeoutMs = 0x03;
constexpr uint8_t kTlvBrightness = 0x04;
constexpr uint8_t kTlvIdentify = 0x05;

constexpr int32_t kStreamResetFrameLag = 10000;

struct FrameHeader {
  uint32_t frame_id;
  uint32_t timestamp_us;
  uint16_t led_count;
  uint8_t chunk_index;
  uint8_t chunk_count;
  uint8_t pixel_format;
  uint8_t brightness;
  uint8_t flags;
};

struct ControlUpdate {
  uint32_t ctrl_seq = 0;
  bool has_link_mode = false;
  bool link_active = true;
  bool has_offline_mode = false;
  uint8_t offline_mode = 0;
  bool has_fallback_timeout = false;
  uint16_t fallback_timeout_ms = 2500;
  bool has_brightness = false;
  uint8_t brightness = 255;
  bool has_identify = false;
  bool identify = false;
};

inline uint16_t readU16Le(const uint8_t* p) {
  return static_cast<uint16_t>(p[0]) | (static_cast<uint16_t>(p[1]) << 8);
}

inline uint32_t readU32Le(const uint8_t* p) {
  return static_cast<uint32_t>(p[0]) | (static_cast<uint32_t>(p[1]) << 8) |
         (static_cast<uint32_t>(p[2]) << 16) | (static_cast<uint32_t>(p[3]) << 24);
}

inline void writeU16Le(uint8_t* p, uint16_t v) {
  p[0] = static_cast<uint8_t>(v & 0xff);
  p[1] = static_cast<uint8_t>((v >> 8) & 0xff);
}

inline void writeU32Le(uint8_t* p, uint32_t v) {
  p[0] = static_cast<uint8_t>(v & 0xff);
  p[1] = static_cast<uint8_t>((v >> 8) & 0xff);
  p[2] = static_cast<uint8_t>((v >> 16) & 0xff);
  p[3] = static_cast<uint8_t>((v >> 24) & 0xff);
}

inline void writeU64Le(uint8_t* p, uint64_t v) {
  for (int i = 0; i < 8; i++) {
    p[i] = static_cast<uint8_t>((v >> (i * 8)) & 0xff);
  }
}

inline bool isWireV2Header(const uint8_t* data, size_t len) {
  return len >= 4 && data[0] == kMagic0 && data[1] == kMagic1 && data[2] == kVersion;
}

inline bool parseFrameHeader(const uint8_t* data, size_t len, FrameHeader& out) {
  if (!isWireV2Header(data, len) || data[3] != kMsgFrame || len < kFrameHeaderSize) {
    return false;
  }
  out.frame_id = readU32Le(data + 4);
  out.timestamp_us = readU32Le(data + 8);
  out.led_count = readU16Le(data + 12);
  out.chunk_index = data[14];
  out.chunk_count = data[15];
  out.pixel_format = data[16];
  out.brightness = data[17];
  out.flags = data[18];
  if (out.pixel_format != kFmtRgb888 && out.pixel_format != kFmtRgb565) {
    return false;
  }
  if (out.chunk_count == 0 || out.chunk_index >= out.chunk_count) {
    return false;
  }
  if (len - kFrameHeaderSize > kMaxChunkPayload) {
    return false;
  }
  return true;
}

inline bool parseControl(const uint8_t* data, size_t len, ControlUpdate& out) {
  if (!isWireV2Header(data, len) || data[3] != kMsgControl || len < kControlHeaderSize) {
    return false;
  }
  out = ControlUpdate{};
  out.ctrl_seq = readU32Le(data + 4);
  const uint16_t tlv_count = readU16Le(data + 8);
  size_t pos = kControlHeaderSize;
  for (uint16_t i = 0; i < tlv_count; i++) {
    if (pos + 2 > len) return false;
    const uint8_t t = data[pos];
    const uint8_t l = data[pos + 1];
    pos += 2;
    if (pos + l > len) return false;
    switch (t) {
      case kTlvLinkMode:
        if (l >= 1) {
          out.has_link_mode = true;
          out.link_active = data[pos] != 0;
        }
        break;
      case kTlvOfflineMode:
        if (l >= 1) {
          out.has_offline_mode = true;
          out.offline_mode = data[pos];
        }
        break;
      case kTlvFallbackTimeoutMs:
        if (l >= 2) {
          out.has_fallback_timeout = true;
          out.fallback_timeout_ms = readU16Le(data + pos);
        }
        break;
      case kTlvBrightness:
        if (l >= 1) {
          out.has_brightness = true;
          out.brightness = data[pos];
        }
        break;
      case kTlvIdentify:
        if (l >= 1) {
          out.has_identify = true;
          out.identify = data[pos] != 0;
        }
        break;
      default:
        break;
    }
    pos += l;
  }
  return true;
}

inline size_t encodeHello(uint8_t* out, size_t max_len, uint64_t device_uid, uint32_t layout_hash,
                          uint16_t led_count, uint16_t max_fps, uint32_t caps_mask,
                          uint8_t fw_major, uint8_t fw_minor, const char* layout_id) {
  const size_t id_len = strlen(layout_id);
  const size_t total = 27 + id_len;
  if (total > max_len || id_len > 255) return 0;
  out[0] = kMagic0;
  out[1] = kMagic1;
  out[2] = kVersion;
  out[3] = kMsgHello;
  writeU64Le(out + 4, device_uid);
  writeU32Le(out + 12, layout_hash);
  writeU16Le(out + 16, led_count);
  writeU16Le(out + 18, max_fps);
  writeU32Le(out + 20, caps_mask);
  out[24] = fw_major;
  out[25] = fw_minor;
  out[26] = static_cast<uint8_t>(id_len);
  memcpy(out + 27, layout_id, id_len);
  return total;
}

inline void encodeStatus(uint8_t* out, uint64_t device_uid, uint32_t frames_complete,
                         uint16_t fps_rx_x10, uint16_t drops, uint16_t frame_aborts,
                         uint16_t queue_drops, uint32_t acked_ctrl_seq, uint32_t last_frame_ts_us,
                         int8_t rssi, uint8_t state_flags, uint16_t battery_mv, int16_t temp_c_x10,
                         uint32_t layout_hash) {
  out[0] = kMagic0;
  out[1] = kMagic1;
  out[2] = kVersion;
  out[3] = kMsgStatus;
  writeU64Le(out + 4, device_uid);
  writeU32Le(out + 12, frames_complete);
  writeU16Le(out + 16, fps_rx_x10);
  writeU16Le(out + 18, drops);
  writeU16Le(out + 20, frame_aborts);
  writeU16Le(out + 22, queue_drops);
  writeU32Le(out + 24, acked_ctrl_seq);
  writeU32Le(out + 28, last_frame_ts_us);
  out[32] = static_cast<uint8_t>(rssi);
  out[33] = state_flags;
  writeU16Le(out + 34, battery_mv);
  writeU16Le(out + 36, static_cast<uint16_t>(temp_c_x10));
  writeU32Le(out + 38, layout_hash);
}

inline size_t encodeInputEvent(uint8_t* out, size_t max_len, uint64_t device_uid,
                               uint32_t event_seq, uint32_t timestamp_us, uint8_t sensor_kind,
                               const uint8_t* payload, uint8_t payload_len) {
  const size_t total = 22 + payload_len;
  if (total > max_len) return 0;
  out[0] = kMagic0;
  out[1] = kMagic1;
  out[2] = kVersion;
  out[3] = kMsgInputEvent;
  writeU64Le(out + 4, device_uid);
  writeU32Le(out + 12, event_seq);
  writeU32Le(out + 16, timestamp_us);
  out[20] = sensor_kind;
  out[21] = payload_len;
  if (payload_len > 0 && payload != nullptr) {
    memcpy(out + 22, payload, payload_len);
  }
  return total;
}

template <uint16_t LedCount>
class FrameAssembler {
 public:
  static constexpr size_t kMaxBytes = static_cast<size_t>(LedCount) * 3U;
  static constexpr uint8_t kMaxChunks = 16;

  FrameAssembler() { reset(); }

  static bool frame_before(uint32_t a, uint32_t b) {
    return a != b && static_cast<int32_t>(a - b) < 0;
  }

  void reset() {
    assembling_id_ = 0;
    chunk_count_ = 0;
    received_bytes_ = 0;
    expected_bytes_ = 0;
    pixel_format_ = kFmtRgb888;
    brightness_ = 255;
    flags_ = 0;
    timestamp_us_ = 0;
    received_mask_ = 0;
    memset(chunk_sizes_, 0, sizeof(chunk_sizes_));
    have_last_completed_ = false;
    last_completed_id_ = 0;
  }

  bool ingest(const FrameHeader& hdr, const uint8_t* payload, size_t payload_len) {
    if (hdr.led_count != LedCount || hdr.chunk_count == 0 || hdr.chunk_count > kMaxChunks ||
        hdr.chunk_index >= hdr.chunk_count) {
      return false;
    }

    const size_t total_bytes =
        hdr.pixel_format == kFmtRgb565 ? static_cast<size_t>(LedCount) * 2U : kMaxBytes;
    const uint8_t expected_chunks =
        static_cast<uint8_t>((total_bytes + kMaxChunkPayload - 1) / kMaxChunkPayload);
    if (hdr.chunk_count != expected_chunks) {
      return false;
    }

    if (have_last_completed_ && frame_before(hdr.frame_id, last_completed_id_)) {
      const int32_t delta = static_cast<int32_t>(hdr.frame_id - last_completed_id_);
      if (delta < -kStreamResetFrameLag) {
        reset();
      } else {
        return false;
      }
    }
    if (chunk_count_ > 0 && frame_before(hdr.frame_id, assembling_id_)) {
      return false;
    }

    if (hdr.frame_id != assembling_id_ || chunk_count_ == 0) {
      if (chunk_count_ > 0 && !isComplete()) {
        incomplete_frame_aborts_++;
      }
      assembling_id_ = hdr.frame_id;
      chunk_count_ = hdr.chunk_count;
      expected_bytes_ = total_bytes;
      pixel_format_ = hdr.pixel_format;
      brightness_ = hdr.brightness;
      flags_ = hdr.flags;
      timestamp_us_ = hdr.timestamp_us;
      received_bytes_ = 0;
      received_mask_ = 0;
      memset(chunk_sizes_, 0, sizeof(chunk_sizes_));
    }

    if (hdr.chunk_count != chunk_count_ || hdr.pixel_format != pixel_format_) {
      return false;
    }

    const size_t offset = static_cast<size_t>(hdr.chunk_index) * kMaxChunkPayload;
    const size_t remain = total_bytes - offset;
    const size_t expected_len = remain > kMaxChunkPayload ? kMaxChunkPayload : remain;
    if (payload_len != expected_len || offset + payload_len > kMaxBytes) {
      return false;
    }

    const uint16_t bit = static_cast<uint16_t>(1U << hdr.chunk_index);
    if (received_mask_ & bit) {
      received_bytes_ -= chunk_sizes_[hdr.chunk_index];
    }

    memcpy(buffer_ + offset, payload, payload_len);
    chunk_sizes_[hdr.chunk_index] = static_cast<uint16_t>(payload_len);
    received_mask_ |= bit;
    received_bytes_ += payload_len;

    if (!isComplete()) {
      return false;
    }
    last_completed_id_ = assembling_id_;
    have_last_completed_ = true;
    return true;
  }

  const uint8_t* buffer() const { return buffer_; }
  size_t expected_bytes() const { return expected_bytes_; }
  uint8_t pixel_format() const { return pixel_format_; }
  uint8_t brightness() const { return brightness_; }
  uint8_t flags() const { return flags_; }
  uint32_t timestamp_us() const { return timestamp_us_; }
  uint32_t incomplete_frame_aborts() const { return incomplete_frame_aborts_; }

 private:
  bool isComplete() const {
    if (chunk_count_ == 0 || received_bytes_ != expected_bytes_) return false;
    const uint16_t full_mask = static_cast<uint16_t>((1U << chunk_count_) - 1U);
    return (received_mask_ & full_mask) == full_mask;
  }

  uint32_t assembling_id_ = 0;
  uint8_t chunk_count_ = 0;
  size_t expected_bytes_ = 0;
  size_t received_bytes_ = 0;
  uint8_t pixel_format_ = kFmtRgb888;
  uint8_t brightness_ = 255;
  uint8_t flags_ = 0;
  uint32_t timestamp_us_ = 0;
  uint16_t received_mask_ = 0;
  uint16_t chunk_sizes_[kMaxChunks] = {};
  alignas(4) uint8_t buffer_[kMaxBytes] = {};
  uint32_t incomplete_frame_aborts_ = 0;
  uint32_t last_completed_id_ = 0;
  bool have_last_completed_ = false;
};

}  // namespace glowbe::wire_v2
