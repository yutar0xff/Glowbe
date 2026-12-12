#pragma once

#include <Arduino.h>
#include <stdint.h>

#include "glowbe_brightness.h"
#include "glowbe_wire_v2.h"

namespace glowbe::dither {

// Exact IEC 61966-2-1 sRGB (0..255) -> Linear 16-bit (0..65535) lookup table.
static const uint16_t kSrgbToLinear16[256] = {
      0,    20,    40,    60,    80,    99,   119,   139,   159,   179,   199,   219,   241,   264,   288,   313,
    340,   367,   396,   427,   458,   491,   526,   562,   599,   637,   677,   718,   761,   805,   851,   898,
    947,   997,  1048,  1101,  1156,  1212,  1270,  1330,  1391,  1453,  1517,  1583,  1651,  1720,  1790,  1863,
   1937,  2013,  2090,  2170,  2250,  2333,  2418,  2504,  2592,  2681,  2773,  2866,  2961,  3058,  3157,  3258,
   3360,  3464,  3570,  3678,  3788,  3900,  4014,  4129,  4247,  4366,  4488,  4611,  4736,  4864,  4993,  5124,
   5257,  5392,  5530,  5669,  5810,  5953,  6099,  6246,  6395,  6547,  6700,  6856,  7014,  7174,  7335,  7500,
   7666,  7834,  8004,  8177,  8352,  8528,  8708,  8889,  9072,  9258,  9445,  9635,  9828, 10022, 10219, 10417,
  10619, 10822, 11028, 11235, 11446, 11658, 11873, 12090, 12309, 12530, 12754, 12980, 13209, 13440, 13673, 13909,
  14146, 14387, 14629, 14874, 15122, 15371, 15623, 15878, 16135, 16394, 16656, 16920, 17187, 17456, 17727, 18001,
  18277, 18556, 18837, 19121, 19407, 19696, 19987, 20281, 20577, 20876, 21177, 21481, 21787, 22096, 22407, 22721,
  23038, 23357, 23678, 24002, 24329, 24658, 24990, 25325, 25662, 26001, 26344, 26688, 27036, 27386, 27739, 28094,
  28452, 28813, 29176, 29542, 29911, 30282, 30656, 31033, 31412, 31794, 32179, 32567, 32957, 33350, 33745, 34143,
  34544, 34948, 35355, 35764, 36176, 36591, 37008, 37429, 37852, 38278, 38706, 39138, 39572, 40009, 40449, 40891,
  41337, 41785, 42236, 42690, 43147, 43606, 44069, 44534, 45002, 45473, 45947, 46423, 46903, 47385, 47871, 48359,
  48850, 49344, 49841, 50341, 50844, 51349, 51858, 52369, 52884, 53401, 53921, 54445, 54971, 55500, 56032, 56567,
  57105, 57646, 58190, 58737, 59287, 59840, 60396, 60955, 61517, 62082, 62650, 63221, 63795, 64372, 64952, 65535
};

/// Flicker-free Correlated Spatial Dithering + Adaptive Low-Light Density Boost + ABL.
///
/// Instead of temporal ΣΔ toggling across frames (which creates visible 15-55 Hz beats on
/// 800 kHz WS2812B LEDs), this pipeline:
/// 1. Converts calibrated sRGB inputs to 16-bit linear light via `kSrgbToLinear16`.
/// 2. Caps per-pixel duty at indoor-friendly `kMaxPixelDuty` (80/255 = 2x static `40/255` cap on
///    60panels) so max brightness is comfortable without washing out dark themes.
/// 3. Computes total frame channel energy and applies a uniform, hue-preserving Dynamic Current
///    Limiter (ABL) scaling factor whenever total draw would exceed `GLOWBE_MAX_CURRENT_MA`.
/// 4. Applies Adaptive Low-Light Spatial Density Boost when pixel peak < `kFidelityFloorQ8` (6
///    PWM steps): concentrates light onto 25-100% of LEDs at up to 4x higher PWM so total frame
///    brightness and current remain unchanged with 0 Hz flicker while preserving accurate multi-
///    channel R:G:B theme hues.
/// 5. Quantizes R, G, B with ONE shared per-LED golden-ratio spatial threshold (`led_hash_[led]`)
///    so stray single-color R/G/B speckle is eliminated.
template <size_t LedCount>
class SpatialAblDither {
 public:
  static constexpr uint32_t kMaxPixelDuty =
      (kGlowbeLedBrightness > 80U) ? static_cast<uint32_t>(kGlowbeLedBrightness) : 80U;
  static constexpr uint32_t kFidelityFloorQ8 = 6U << 8;  // Target >= 6 PWM steps on lit LEDs
  static constexpr uint32_t kMinDensityQ8 = 64U;         // Min 25% LED density (up to 4x boost)
  static constexpr uint32_t kMaxChannelSum =
      (kGlowbeMaxCurrentMa * 3U * 255U) / kGlowbeLedWhiteMa;

  void init() {
    // Fixed per-LED golden-ratio spatial hash (0..255), shared across R/G/B (0 Hz flicker,
    // zero chromatic speckle, anti-clumping within 21-LED panels and across panels).
    for (size_t led = 0; led < LedCount; led++) {
      led_hash_[led] = static_cast<uint8_t>((led * 159U + (led / 21U) * 86U) & 0xFFU);
    }
  }

