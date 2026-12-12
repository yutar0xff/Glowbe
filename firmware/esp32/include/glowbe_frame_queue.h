#pragma once

#include <Arduino.h>
#include <cstring>
#include <freertos/FreeRTOS.h>
#include <freertos/queue.h>

#include "glowbe_layout.h"

#ifndef GLOWBE_FRAME_QUEUE_DEPTH
#define GLOWBE_FRAME_QUEUE_DEPTH 3
#endif

namespace glowbe::frame_queue {

struct FrameSlot {
  uint8_t format;
  uint8_t brightness;
  uint8_t flags;
  uint32_t timestamp_us;
  alignas(4) uint8_t data[static_cast<size_t>(GLOWBE_LED_COUNT) * 3U];
};

class Queue {
 public:
  bool init() {
    if (queue_ != nullptr) {
      return true;
    }
    queue_ = xQueueCreateStatic(GLOWBE_FRAME_QUEUE_DEPTH, sizeof(FrameSlot), storage_, &control_);
    return queue_ != nullptr;
  }

  void push(uint8_t format, uint8_t brightness, uint8_t flags, uint32_t timestamp_us,
            const uint8_t* payload, size_t len) {
    if (queue_ == nullptr || len > sizeof(scratch_.data)) {
      return;
    }
    scratch_.format = format;
    scratch_.brightness = brightness;
    scratch_.flags = flags;
    scratch_.timestamp_us = timestamp_us;
    memcpy(scratch_.data, payload, len);

    if (xQueueSend(queue_, &scratch_, 0) != pdTRUE) {
      if (xQueueReceive(queue_, &drop_tmp_, 0) == pdTRUE) {
        queue_drops_++;
      }
      if (xQueueSend(queue_, &scratch_, 0) != pdTRUE) {
        queue_drops_++;
      }
    }
  }

  bool pop(FrameSlot& out, TickType_t wait_ticks) {
    if (queue_ == nullptr) {
      return false;
    }
    return xQueueReceive(queue_, &out, wait_ticks) == pdTRUE;
  }

  void reset() {
    if (queue_ == nullptr) {
      queue_drops_ = 0;
      return;
    }
    while (xQueueReceive(queue_, &drop_tmp_, 0) == pdTRUE) {
    }
    queue_drops_ = 0;
  }

  uint32_t queue_drops() const { return queue_drops_; }

 private:
  QueueHandle_t queue_ = nullptr;
  StaticQueue_t control_ = {};
  alignas(4) uint8_t storage_[GLOWBE_FRAME_QUEUE_DEPTH * sizeof(FrameSlot)] = {};
  FrameSlot scratch_ = {};
  FrameSlot drop_tmp_ = {};
  volatile uint32_t queue_drops_ = 0;
};

}  // namespace glowbe::frame_queue
