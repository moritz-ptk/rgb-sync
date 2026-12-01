//! Default calibration, used for a device until the user calibrates it.
//!
//! Matched by vendor and device type; the first matching entry wins.

use crate::color::Calibration;
use crate::device::Kind;

struct Profile {
    /// Lowercase substring of the vendor name, or `None` for any vendor.
    vendor: Option<&'static str>,
    kinds: &'static [Kind],
    calibration: Calibration,
}

const fn gains(red: f64, green: f64, blue: f64, saturation: f64) -> Calibration {
    Calibration { red, green, blue, saturation }
}

static PROFILES: &[Profile] = &[
    // Washed-out colours under its translucent keycaps (measured on an AK820 Max Plus).
    Profile { vendor: Some("ajazz"), kinds: &[Kind::Keyboard], calibration: gains(1.0, 1.0, 1.0, 1.4) },
    // Addressable 5050 LEDs (fans, strips) look bluish-green at full white. Values from
    // FastLED's `TypicalLEDStrip` colour correction (#FFB0F0).
    Profile { vendor: None, kinds: &[Kind::LedStrip, Kind::Cooler], calibration: gains(1.0, 0.69, 0.94, 1.0) },
];

pub fn default_calibration(vendor: &str, kind: Kind) -> Calibration {
    let vendor = vendor.to_lowercase();
    PROFILES
        .iter()
        .find(|p| p.kinds.contains(&kind) && p.vendor.is_none_or(|v| vendor.contains(v)))
        .map_or_else(Calibration::default, |p| p.calibration)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching() {
        assert_eq!(default_calibration("AJAZZ", Kind::Keyboard).saturation, 1.4);
        assert_eq!(default_calibration("Ajazz", Kind::Mouse), Calibration::default());
        assert_eq!(default_calibration("Corsair", Kind::LedStrip).green, 0.69);
        assert_eq!(default_calibration("Razer", Kind::Mouse), Calibration::default());
    }
}
