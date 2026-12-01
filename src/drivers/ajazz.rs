//! Ajazz AK820 Max Plus, wired or via its 2.4 GHz dongle.
//! Protocol as documented by https://github.com/prasoondev/ajazz-linux.

use super::{Driver, Probe};
use crate::color::Rgb;
use crate::device::Kind;
use crate::error::Result;
use crate::hid::HidNode;
use std::thread::sleep;
use std::time::Duration;

const VENDOR: u16 = 0x1a2c;
const PRODUCT_WIRED: u16 = 0xa036;
const PRODUCT_DONGLE: u16 = 0x8fff;
const CONFIG_INTERFACE: u8 = 0;

const MAGIC: [u8; 4] = [0xaa, 0x55, 0xcc, 0x33];
const CMD_SET_LIGHT: u8 = 0x07;
const CMD_CUSTOM_PREPARE: u8 = 0x0b;
const CMD_CUSTOM_CHUNK: u8 = 0xf6; // 0xf6..=0xfb, stored on the keyboard
const MODE_CUSTOM: u8 = 24;
const CHUNK_LEN: usize = 54;
const LED_SLOTS: usize = 108;

/// LED slots that have a key.
const KEY_LEDS: [usize; 82] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27,
    28, 29, 31, 32, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60,
    61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91,
    92, 93, 94, 95, 97, 98, 99, 100, 101,
];

fn report(cmd: u8, payload: &[u8]) -> [u8; 65] {
    // Byte 0 is the report number; the device doesn't use report IDs.
    let mut r = [0u8; 65];
    r[1..5].copy_from_slice(&MAGIC);
    r[5] = cmd;
    r[6..6 + payload.len()].copy_from_slice(payload);
    r
}

pub struct Ak820MaxPlus;

impl Driver for Ak820MaxPlus {
    fn probe(&self, node: &HidNode) -> Option<Probe> {
        let wired = match (node.vendor, node.product) {
            (VENDOR, PRODUCT_WIRED) => true,
            (VENDOR, PRODUCT_DONGLE) => false,
            _ => return None,
        };
        (node.interface == Some(CONFIG_INTERFACE)).then(|| Probe {
            id: "ajazz-ak820-max-plus".into(),
            vendor: "Ajazz",
            name: "Ajazz AK820 Max Plus".into(),
            kind: Kind::Keyboard,
            priority: u8::from(wired),
        })
    }

    fn set_color(&self, node: &HidNode, color: Rgb) -> Result<()> {
        let dev = node.open()?;
        // mode, brightness - 1, speed - 1, direction, palette colour (unused in custom mode)
        dev.write(&report(CMD_SET_LIGHT, &[MODE_CUSTOM - 1, 4, 3, 0, 7]))?;
        sleep(Duration::from_millis(10));
        dev.write(&report(CMD_CUSTOM_PREPARE, &[]))?;
        sleep(Duration::from_millis(10));

        let mut leds = [0u8; LED_SLOTS * 3];
        for &i in &KEY_LEDS {
            leds[i * 3..i * 3 + 3].copy_from_slice(&color.to_array());
        }
        for (i, chunk) in leds.chunks(CHUNK_LEN).enumerate() {
            dev.write(&report(CMD_CUSTOM_CHUNK + i as u8, chunk))?;
            // The dongle drops packets that arrive too quickly.
            sleep(Duration::from_millis(5));
        }
        Ok(())
    }
}
