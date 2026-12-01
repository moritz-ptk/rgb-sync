use crate::color::{Calibration, Rgb};
use crate::device::Device;
use crate::profiles;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

/// How far (see [`Rgb::distance`]) a calibration reaches into neighbouring colours
/// before fading out to the device default.
const CALIBRATION_REACH: f64 = 0.25;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredConfig")]
pub struct Config {
    pub color: Rgb,
    pub on: bool,
    /// Devices are enabled unless listed here, so new devices are picked up automatically.
    pub disabled: BTreeSet<String>,
    /// Device id -> colour -> calibration made while that colour was active.
    pub calibration: BTreeMap<String, BTreeMap<Rgb, Calibration>>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            color: Rgb::new(0xFF, 0x60, 0x10),
            on: true,
            disabled: BTreeSet::new(),
            calibration: BTreeMap::new(),
        }
    }
}

/// The file format, which also accepts the older one calibration per device.
#[derive(Deserialize)]
#[serde(default)]
struct StoredConfig {
    color: Rgb,
    on: bool,
    disabled: BTreeSet<String>,
    calibration: BTreeMap<String, StoredCalibration>,
}

impl Default for StoredConfig {
    fn default() -> Self {
        let Config { color, on, disabled, .. } = Config::default();
        StoredConfig { color, on, disabled, calibration: BTreeMap::new() }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredCalibration {
    PerColor(BTreeMap<Rgb, Calibration>),
    Single(Calibration),
}

impl From<StoredConfig> for Config {
    fn from(s: StoredConfig) -> Self {
        let calibration = s
            .calibration
            .into_iter()
            .map(|(id, cal)| match cal {
                StoredCalibration::PerColor(map) => (id, map),
                // Old calibrations were made against whatever colour was active.
                StoredCalibration::Single(cal) => (id, BTreeMap::from([(s.color, cal)])),
            })
            .collect();
        Config { color: s.color, on: s.on, disabled: s.disabled, calibration }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
        base.join("rgb-sync/config.json")
    }

    pub fn load() -> Self {
        Self::try_load().unwrap_or_default()
    }

    /// Like [`Config::load`], but `None` if the file is missing or invalid.
    pub fn try_load() -> Option<Self> {
        let json = std::fs::read_to_string(Self::path()).ok()?;
        serde_json::from_str(&json).ok()
    }

    pub fn save(&self) -> io::Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        !self.disabled.contains(id)
    }

    /// The calibration for `device` at the current colour. Without one for exactly this
    /// colour, the nearest calibrated colour is blended with the device's default profile.
    pub fn calibration(&self, device: &Device) -> Calibration {
        let default = profiles::default_calibration(&device.vendor, device.kind);
        let nearest = self.calibration.get(&device.id).and_then(|map| {
            map.iter()
                .map(|(color, cal)| (color.distance(self.color), cal))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        });
        match nearest {
            Some((d, cal)) if d < CALIBRATION_REACH => default.lerp(cal, 1.0 - d / CALIBRATION_REACH),
            _ => default,
        }
    }

    /// Whether `device` has a calibration for exactly the current colour.
    pub fn is_calibrated(&self, device: &Device) -> bool {
        self.calibration.get(&device.id).is_some_and(|map| map.contains_key(&self.color))
    }

    pub fn set_calibration(&mut self, device: &Device, cal: Calibration) {
        self.calibration.entry(device.id.clone()).or_default().insert(self.color, cal);
    }

    pub fn reset_calibration(&mut self, device: &Device) {
        if let Some(map) = self.calibration.get_mut(&device.id) {
            map.remove(&self.color);
            if map.is_empty() {
                self.calibration.remove(&device.id);
            }
        }
    }

    /// The colour that should be sent to `device`.
    pub fn output_for(&self, device: &Device) -> Rgb {
        if self.on {
            self.calibration(device).apply(self.color)
        } else {
            Rgb::BLACK
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{Backend, Kind};

    fn device() -> Device {
        Device {
            id: "dev".into(),
            name: "Device".into(),
            vendor: "Test".into(),
            kind: Kind::Mouse,
            backend: Backend::OpenRgb { name: String::new(), location: String::new() },
        }
    }

    #[test]
    fn migrates_single_calibration_to_current_colour() {
        let json = r##"{"color": "#FF6010", "calibration": {"dev": {"green": 0.5}}}"##;
        let config: Config = serde_json::from_str(json).unwrap();
        let cal = Calibration { green: 0.5, ..Default::default() };
        assert_eq!(config.calibration["dev"], BTreeMap::from([(Rgb::new(0xFF, 0x60, 0x10), cal)]));

        let round_trip: Config = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(round_trip, config);
    }

    #[test]
    fn calibration_is_per_colour() {
        let dev = device();
        let orange = Calibration { green: 0.5, ..Default::default() };
        let mut config = Config { color: Rgb::new(0xFF, 0x60, 0x10), ..Default::default() };
        config.set_calibration(&dev, orange);
        assert!(config.is_calibrated(&dev));
        assert_eq!(config.calibration(&dev), orange);

        config.color = Rgb::new(0xFF, 0x64, 0x10);
        assert!(!config.is_calibrated(&dev));
        let near = config.calibration(&dev).green;
        assert!(near > 0.5 && near < 0.6);

        config.color = Rgb::new(0x10, 0x40, 0xFF);
        assert_eq!(config.calibration(&dev), Calibration::default());

        config.color = Rgb::new(0xFF, 0x60, 0x10);
        config.reset_calibration(&dev);
        assert!(config.calibration.is_empty());
    }
}
