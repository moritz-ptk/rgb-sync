//! MSI Mystic Light motherboards using the 185-byte feature report
//! (layout from OpenRGB's `MSIMotherboard185Controller`).
//!
//! Each zone is `[effect, r, g, b, speed | brightness << 2, r2, g2, b2, flags, padding]`.

use super::{Driver, Probe};
use crate::color::Rgb;
use crate::device::Kind;
use crate::error::{Error, Result};
use crate::hid::HidNode;

const VENDOR_MSI: u16 = 0x1462;
const REPORT_ID: u8 = 0x52;
const REPORT_LEN: usize = 185;

/// JRGB1, JRAINBOW1, JRAINBOW2, on-board LEDs 0–6.
const ZONES: [usize; 10] = [1, 31, 42, 74, 84, 94, 104, 114, 124, 134];
const ZONE_ONBOARD: usize = 74;
const SAVE_TO_FLASH: usize = 184;

const EFFECT_STATIC: u8 = 1;
const BRIGHTNESS_MAX: u8 = 10;
const FLAG_CUSTOM_COLOR: u8 = 0x80;
const FLAG_SYNC_JRGB: u8 = 0x80;
const FLAGS_SYNC_JPIPE: u8 = 0x30;

pub struct MysticLight185;

impl Driver for MysticLight185 {
    fn probe(&self, node: &HidNode) -> Option<Probe> {
        if node.vendor != VENDOR_MSI {
            return None;
        }
        let dev = node.open().ok()?;
        let mut buf = [0u8; 200];
        buf[0] = REPORT_ID;
        // Some firmwares report one extra byte.
        let len = dev.get_feature(&mut buf).ok()?;
        (REPORT_LEN..=REPORT_LEN + 1).contains(&len).then(|| Probe {
            id: format!("msi-{:04x}", node.product),
            vendor: "MSI",
            name: "MSI Mystic Light".into(),
            kind: Kind::Motherboard,
            priority: 0,
        })
    }

    fn set_color(&self, node: &HidNode, color: Rgb) -> Result<()> {
        let dev = node.open()?;
        let mut old = [0u8; REPORT_LEN];
        old[0] = REPORT_ID;
        if dev.get_feature(&mut old)? < REPORT_LEN {
            return Err(Error::Protocol("unexpected report length".into()));
        }
        let mut new = old;
        let rgb = color.to_array();
        for &z in &ZONES {
            new[z] = EFFECT_STATIC;
            new[z + 1..z + 4].copy_from_slice(&rgb);
            new[z + 4] = (new[z + 4] & 0x03) | (BRIGHTNESS_MAX << 2);
            new[z + 5..z + 8].copy_from_slice(&rgb);
            new[z + 8] |= FLAG_CUSTOM_COLOR;
        }
        new[ZONE_ONBOARD + 4] &= !FLAG_SYNC_JRGB;
        new[ZONE_ONBOARD + 8] &= !FLAGS_SYNC_JPIPE;
        old[SAVE_TO_FLASH] = 0;
        new[SAVE_TO_FLASH] = 0;
        // Mystic Light sends the previous state first, then the new one.
        dev.set_feature(&old)?;
        dev.set_feature(&new)
    }
}
