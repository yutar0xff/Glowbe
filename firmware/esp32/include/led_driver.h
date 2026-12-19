#pragma once

#include <stdint.h>

#include "glowbe_brightness.h"

void glowbe_led_init();
void glowbe_led_wait_ready();
void glowbe_led_set_rgb(const uint8_t* rgb);
void glowbe_led_set_rgb_scaled(const uint8_t* rgb, uint8_t brightness);
void glowbe_led_set_rgb565_scaled(const uint8_t* rgb565, uint8_t brightness);
void glowbe_led_show();
void glowbe_led_write_raw_and_show(const uint8_t* raw_rgb);
void glowbe_led_apply_rgb(const uint8_t* rgb);
void glowbe_led_clear();
const char* glowbe_led_driver_name();
