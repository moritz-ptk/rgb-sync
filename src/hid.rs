//! Minimal hidraw access.

use crate::error::{Error, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct HidNode {
    pub path: PathBuf,
    pub vendor: u16,
    pub product: u16,
    pub interface: Option<u8>,
    descriptor: Vec<u8>,
}

impl HidNode {
    pub fn open(&self) -> Result<Hidraw> {
        let file = OpenOptions::new().read(true).write(true).open(&self.path)?;
        Ok(Hidraw(file))
    }

    pub fn descriptor_contains(&self, bytes: &[u8]) -> bool {
        self.descriptor.windows(bytes.len()).any(|w| w == bytes)
    }
}

pub fn enumerate() -> Vec<HidNode> {
    let Ok(entries) = fs::read_dir("/sys/class/hidraw") else {
        return Vec::new();
    };
    let mut nodes: Vec<HidNode> = entries.flatten().filter_map(|e| read_node(&e.path())).collect();
    nodes.sort_by(|a, b| a.path.cmp(&b.path));
    nodes
}

fn read_node(sys: &Path) -> Option<HidNode> {
    let device = sys.join("device");
    let uevent = fs::read_to_string(device.join("uevent")).ok()?;
    // HID_ID=0003:0000046D:0000C08B
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut parts = id.split(':').skip(1).map(|p| u32::from_str_radix(p, 16).ok());
    let vendor = parts.next()?? as u16;
    let product = parts.next()?? as u16;
    Some(HidNode {
        path: Path::new("/dev").join(sys.file_name()?),
        vendor,
        product,
        interface: fs::canonicalize(&device).ok().and_then(|p| usb_interface(&p)),
        descriptor: fs::read(device.join("report_descriptor")).unwrap_or_default(),
    })
}

/// Extracts the interface number from a sysfs path such as `.../3-4.2/3-4.2:1.1/0003:046D:C08B.0003`.
fn usb_interface(path: &Path) -> Option<u8> {
    path.components().rev().find_map(|c| {
        let s = c.as_os_str().to_str()?;
        let (port, config) = s.rsplit_once(':')?;
        if !port.contains('-') {
            return None;
        }
        config.split_once('.')?.1.parse().ok()
    })
}

pub struct Hidraw(File);

/// `_IOC(_IOC_READ | _IOC_WRITE, 'H', nr, len)`
fn hid_ioctl(nr: u64, len: usize) -> libc::c_ulong {
    ((3 << 30) | ((len as u64) << 16) | ((b'H' as u64) << 8) | nr) as libc::c_ulong
}

const HIDIOCSFEATURE: u64 = 0x06;
const HIDIOCGFEATURE: u64 = 0x07;

impl Hidraw {
    pub fn write(&self, report: &[u8]) -> Result<()> {
        (&self.0).write_all(report)?;
        Ok(())
    }

    /// Reads one input report, failing with [`Error::Timeout`] after `deadline`.
    pub fn read(&self, buf: &mut [u8], deadline: Instant) -> Result<usize> {
        let timeout = deadline.saturating_duration_since(Instant::now()).as_millis();
        let mut pfd = libc::pollfd { fd: self.0.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ready = unsafe { libc::poll(&mut pfd, 1, timeout.min(i32::MAX as u128) as libc::c_int) };
        match ready {
            r if r < 0 => Err(io::Error::last_os_error().into()),
            0 => Err(Error::Timeout),
            _ => Ok((&self.0).read(buf)?),
        }
    }

    /// `buf[0]` must hold the report ID. Returns the report length.
    pub fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        let r = unsafe { libc::ioctl(self.0.as_raw_fd(), hid_ioctl(HIDIOCGFEATURE, buf.len()), buf.as_mut_ptr()) };
        if r < 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(r as usize)
    }

    /// `buf[0]` must hold the report ID.
    pub fn set_feature(&self, buf: &[u8]) -> Result<()> {
        let r = unsafe { libc::ioctl(self.0.as_raw_fd(), hid_ioctl(HIDIOCSFEATURE, buf.len()), buf.as_ptr()) };
        if r < 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_from_sysfs_path() {
        let p = Path::new("/sys/devices/pci0000:00/0000:00:08.1/usb3/3-4/3-4.2/3-4.2:1.1/0003:046D:C08B.0003");
        assert_eq!(usb_interface(p), Some(1));
        assert_eq!(usb_interface(Path::new("/sys/devices/virtual/misc/uhid/0003:1234:5678.0001")), None);
    }
}