  void renderFrame(const uint8_t* src, uint8_t format, uint8_t brightness, uint8_t flags,
                   uint8_t* out_rgb888) {
    // Desired gain in Q8 output PWM units: max = 80 * 256 = 20480 (fits u16 cleanly).
    const uint32_t desired_gain_q8 =
        (static_cast<uint32_t>(brightness) * kMaxPixelDuty * 256U + 127U) / 255U;
    const bool srgb_lin = (flags & glowbe::wire_v2::kFlagSrgbLinearize) != 0;

    uint64_t total_q8 = 0;
    if (format == glowbe::wire_v2::kFmtRgb565) {
      for (size_t i = 0; i < LedCount; i++) {
        const size_t o2 = i * 2U;
        const size_t o3 = i * 3U;
        const uint16_t v =
            static_cast<uint16_t>(src[o2]) | (static_cast<uint16_t>(src[o2 + 1]) << 8);
        const uint8_t r5 = static_cast<uint8_t>((v >> 11) & 0x1fU);
        const uint8_t g6 = static_cast<uint8_t>((v >> 5) & 0x3fU);
        const uint8_t b5 = static_cast<uint8_t>(v & 0x1fU);
        const uint8_t r = static_cast<uint8_t>((r5 << 3) | (r5 >> 2));
        const uint8_t g = static_cast<uint8_t>((g6 << 2) | (g6 >> 4));
        const uint8_t b = static_cast<uint8_t>((b5 << 3) | (b5 >> 2));
        total_q8 += decodeScale(o3, r, desired_gain_q8, srgb_lin);
        total_q8 += decodeScale(o3 + 1U, g, desired_gain_q8, srgb_lin);
        total_q8 += decodeScale(o3 + 2U, b, desired_gain_q8, srgb_lin);
      }
    } else {
      const size_t n_bytes = LedCount * 3U;
      for (size_t idx = 0; idx < n_bytes; idx++) {
        total_q8 += decodeScale(idx, src[idx], desired_gain_q8, srgb_lin);
      }
    }

    // Dynamic Current Limiter (ABL): uniform hue-preserving scale if total > budget.
    const uint64_t max_total_q8 = static_cast<uint64_t>(kMaxChannelSum) << 8;
    const uint32_t abl_scale_q16 = (total_q8 > max_total_q8)
                                       ? static_cast<uint32_t>((max_total_q8 << 16) / total_q8)
                                       : 65536U;

    for (size_t led = 0; led < LedCount; led++) {
      const size_t o3 = led * 3U;
      uint32_t r_q8 = target_q8_[o3];
      uint32_t g_q8 = target_q8_[o3 + 1U];
      uint32_t b_q8 = target_q8_[o3 + 2U];

      if (abl_scale_q16 != 65536U) {
        r_q8 = static_cast<uint32_t>((static_cast<uint64_t>(r_q8) * abl_scale_q16) >> 16);
        g_q8 = static_cast<uint32_t>((static_cast<uint64_t>(g_q8) * abl_scale_q16) >> 16);
        b_q8 = static_cast<uint32_t>((static_cast<uint64_t>(b_q8) * abl_scale_q16) >> 16);
      }

      const uint32_t peak_q8 =
          (r_q8 >= g_q8) ? ((r_q8 >= b_q8) ? r_q8 : b_q8) : ((g_q8 >= b_q8) ? g_q8 : b_q8);
      if (peak_q8 == 0U) {
        out_rgb888[o3] = 0U;
        out_rgb888[o3 + 1U] = 0U;
        out_rgb888[o3 + 2U] = 0U;
        continue;
      }

      const uint32_t h = static_cast<uint32_t>(led_hash_[led]);
      if (peak_q8 < kFidelityFloorQ8) {
        uint32_t prob_q8 = (peak_q8 * 256U) / kFidelityFloorQ8;
        if (prob_q8 < kMinDensityQ8) {
          prob_q8 = kMinDensityQ8;
        }
        if (h >= prob_q8) {
          out_rgb888[o3] = 0U;
          out_rgb888[o3 + 1U] = 0U;
          out_rgb888[o3 + 2U] = 0U;
          continue;
        }
        const uint32_t inv_prob_q16 = (256UL << 16) / prob_q8;
        const uint32_t h2 = (h * inv_prob_q16) >> 16;
        out_rgb888[o3] = quantizeChannel((r_q8 * inv_prob_q16) >> 16, h2);
        out_rgb888[o3 + 1U] = quantizeChannel((g_q8 * inv_prob_q16) >> 16, h2);
        out_rgb888[o3 + 2U] = quantizeChannel((b_q8 * inv_prob_q16) >> 16, h2);
      } else {
        out_rgb888[o3] = quantizeChannel(r_q8, h);
        out_rgb888[o3 + 1U] = quantizeChannel(g_q8, h);
        out_rgb888[o3 + 2U] = quantizeChannel(b_q8, h);
      }
    }
  }

 private:
  static inline uint8_t quantizeChannel(uint32_t val_q8, uint32_t thresh) {
    if (val_q8 == 0U) {
      return 0U;
    }
    const uint32_t q = (val_q8 + thresh) >> 8;
    return (q > 255U) ? 255U : static_cast<uint8_t>(q);
  }

  inline uint16_t decodeScale(size_t idx, uint8_t v, uint32_t desired_gain_q8, bool srgb_lin) {
    if (v == 0U) {
      target_q8_[idx] = 0U;
      return 0U;
    }
    const uint32_t lin16 =
        srgb_lin ? static_cast<uint32_t>(kSrgbToLinear16[v]) : static_cast<uint32_t>(v) * 257U;
    const uint32_t lin_norm = lin16 + (lin16 >> 15);
    const uint16_t val_q8 =
        static_cast<uint16_t>((static_cast<uint64_t>(lin_norm) * desired_gain_q8) >> 16);
    target_q8_[idx] = val_q8;
    return val_q8;
  }

  uint16_t target_q8_[LedCount * 3U] = {};
  uint8_t led_hash_[LedCount] = {};
};

}  // namespace glowbe::dither
