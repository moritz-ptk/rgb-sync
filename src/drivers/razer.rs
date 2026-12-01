//! Razer devices.
//!
//! [`Chroma`] covers mice, keyboards, laptops, mouse mats and docks that use the
//! 90-byte feature report protocol. [`KrakenV3`] covers the Kraken V3 headset family.
//! Protocol details and the device table come from OpenRGB's `RazerController`.

use super::{Driver, Probe};
use crate::color::Rgb;
use crate::device::Kind;
use crate::error::{Error, Result};
use crate::hid::{HidNode, Hidraw};
use std::thread::sleep;
use std::time::Duration;

const VENDOR_RAZER: u16 = 0x1532;

#[derive(Clone, Copy)]
enum Protocol {
    /// Older devices: one static colour for the whole device.
    Standard,
    /// Newer devices: effects addressed by LED id.
    Extended,
}
use Protocol::*;

struct Model {
    product: u16,
    name: &'static str,
    kind: Kind,
    protocol: Protocol,
    transaction_id: u8,
    led_id: u8,
}

const fn dev(product: u16, name: &'static str, kind: Kind, protocol: Protocol, transaction_id: u8, led_id: u8) -> Model {
    Model { product, name, kind, protocol, transaction_id, led_id }
}

use Kind::{Gpu, Headset, Keyboard, LedStrip, Mouse, Other};

