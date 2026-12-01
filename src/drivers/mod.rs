//! Built-in drivers that talk to devices directly over hidraw.

mod ajazz;
mod logitech;
mod msi;
mod razer;

use crate::color::Rgb;
use crate::device::Kind;
use crate::error::Result;
use crate::hid::HidNode;

pub struct Probe {
    /// Stable identifier, used to remember per-device settings.
    pub id: String,
    pub vendor: &'static str,
    pub name: String,
    pub kind: Kind,
    /// If several hidraw nodes report the same `id`, the highest priority wins
    /// (e.g. a keyboard's cable over its wireless dongle).
    pub priority: u8,
}

pub trait Driver: Sync {
    /// Returns `Some` if this driver can control `node`. May talk to the device.
    fn probe(&self, node: &HidNode) -> Option<Probe>;

    /// Sets all LEDs to a static colour. Black turns the lighting off.
    fn set_color(&self, node: &HidNode, color: Rgb) -> Result<()>;
}

pub static DRIVERS: &[&dyn Driver] = &[
    &msi::MysticLight185,
    &logitech::HidPpRgb,
    &razer::KrakenV3,
    &razer::Chroma,
    &ajazz::Ak820MaxPlus,
];
