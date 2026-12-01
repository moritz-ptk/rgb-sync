use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Rgb = Rgb::new(0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }

    pub fn to_array(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    /// Euclidean distance with channels scaled to 0..=1.
    pub fn distance(self, other: Rgb) -> f64 {
        let d = |a: u8, b: u8| (f64::from(a) - f64::from(b)) / 255.0;
        (d(self.r, other.r).powi(2) + d(self.g, other.g).powi(2) + d(self.b, other.b).powi(2)).sqrt()
    }

    /// Scales the HSV saturation by `factor`, keeping hue and value.
    pub fn saturate(self, factor: f64) -> Rgb {
        let [r, g, b] = self.to_array().map(|v| f64::from(v) / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        if max == 0.0 || max == min {
            return self;
        }
        let s = (max - min) / max;
        // For a fixed hue and value, each channel's distance from `max` is proportional to s.
        let k = (s * factor).min(1.0) / s;
        let f = |v: f64| ((max - (max - v) * k).clamp(0.0, 1.0) * 255.0).round() as u8;
        Rgb::new(f(r), f(g), f(b))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseRgbError;

impl fmt::Display for ParseRgbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a colour like #RRGGBB")
    }
}

impl std::error::Error for ParseRgbError {}

impl FromStr for Rgb {
    type Err = ParseRgbError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() != 6 || !hex.is_ascii() {
            return Err(ParseRgbError);
        }
        let v = u32::from_str_radix(hex, 16).map_err(|_| ParseRgbError)?;
        Ok(Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

/// Per-device correction so that different devices show the same colour.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Calibration {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub saturation: f64,
}

impl Default for Calibration {
    fn default() -> Self {
        Calibration { red: 1.0, green: 1.0, blue: 1.0, saturation: 1.0 }
    }
}

impl Calibration {
    pub fn apply(&self, c: Rgb) -> Rgb {
        let c = c.saturate(self.saturation);
        let scale = |v: u8, gain: f64| (f64::from(v) * gain.clamp(0.0, 1.0)).round() as u8;
        Rgb::new(scale(c.r, self.red), scale(c.g, self.green), scale(c.b, self.blue))
    }

    /// Linear blend from `self` (t = 0) to `other` (t = 1).
    pub fn lerp(&self, other: &Calibration, t: f64) -> Calibration {
        let f = |a: f64, b: f64| a + (b - a) * t;
        Calibration {
            red: f(self.red, other.red),
            green: f(self.green, other.green),
            blue: f(self.blue, other.blue),
            saturation: f(self.saturation, other.saturation),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format() {
        assert_eq!("#70C080".parse(), Ok(Rgb::new(0x70, 0xC0, 0x80)));
        assert_eq!("70c080".parse(), Ok(Rgb::new(0x70, 0xC0, 0x80)));
        assert_eq!("#70C08".parse::<Rgb>(), Err(ParseRgbError));
        assert_eq!(Rgb::new(0x70, 0xC0, 0x80).to_string(), "#70C080");
    }

    #[test]
    fn saturate() {
        assert_eq!(Rgb::new(0x70, 0xC0, 0x80).saturate(1.4), Rgb::new(0x50, 0xC0, 0x66));
        assert_eq!(Rgb::new(0x80, 0x80, 0x80).saturate(2.0), Rgb::new(0x80, 0x80, 0x80));
        assert_eq!(Rgb::BLACK.saturate(2.0), Rgb::BLACK);
        assert_eq!(Rgb::new(0xFF, 0, 0).saturate(0.0), Rgb::new(0xFF, 0xFF, 0xFF));
    }

    #[test]
    fn calibration() {
        let c = Rgb::new(200, 100, 50);
        assert_eq!(Calibration::default().apply(c), c);
        let cal = Calibration { red: 0.5, blue: 0.0, ..Default::default() };
        assert_eq!(cal.apply(c), Rgb::new(100, 100, 0));
    }
}