#[rustfmt::skip]
static MODELS: &[Model] = &[
    dev(0x0044, "Mamba 2015 (Wired)",                                   Mouse,    Standard, 0x3f, 0x05),
    dev(0x0045, "Mamba (Wireless)",                                     Mouse,    Standard, 0x3f, 0x05),
    dev(0x0046, "Mamba Tournament Edition",                             Mouse,    Standard, 0x3f, 0x05),
    dev(0x004c, "Diamondback Chroma",                                   Mouse,    Standard, 0x3f, 0x05),
    dev(0x0050, "Naga Hex V2",                                          Mouse,    Standard, 0x3f, 0x05),
    dev(0x0053, "Naga Chroma",                                          Mouse,    Standard, 0x3f, 0x05),
    dev(0x0059, "Lancehead 2017 (Wired)",                               Mouse,    Extended, 0x3f, 0x05),
    dev(0x005a, "Lancehead 2017 (Wireless)",                            Mouse,    Extended, 0x3f, 0x05),
    dev(0x005c, "DeathAdder Elite",                                     Mouse,    Extended, 0x3f, 0x00),
    dev(0x0060, "Lancehead Tournament Edition",                         Mouse,    Extended, 0x3f, 0x05),
    dev(0x0064, "Basilisk",                                             Mouse,    Extended, 0x3f, 0x05),
    dev(0x0065, "Basilisk Essential",                                   Mouse,    Extended, 0x3f, 0x05),
    dev(0x0067, "Naga Trinity",                                         Mouse,    Extended, 0x3f, 0x05),
    dev(0x0069, "Mamba Hyperflux (Wired)",                              Mouse,    Extended, 0x3f, 0x00),
    dev(0x006a, "Abyssus Elite DVa Edition",                            Mouse,    Extended, 0x3f, 0x05),
    dev(0x006b, "Abyssus Essential",                                    Mouse,    Extended, 0x3f, 0x05),
    dev(0x006c, "Mamba Elite",                                          Mouse,    Extended, 0x1f, 0x00),
    dev(0x006e, "DeathAdder Essential",                                 Mouse,    Extended, 0x3f, 0x05),
    dev(0x006f, "Lancehead 2019 (Wireless)",                            Mouse,    Extended, 0x3f, 0x05),
    dev(0x0070, "Lancehead 2019 (Wired)",                               Mouse,    Extended, 0x3f, 0x05),
    dev(0x0071, "DeathAdder Essential (White Edition)",                 Mouse,    Extended, 0x3f, 0x05),
    dev(0x0072, "Mamba 2018 (Wireless)",                                Mouse,    Extended, 0x3f, 0x05),
    dev(0x0073, "Mamba 2018 (Wired)",                                   Mouse,    Extended, 0x3f, 0x05),
    dev(0x0078, "Viper",                                                Mouse,    Extended, 0x3f, 0x04),
    dev(0x007a, "Viper Ultimate (Wired)",                               Mouse,    Extended, 0x3f, 0x05),
    dev(0x007b, "Viper Ultimate (Wireless)",                            Mouse,    Extended, 0x3f, 0x05),
    dev(0x007c, "DeathAdder V2 (Wired)",                                Mouse,    Extended, 0x3f, 0x05),
    dev(0x007d, "DeathAdder V2 (Wireless)",                             Mouse,    Extended, 0x3f, 0x05),
    dev(0x007e, "Mouse Dock Chroma",                                    Other,    Extended, 0x3f, 0x05),
    dev(0x0084, "DeathAdder V2",                                        Mouse,    Extended, 0x1f, 0x00),
    dev(0x0085, "Basilisk V2",                                          Mouse,    Extended, 0x3f, 0x05),
    dev(0x0086, "Basilisk Ultimate",                                    Mouse,    Extended, 0x1f, 0x00),
    dev(0x0088, "Basilisk Ultimate (Wireless)",                         Mouse,    Extended, 0x1f, 0x00),
    dev(0x008a, "Viper Mini",                                           Mouse,    Extended, 0x3f, 0x04),
    dev(0x008c, "DeathAdder V2 Mini",                                   Mouse,    Extended, 0x1f, 0x00),
    dev(0x008d, "Naga Left Handed",                                     Mouse,    Extended, 0x1f, 0x00),
    dev(0x008f, "Naga Pro (Wired)",                                     Mouse,    Extended, 0x1f, 0x05),
    dev(0x0090, "Naga Pro (Wireless)",                                  Mouse,    Extended, 0x1f, 0x05),
    dev(0x0091, "Viper 8kHz",                                           Mouse,    Extended, 0x1f, 0x05),
    dev(0x0093, "Naga Classic",                                         Mouse,    Extended, 0x1f, 0x00),
    dev(0x0098, "DeathAdder Essential V2",                              Mouse,    Extended, 0x1f, 0x00),
    dev(0x0099, "Basilisk V3",                                          Mouse,    Extended, 0x1f, 0x00),
    dev(0x00a3, "Cobra",                                                Mouse,    Extended, 0x1f, 0x05),
    dev(0x00a4, "Mouse Dock Pro",                                       Other,    Extended, 0xff, 0x00),
    dev(0x00a7, "Naga Pro V2 (Wired)",                                  Mouse,    Extended, 0x1f, 0x00),
    dev(0x00a8, "Naga Pro V2 (Wireless)",                               Mouse,    Extended, 0x1f, 0x00),
    dev(0x00aa, "Basilisk V3 Pro (Wired)",                              Mouse,    Extended, 0x1f, 0x00),
    dev(0x00ab, "Basilisk V3 Pro (Wireless)",                           Mouse,    Extended, 0x1f, 0x00),
    dev(0x00af, "Cobra Pro (Wired)",                                    Mouse,    Extended, 0x1f, 0x00),
    dev(0x00b0, "Cobra Pro (Wireless)",                                 Mouse,    Extended, 0x1f, 0x00),
    dev(0x00b9, "Basilisk V3 X HyperSpeed",                             Mouse,    Extended, 0x1f, 0x00),
    dev(0x00cb, "Basilisk V3 35K",                                      Mouse,    Extended, 0x1f, 0x00),
    dev(0x00cc, "Basilisk V3 Pro 35K (Wired)",                          Mouse,    Extended, 0x1f, 0x00),
    dev(0x00cd, "Basilisk V3 Pro 35K (Wireless)",                       Mouse,    Extended, 0x1f, 0x00),
    dev(0x00d6, "Basilisk V3 Pro 35K Phantom Green Edition (Wired)",    Mouse,    Extended, 0x1f, 0x00),
    dev(0x00d7, "Basilisk V3 Pro 35K Phantom Green Edition (Wireless)", Mouse,    Extended, 0x1f, 0x00),
    dev(0x00e2, "Basilisk V4 Pro (Wired)",                              Mouse,    Extended, 0x1f, 0x00),
    dev(0x00e3, "Basilisk V4 Pro (Wireless)",                           Mouse,    Extended, 0x1f, 0x00),
    dev(0x00e7, "Naga Pro V3 (Wired)",                                  Mouse,    Extended, 0x1f, 0x00),
    dev(0x00e8, "Naga Pro V3 (Wireless)",                               Mouse,    Extended, 0x1f, 0x00),
    dev(0x00f1, "Mouse Dock V2 Pro",                                    Other,    Extended, 0xff, 0x00),
    dev(0x0203, "BlackWidow Chroma",                                    Keyboard, Standard, 0x3f, 0x05),
    dev(0x0204, "DeathStalker Chroma",                                  Keyboard, Standard, 0x3f, 0x05),
    dev(0x0205, "Blade Stealth (2016)",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x0209, "BlackWidow Chroma Tournament Edition",                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x020f, "Blade (2016)",                                         Keyboard, Standard, 0x3f, 0x05),
    dev(0x0210, "Blade Pro (2016)",                                     Keyboard, Standard, 0x3f, 0x05),
    dev(0x0211, "Blackwidow Chroma Overwatch",                          Keyboard, Standard, 0x3f, 0x05),
    dev(0x0215, "Core",                                                 Gpu,      Standard, 0x3f, 0x05),
    dev(0x0216, "BlackWidow X Chroma",                                  Keyboard, Standard, 0x3f, 0x05),
    dev(0x021a, "BlackWidow X Chroma Tournament Edition",               Keyboard, Standard, 0x3f, 0x05),
    dev(0x021e, "Ornata Chroma",                                        Keyboard, Extended, 0x3f, 0x05),
    dev(0x0220, "Blade Stealth (Late 2016)",                            Keyboard, Standard, 0x3f, 0x05),
    dev(0x0221, "BlackWidow Chroma V2",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x0224, "Blade (Late 2016)",                                    Keyboard, Standard, 0x3f, 0x05),
    dev(0x0225, "Blade Pro (2017)",                                     Keyboard, Standard, 0x3f, 0x05),
    dev(0x0226, "Huntsman Elite",                                       Keyboard, Extended, 0x3f, 0x05),
    dev(0x0227, "Huntsman",                                             Keyboard, Extended, 0x3f, 0x05),
    dev(0x0228, "BlackWidow Elite",                                     Keyboard, Extended, 0x1f, 0x05),
    dev(0x022a, "Cynosa Chroma",                                        Keyboard, Extended, 0x3f, 0x05),
    dev(0x022b, "Tartarus V2",                                          Keyboard, Extended, 0x1f, 0x00),
    dev(0x022d, "Blade Stealth (2017)",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x022f, "Blade Pro (2017 FullHD)",                              Keyboard, Standard, 0x3f, 0x05),
    dev(0x0232, "Blade Stealth (Late 2017)",                            Keyboard, Standard, 0x3f, 0x05),
    dev(0x0233, "Blade 15 (2018 Advanced)",                             Keyboard, Standard, 0x3f, 0x05),
    dev(0x0234, "Blade Pro (2019)",                                     Keyboard, Standard, 0x3f, 0x05),
    dev(0x0239, "Blade Stealth (2019)",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x023a, "Blade 15 (2019 Advanced)",                             Keyboard, Standard, 0x3f, 0x05),
    dev(0x023b, "Blade 15 (2018 Base)",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x023f, "Cynosa Lite",                                          Keyboard, Extended, 0x3f, 0x05),
    dev(0x0240, "Blade 15 (2018 Mercury)",                              Keyboard, Standard, 0x3f, 0x05),
    dev(0x0241, "BlackWidow 2019",                                      Keyboard, Extended, 0x1f, 0x05),
    dev(0x0243, "Huntsman Tournament Edition",                          Keyboard, Extended, 0x3f, 0x05),
    dev(0x0244, "Tartarus Pro",                                         Keyboard, Extended, 0x1f, 0x00),
    dev(0x0245, "Blade 15 (2019 Mercury)",                              Keyboard, Standard, 0x3f, 0x05),
    dev(0x0246, "Blade 15 (2019 Base)",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x024a, "Blade Stealth (Late 2019)",                            Keyboard, Standard, 0x3f, 0x05),
    dev(0x024c, "Blade Pro (Late 2019)",                                Keyboard, Standard, 0x3f, 0x05),
    dev(0x024d, "Blade 15 (2019 Studio)",                               Keyboard, Standard, 0x3f, 0x05),
    dev(0x024e, "Blackwidow V3",                                        Keyboard, Extended, 0x3f, 0x05),
    dev(0x0252, "Blade Stealth (2020)",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x0253, "Blade 15 (2020 Advanced)",                             Keyboard, Standard, 0x3f, 0x05),
    dev(0x0255, "Blade 15 (2020 Base)",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x0256, "Blade Pro 17 (2020)",                                  Keyboard, Standard, 0x3f, 0x05),
    dev(0x0257, "Huntsman Mini",                                        Keyboard, Extended, 0x3f, 0x05),
    dev(0x0258, "BlackWidow V3 Mini (Wired)",                           Keyboard, Extended, 0x1f, 0x05),
    dev(0x0259, "Blade Stealth (Late 2020)",                            Keyboard, Standard, 0x3f, 0x05),
    dev(0x025a, "BlackWidow V3 Pro (Wired)",                            Keyboard, Extended, 0x3f, 0x05),
    dev(0x025c, "BlackWidow V3 Pro (Wireless)",                         Keyboard, Extended, 0x3f, 0x05),
    dev(0x025d, "Ornata Chroma V2",                                     Keyboard, Extended, 0x1f, 0x05),
    dev(0x025e, "Cynosa v2",                                            Keyboard, Extended, 0x1f, 0x05),
    dev(0x0266, "Huntsman V2 Analog",                                   Keyboard, Extended, 0x3f, 0x05),
    dev(0x0268, "Blade (Late 2020)",                                    Keyboard, Standard, 0x3f, 0x05),
    dev(0x026a, "Book 13 (2020)",                                       Keyboard, Standard, 0x3f, 0x05),
    dev(0x026b, "Huntsman V2 TKL",                                      Keyboard, Extended, 0x3f, 0x05),
    dev(0x026c, "Huntsman V2",                                          Keyboard, Extended, 0x3f, 0x05),
    dev(0x026d, "Blade 15 (2021 Advanced)",                             Keyboard, Standard, 0x3f, 0x05),
    dev(0x026f, "Blade 15 (2021 Base)",                                 Keyboard, Standard, 0x3f, 0x05),
    dev(0x0270, "Blade 14 (2021)",                                      Keyboard, Standard, 0x3f, 0x05),
    dev(0x0271, "BlackWidow V3 Mini (Wireless)",                        Keyboard, Extended, 0x9f, 0x05),
    dev(0x0276, "Blade 15 (Late 2021 Advanced)",                        Keyboard, Standard, 0x3f, 0x05),
    dev(0x0279, "Blade Pro 17 (2021)",                                  Keyboard, Standard, 0x3f, 0x05),
    dev(0x027a, "Blade 15 (2021 Base)",                                 Keyboard, Standard, 0x1f, 0x05),
    dev(0x0282, "Huntsman Mini Analog",                                 Keyboard, Extended, 0x1f, 0x05),
    dev(0x0287, "Blackwidow V4",                                        Keyboard, Extended, 0x1f, 0x05),
    dev(0x028a, "Blade 15 (2022)",                                      Keyboard, Standard, 0x1f, 0x00),
    dev(0x028c, "Blade 14 (2022)",                                      Keyboard, Standard, 0x1f, 0x00),
    dev(0x028d, "Blackwidow V4 Pro",                                    Keyboard, Extended, 0x1f, 0x05),
    dev(0x028f, "Ornata V3",                                            Keyboard, Extended, 0x1f, 0x05),
    dev(0x0290, "DeathStalker V2 Pro (Wireless)",                       Keyboard, Extended, 0x9f, 0x00),
    dev(0x0292, "DeathStalker V2 Pro (Wired)",                          Keyboard, Extended, 0x9f, 0x00),
    dev(0x0293, "Blackwidow V4 X",                                      Keyboard, Extended, 0x1f, 0x05),
    dev(0x0294, "Ornata V3 X",                                          Keyboard, Extended, 0x1f, 0x05),
    dev(0x0295, "Deathstalker V2",                                      Keyboard, Extended, 0x1f, 0x05),
    dev(0x0296, "DeathStalker V2 Pro TKL (Wireless)",                   Keyboard, Extended, 0x9f, 0x00),
    dev(0x0298, "DeathStalker V2 Pro TKL (Wired)",                      Keyboard, Extended, 0x1f, 0x00),
    dev(0x029d, "Blade 14 (2023)",                                      Keyboard, Standard, 0x1f, 0x00),
    dev(0x02a1, "Ornata V3 rev2",                                       Keyboard, Extended, 0x1f, 0x05),
    dev(0x02a2, "Ornata V3 X Rev2",                                     Keyboard, Extended, 0x1f, 0x05),
    dev(0x02a3, "Ornata V3 TKL",                                        Keyboard, Extended, 0x1f, 0x05),
    dev(0x02a5, "Blackwidow V4 75% (Wired)",                            Keyboard, Extended, 0x1f, 0x05),
    dev(0x02a6, "Huntsman V3 Pro",                                      Keyboard, Extended, 0x3f, 0x05),
    dev(0x02a7, "Huntsman V3 Pro TKL White",                            Keyboard, Extended, 0x3f, 0x05),
    dev(0x02b3, "Blackwidow V4 Pro 75% (Wired)",                        Keyboard, Extended, 0x1f, 0x05),
    dev(0x02b4, "Blackwidow V4 Pro 75% (Wireless)",                     Keyboard, Extended, 0x1f, 0x05),
    dev(0x02d2, "Blackwidow V4 Low Profile TKL (Wireless)",             Keyboard, Extended, 0x9f, 0x05),
    dev(0x02d4, "Blackwidow V4 Low Profile TKL (Wired)",                Keyboard, Extended, 0x1f, 0x05),
    dev(0x02d5, "Blackwidow V4 TKL (Wireless)",                         Keyboard, Extended, 0x9f, 0x05),
    dev(0x02d7, "Blackwidow V4 TKL (Wired)",                            Keyboard, Extended, 0x1f, 0x05),
    dev(0x02e4, "Huntsman V3 HE Magnetic Mini",                         Keyboard, Extended, 0x3f, 0x05),
    dev(0x0517, "Nommo Chroma",                                         Other,    Extended, 0x3f, 0x05),
    dev(0x0518, "Nommo Pro",                                            Other,    Extended, 0x3f, 0x05),
    dev(0x0a24, "BlackWidow V3 TKL",                                    Keyboard, Extended, 0x3f, 0x05),
    dev(0x0c00, "Firefly",                                              Other,    Standard, 0x3f, 0x05),
    dev(0x0c01, "Goliathus",                                            Other,    Extended, 0x3f, 0x00),
    dev(0x0c02, "Goliathus Extended",                                   Other,    Extended, 0x3f, 0x00),
    dev(0x0c04, "Firefly V2",                                           Other,    Extended, 0x3f, 0x00),
    dev(0x0c05, "Strider Chroma",                                       Other,    Extended, 0x3f, 0x00),
    dev(0x0c06, "Goliathus Chroma 3XL",                                 Other,    Extended, 0x1f, 0x00),
    dev(0x0c08, "Firefly V2 Pro",                                       Other,    Extended, 0x1f, 0x00),
    dev(0x0f03, "Tiamat 7.1 V2",                                        Headset,  Extended, 0x3f, 0x05),
    dev(0x0f08, "Base Station Chroma",                                  Headset,  Extended, 0x3f, 0x00),
    dev(0x0f09, "Chroma HDK",                                           LedStrip, Extended, 0x3f, 0x00),
    dev(0x0f0d, "Laptop Stand Chroma",                                  LedStrip, Extended, 0x1f, 0x00),
    dev(0x0f0e, "Chroma PC Case Lighting Kit",                          LedStrip, Extended, 0x3f, 0x05),
    dev(0x0f13, "Lian Li O11 Dynamic - Razer Edition",                  LedStrip, Extended, 0x1f, 0x00),
    dev(0x0f19, "Kraken Kitty Edition",                                 Headset,  Extended, 0x1f, 0x05),
    dev(0x0f1a, "Core X",                                               Gpu,      Extended, 0x3f, 0x00),
    dev(0x0f1b, "Seiren Emote",                                         Other,    Extended, 0x3f, 0x05),
    dev(0x0f1d, "Mouse Bungee V3 Chroma",                               Mouse,    Extended, 0x1f, 0x00),
    dev(0x0f1f, "Chroma Addressable RGB Controller",                    LedStrip, Extended, 0x3f, 0x05),
    dev(0x0f20, "Base Station V2 Chroma",                               Headset,  Extended, 0x1f, 0x00),
    dev(0x0f21, "Thunderbolt 4 Dock Chroma",                            Other,    Extended, 0x3f, 0x05),
    dev(0x0f2b, "Laptop Stand Chroma V2",                               LedStrip, Extended, 0x1f, 0x00),
    dev(0x0f52, "Thunderbolt 5 Dock Chroma",                            Other,    Extended, 0x3f, 0x05),
];

