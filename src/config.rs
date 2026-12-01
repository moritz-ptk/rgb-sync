use crate::color::{Calibration, Rgb};
use crate::device::Device;
use crate::profiles;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub color: Rgb,
    pub on: bool,
    /// Devices are enabled unless listed here, so new devices are picked up automatically.
    pub disabled: BTreeSet<String>,
    pub calibration: BTreeMap<String, Calibration>,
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

    /// The user's calibration for `device`, or the default profile for its vendor and type.
    pub fn calibration(&self, device: &Device) -> Calibration {
        let default = || profiles::default_calibration(&device.vendor, device.kind);
        self.calibration.get(&device.id).copied().unwrap_or_else(default)
    }

    pub fn set_calibration(&mut self, device: &Device, cal: Calibration) {
        if cal == profiles::default_calibration(&device.vendor, device.kind) {
            self.calibration.remove(&device.id);
        } else {
            self.calibration.insert(device.id.clone(), cal);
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
