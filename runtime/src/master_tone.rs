//! Device master brightness constants and clamping helpers.

pub const DEFAULT_MASTER_BRIGHTNESS: f64 = 1.0;

pub fn clamp_brightness(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_clamps_to_unit_interval() {
        assert_eq!(clamp_brightness(-0.2), 0.0);
        assert_eq!(clamp_brightness(0.45), 0.45);
        assert_eq!(clamp_brightness(1.8), 1.0);
    }
}