const REPORT_LEN: usize = 91;
const STATUS_BUSY: u8 = 0x01;
const STATUS_SUCCESS: u8 = 0x02;
const STATUS_NOT_SUPPORTED: u8 = 0x05;
const NO_STORE: u8 = 0x00;
const EFFECT_STATIC: u8 = 0x01;
const BRIGHTNESS_MAX: u8 = 0xff;

struct Command {
    class: u8,
    id: u8,
    args: Vec<u8>,
}

impl Command {
    fn new(class: u8, id: u8, args: &[u8]) -> Self {
        Command { class, id, args: args.to_vec() }
    }
}

struct Session {
    dev: Hidraw,
    transaction_id: u8,
}

impl Session {
    /// Sends a command and waits for the device to report a result.
    fn query(&self, cmd: &Command) -> Result<[u8; REPORT_LEN]> {
        // [report id, status, transaction id, remaining packets (2), protocol, size, class, id, args.., crc, 0]
        let mut req = [0u8; REPORT_LEN];
        req[2] = self.transaction_id;
        req[6] = cmd.args.len() as u8;
        req[7] = cmd.class;
        req[8] = cmd.id;
        req[9..9 + cmd.args.len()].copy_from_slice(&cmd.args);
        req[89] = req[3..89].iter().fold(0, |crc, b| crc ^ b);
        self.dev.set_feature(&req)?;

        for _ in 0..25 {
            sleep(Duration::from_millis(2));
            let mut res = [0u8; REPORT_LEN];
            self.dev.get_feature(&mut res)?;
            let matches = res[2] == req[2] && res[7] == req[7] && res[8] == req[8];
            if !matches || res[1] <= STATUS_BUSY {
                continue;
            }
            return match res[1] {
                STATUS_SUCCESS => Ok(res),
                STATUS_NOT_SUPPORTED => Err(Error::Protocol("command not supported".into())),
                status => Err(Error::Protocol(format!("device returned status {status:#04x}"))),
            };
        }
        Err(Error::Timeout)
    }
}

