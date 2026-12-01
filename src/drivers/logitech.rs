//! Wired Logitech devices with HID++ 2.0 feature 0x8070 (Color LED Effects),
//! e.g. most G-series mice.

use super::{Driver, Probe};
use crate::color::Rgb;
use crate::device::Kind;
use crate::error::{Error, Result};
use crate::hid::{HidNode, Hidraw};
use std::time::{Duration, Instant};

const VENDOR_LOGITECH: u16 = 0x046d;
const REPORT_LONG: u8 = 0x11;
const DEVICE_INDEX_WIRED: u8 = 0xff;
const SOFTWARE_ID: u8 = 0x0a;
const TIMEOUT: Duration = Duration::from_millis(500);

const FEATURE_ROOT: u8 = 0x00;
const PAGE_DEVICE_NAME: u16 = 0x0005;
const PAGE_COLOR_LED_EFFECTS: u16 = 0x8070;

const EFFECT_STATIC: u16 = 0x0001;

struct HidPp {
    dev: Hidraw,
}

impl HidPp {
    /// Sends a long request and returns the 16 data bytes of the matching response.
    fn request(&self, feature: u8, function: u8, params: &[u8]) -> Result<[u8; 16]> {
        let mut req = [0u8; 20];
        req[..4].copy_from_slice(&[REPORT_LONG, DEVICE_INDEX_WIRED, feature, function << 4 | SOFTWARE_ID]);
        req[4..4 + params.len()].copy_from_slice(params);
        self.dev.write(&req)?;

        let deadline = Instant::now() + TIMEOUT;
        let mut buf = [0u8; 64];
        loop {
            let n = self.dev.read(&mut buf, deadline)?;
            if n < 7 {
                continue;
            }
            let is_error = buf[2] == 0xff && buf[3] == feature && buf[4] == req[3];
            if is_error {
                return Err(Error::Protocol(format!("HID++ error {:#04x}", buf[5])));
            }
            if buf[0] == REPORT_LONG && n >= 20 && buf[2] == feature && buf[3] == req[3] {
                return Ok(buf[4..20].try_into().unwrap());
            }
        }
    }

    fn feature_index(&self, page: u16) -> Result<Option<u8>> {
        let idx = self.request(FEATURE_ROOT, 0, &page.to_be_bytes())?[0];
        Ok((idx != 0).then_some(idx))
    }

    fn name_and_kind(&self) -> Option<(String, Kind)> {
        let idx = self.feature_index(PAGE_DEVICE_NAME).ok()??;
        let len = self.request(idx, 0, &[]).ok()?[0] as usize;
        let mut name = Vec::with_capacity(len);
        while name.len() < len {
            let chunk = self.request(idx, 1, &[name.len() as u8]).ok()?;
            name.extend(chunk.iter().take(len - name.len()));
        }
        let kind = match self.request(idx, 2, &[]).map(|r| r[0]) {
            Ok(0 | 2) => Kind::Keyboard,
            Ok(3..=5) => Kind::Mouse,
            Ok(8) => Kind::Headset,
            _ => Kind::Other,
        };
        let name = String::from_utf8_lossy(&name).trim_end_matches('\0').trim().to_owned();
        Some((name, kind))
    }
}

pub struct HidPpRgb;

impl Driver for HidPpRgb {
    fn probe(&self, node: &HidNode) -> Option<Probe> {
        // Only the interface that carries long HID++ reports.
        if node.vendor != VENDOR_LOGITECH || !node.descriptor_contains(&[0x85, REPORT_LONG]) {
            return None;
        }
        let hidpp = HidPp { dev: node.open().ok()? };
        hidpp.feature_index(PAGE_COLOR_LED_EFFECTS).ok()??;
        let (name, kind) = hidpp
            .name_and_kind()
            .unwrap_or_else(|| (format!("Logitech {:04x}", node.product), Kind::Other));
        let name = if name.starts_with("Logitech") { name } else { format!("Logitech {name}") };
        Some(Probe { id: format!("logitech-{:04x}", node.product), vendor: "Logitech", name, kind, priority: 0 })
    }

    fn set_color(&self, node: &HidNode, color: Rgb) -> Result<()> {
        let hidpp = HidPp { dev: node.open()? };
        let idx = hidpp
            .feature_index(PAGE_COLOR_LED_EFFECTS)?
            .ok_or_else(|| Error::Protocol("no RGB feature".into()))?;
        let zones = hidpp.request(idx, 0, &[])?[0];
        for zone in 0..zones {
            let effects = hidpp.request(idx, 1, &[zone])?[3];
            let mut static_effect = None;
            for effect in 0..effects {
                let info = hidpp.request(idx, 2, &[zone, effect])?;
                if u16::from_be_bytes([info[2], info[3]]) == EFFECT_STATIC {
                    static_effect = Some(effect);
                    break;
                }
            }
            let Some(effect) = static_effect else { continue };
            let mut params = [0u8; 16];
            params[0] = zone;
            params[1] = effect;
            params[2..5].copy_from_slice(&color.to_array());
            hidpp.request(idx, 3, &params)?;
        }
        Ok(())
    }
}
