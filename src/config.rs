use crate::color::{Calibration, Rgb};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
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
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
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

    pub fn calibration(&self, id: &str) -> Calibration {
        self.calibration.get(id).copied().unwrap_or_default()
    }

    pub fn set_calibration(&mut self, id: &str, cal: Calibration) {
        if cal.is_identity() {
            self.calibration.remove(id);
        } else {
            self.calibration.insert(id.to_owned(), cal);
        }
    }

    /// The colour that should be sent to the device `id`.
    pub fn output_for(&self, id: &str) -> Rgb {
        if self.on {
            self.calibration(id).apply(self.color)
        } else {
            Rgb::BLACK
        }
    }
}