fn model(node: &HidNode) -> Option<&'static Model> {
    if node.vendor != VENDOR_RAZER {
        return None;
    }
    MODELS.iter().find(|m| m.product == node.product)
}

pub struct Chroma;

impl Driver for Chroma {
    fn probe(&self, node: &HidNode) -> Option<Probe> {
        let model = model(node)?;
        // Only the control interface answers feature reports; asking for the firmware version finds it.
        let session = Session { dev: node.open().ok()?, transaction_id: model.transaction_id };
        session.query(&Command::new(0x00, 0x81, &[0, 0])).ok()?;
        Some(Probe {
            id: format!("razer-{:04x}", node.product),
            vendor: "Razer",
            name: format!("Razer {}", model.name),
            kind: model.kind,
            priority: 0,
        })
    }

    fn set_color(&self, node: &HidNode, color: Rgb) -> Result<()> {
        let model = model(node).ok_or_else(|| Error::Protocol("unknown model".into()))?;
        let session = Session { dev: node.open()?, transaction_id: model.transaction_id };
        let [r, g, b] = color.to_array();
        let led = model.led_id;
        let (brightness, effect) = match model.protocol {
            Standard => (
                Command::new(0x03, 0x03, &[NO_STORE, led, BRIGHTNESS_MAX]),
                Command::new(0x03, 0x0a, &[0x06, r, g, b]),
            ),
            Extended => (
                Command::new(0x0f, 0x04, &[NO_STORE, led, BRIGHTNESS_MAX]),
                Command::new(0x0f, 0x02, &[NO_STORE, led, EFFECT_STATIC, 0, 0, 1, r, g, b]),
            ),
        };
        // Not every device has adjustable brightness.
        let _ = session.query(&brightness);
        session.query(&effect).map(drop)
    }
}

