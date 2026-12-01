//! Device discovery and applying colours across all backends.

use crate::config::Config;
use crate::drivers::{Driver, DRIVERS};
use crate::error::{Error, Result};
use crate::hid::{self, HidNode};
use crate::openrgb;
use std::collections::HashMap;
use std::thread;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Motherboard,
    Memory,
    Gpu,
    Cooler,
    LedStrip,
    Keyboard,
    Mouse,
    Headset,
    Other,
}

impl Kind {
    fn from_openrgb(device_type: i32) -> Self {
        match device_type {
            0 => Kind::Motherboard,
            1 => Kind::Memory,
            2 => Kind::Gpu,
            3 => Kind::Cooler,
            4 => Kind::LedStrip,
            5 | 18 => Kind::Keyboard,
            6 => Kind::Mouse,
            8 | 9 => Kind::Headset,
            _ => Kind::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Motherboard => "Motherboard",
            Kind::Memory => "Memory",
            Kind::Gpu => "Graphics card",
            Kind::Cooler => "Cooler",
            Kind::LedStrip => "LED strip",
            Kind::Keyboard => "Keyboard",
            Kind::Mouse => "Mouse",
            Kind::Headset => "Headset",
            Kind::Other => "Device",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Kind::Keyboard => "input-keyboard-symbolic",
            Kind::Mouse => "input-mouse-symbolic",
            Kind::Headset => "audio-headphones-symbolic",
            Kind::Gpu => "video-display-symbolic",
            Kind::Motherboard | Kind::Memory | Kind::Cooler => "computer-symbolic",
            Kind::LedStrip | Kind::Other => "display-brightness-symbolic",
        }
    }
}

#[derive(Clone)]
pub enum Backend {
    Hid { driver: &'static dyn Driver, node: HidNode },
    OpenRgb { name: String, location: String },
}

#[derive(Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub kind: Kind,
    pub backend: Backend,
}

impl Device {
    pub fn source(&self) -> &'static str {
        match self.backend {
            Backend::Hid { .. } => "built-in",
            Backend::OpenRgb { .. } => "OpenRGB",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenRgbStatus {
    NotInstalled,
    Disabled,
    /// The service is enabled but the server isn't reachable yet.
    Starting,
    Ready,
}

pub struct Outcome {
    pub device: String,
    pub result: Result<()>,
}

pub fn discover_hid() -> Vec<Device> {
    let mut found: HashMap<String, (u8, Device)> = HashMap::new();
    for node in hid::enumerate() {
        for &driver in DRIVERS {
            let Some(probe) = driver.probe(&node) else { continue };
            if found.get(&probe.id).is_some_and(|(prio, _)| *prio >= probe.priority) {
                break;
            }
            let device = Device {
                id: probe.id.clone(),
                name: probe.name,
                vendor: probe.vendor.to_owned(),
                kind: probe.kind,
                backend: Backend::Hid { driver, node: node.clone() },
            };
            found.insert(probe.id, (probe.priority, device));
            break;
        }
    }
    let mut devices: Vec<Device> = found.into_values().map(|(_, d)| d).collect();
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    devices
}

pub fn openrgb_status() -> OpenRgbStatus {
    if !openrgb::is_installed() {
        OpenRgbStatus::NotInstalled
    } else if openrgb::service_enabled() {
        OpenRgbStatus::Starting
    } else {
        OpenRgbStatus::Disabled
    }
}

/// Lists OpenRGB devices, skipping those already handled by a built-in driver.
pub fn discover_openrgb(builtin: &[Device]) -> (Vec<Device>, OpenRgbStatus) {
    let controllers = openrgb::Client::connect(Duration::from_millis(300)).and_then(|mut c| c.controllers());
    let Ok(controllers) = controllers else {
        return (Vec::new(), openrgb_status());
    };
    let devices = controllers
        .into_iter()
        .filter(|c| !handled_by(builtin, &c.location))
        .map(|c| Device {
            id: format!("openrgb:{}@{}", c.name, c.location.lines().next().unwrap_or_default().trim()),
            name: c.name.clone(),
            vendor: c.vendor,
            kind: Kind::from_openrgb(c.device_type),
            backend: Backend::OpenRgb { name: c.name, location: c.location },
        })
        .collect();
    (devices, OpenRgbStatus::Ready)
}

/// OpenRGB locations look like `HID: /dev/hidraw3`.
fn handled_by(builtin: &[Device], location: &str) -> bool {
    builtin.iter().any(|d| {
        let Backend::Hid { node, .. } = &d.backend else { return false };
        let path = node.path.to_string_lossy();
        location.match_indices(path.as_ref()).any(|(i, m)| {
            !location[i + m.len()..].starts_with(|c: char| c.is_ascii_digit())
        })
    })
}

pub fn discover() -> (Vec<Device>, OpenRgbStatus) {
    let mut devices = discover_hid();
    let (more, status) = discover_openrgb(&devices);
    devices.extend(more);
    (devices, status)
}

/// Sends each device its configured colour. Built-in devices are handled in parallel.
pub fn apply(devices: &[Device], config: &Config) -> Vec<Outcome> {
    let (hid, openrgb): (Vec<_>, Vec<_>) =
        devices.iter().partition(|d| matches!(d.backend, Backend::Hid { .. }));
    // hidraw paths change when a device re-enumerates and may then belong to
    // another device, so resolve them again instead of trusting the scan.
    let current = if hid.is_empty() { Vec::new() } else { discover_hid() };
    thread::scope(|s| {
        let workers: Vec<_> = hid
            .into_iter()
            .map(|d| {
                let color = config.output_for(d);
                let fresh = current.iter().find(|c| c.id == d.id).map(|c| &c.backend);
                let worker = s.spawn(move || match fresh {
                    Some(Backend::Hid { driver, node }) => driver.set_color(node, color),
                    _ => Err(Error::Protocol("device disconnected".into())),
                });
                (d.name.clone(), worker)
            })
            .collect();
        let mut outcomes = if openrgb.is_empty() { Vec::new() } else { apply_openrgb(&openrgb, config) };
        for (device, worker) in workers {
            let result = worker.join().unwrap_or_else(|_| Err(Error::Protocol("driver panicked".into())));
            outcomes.push(Outcome { device, result });
        }
        outcomes
    })
}

fn apply_openrgb(devices: &[&Device], config: &Config) -> Vec<Outcome> {
    let session = openrgb::Client::connect(Duration::from_millis(500))
        .and_then(|mut client| client.controllers().map(|list| (client, list)));
    let (mut client, controllers) = match session {
        Ok(session) => session,
        Err(e) => {
            let msg = format!("OpenRGB not reachable: {e}");
            return devices
                .iter()
                .map(|d| Outcome { device: d.name.clone(), result: Err(Error::Protocol(msg.clone())) })
                .collect();
        }
    };
    devices
        .iter()
        .map(|d| {
            let Backend::OpenRgb { name, location } = &d.backend else { unreachable!() };
            let result = match controllers.iter().find(|c| &c.name == name && &c.location == location) {
                Some(c) => client.set_color(c, config.output_for(d)).map_err(Error::from),
                None => Err(Error::Protocol("no longer available".into())),
            };
            Outcome { device: d.name.clone(), result }
        })
        .collect()
}