const KRAKEN_V3: [(u16, &str); 5] = [
    (0x0533, "Kraken V3 HyperSense"),
    (0x0537, "Kraken V3 X"),
    (0x0549, "Kraken V3"),
    (0x0554, "Kraken Kitty V2 Pro"),
    (0x0560, "Kraken Kitty Black Edition V2"),
];
const KRAKEN_REPORT_ID: u8 = 0x40;
const KRAKEN_SET_MODE: u8 = 0x01;
const KRAKEN_SET_BRIGHTNESS: u8 = 0x02;
const KRAKEN_SET_COLOR: u8 = 0x03;
const KRAKEN_MODE_DIRECT: u8 = 0x08;
const KRAKEN_MAX_LEDS: usize = 4;

fn kraken_report(command: u8, args: &[u8]) -> [u8; 15] {
    let mut r = [0u8; 15];
    r[0] = KRAKEN_REPORT_ID;
    r[1] = command;
    r[2..2 + args.len()].copy_from_slice(args);
    r
}

pub struct KrakenV3;

impl Driver for KrakenV3 {
    fn probe(&self, node: &HidNode) -> Option<Probe> {
        if node.vendor != VENDOR_RAZER || !node.descriptor_contains(&[0x85, KRAKEN_REPORT_ID]) {
            return None;
        }
        let (_, name) = KRAKEN_V3.iter().find(|(product, _)| *product == node.product)?;
        Some(Probe {
            id: format!("razer-{:04x}", node.product),
            vendor: "Razer",
            name: format!("Razer {name}"),
            kind: Kind::Headset,
            priority: 0,
        })
    }

    fn set_color(&self, node: &HidNode, color: Rgb) -> Result<()> {
        let dev = node.open()?;
        let mut leds = [0u8; 1 + 3 * KRAKEN_MAX_LEDS];
        for led in leds[1..].chunks_mut(3) {
            led.copy_from_slice(&color.to_array());
        }
        dev.write(&kraken_report(KRAKEN_SET_MODE, &[0, 0x0f, KRAKEN_MODE_DIRECT]))?;
        dev.write(&kraken_report(KRAKEN_SET_BRIGHTNESS, &[0, 0, BRIGHTNESS_MAX]))?;
        dev.write(&kraken_report(KRAKEN_SET_COLOR, &leds))
    }
}
