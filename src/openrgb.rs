//! Minimal client for the OpenRGB SDK (protocol version 1) on localhost,
//! plus control of the bundled systemd user service that runs the server.

use crate::color::Rgb;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::process::Command;
use std::time::Duration;

const PORT: u16 = 6742;
const PROTOCOL_VERSION: u32 = 1;
const SERVICE: &str = "rgb-sync-openrgb.service";

const REQUEST_CONTROLLER_COUNT: u32 = 0;
const REQUEST_CONTROLLER_DATA: u32 = 1;
const REQUEST_PROTOCOL_VERSION: u32 = 40;
const SET_CLIENT_NAME: u32 = 50;
const UPDATE_LEDS: u32 = 1050;
const UPDATE_MODE: u32 = 1101;

const COLOR_MODE_PER_LED: u32 = 1;
const COLOR_MODE_MODE_SPECIFIC: u32 = 2;

pub struct Mode {
    name: String,
    color_mode: u32,
    num_colors: u16,
    /// The serialized mode, sent back unchanged (apart from colours) to activate it.
    raw: Vec<u8>,
}

pub struct Controller {
    index: u32,
    pub device_type: i32,
    pub name: String,
    pub vendor: String,
    pub location: String,
    active_mode: i32,
    modes: Vec<Mode>,
    num_leds: u16,
}

pub struct Client {
    stream: TcpStream,
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

impl Client {
    pub fn connect(timeout: Duration) -> io::Result<Self> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        stream.set_nodelay(true)?;
        let mut client = Client { stream };
        // The server answers with min(client, server) version and uses that format.
        client.send(0, REQUEST_PROTOCOL_VERSION, &PROTOCOL_VERSION.to_le_bytes())?;
        client.receive(REQUEST_PROTOCOL_VERSION)?;
        client.send(0, SET_CLIENT_NAME, b"rgb-sync\0")?;
        Ok(client)
    }

    fn send(&mut self, device: u32, id: u32, data: &[u8]) -> io::Result<()> {
        let mut packet = Vec::with_capacity(16 + data.len());
        packet.extend_from_slice(b"ORGB");
        packet.extend_from_slice(&device.to_le_bytes());
        packet.extend_from_slice(&id.to_le_bytes());
        packet.extend_from_slice(&(data.len() as u32).to_le_bytes());
        packet.extend_from_slice(data);
        self.stream.write_all(&packet)
    }

    /// Reads packets until one with `id` arrives (skipping notifications).
    fn receive(&mut self, id: u32) -> io::Result<Vec<u8>> {
        loop {
            let mut header = [0u8; 16];
            self.stream.read_exact(&mut header)?;
            if &header[..4] != b"ORGB" {
                return Err(invalid("bad packet header"));
            }
            let packet_id = u32::from_le_bytes(header[8..12].try_into().unwrap());
            let len = u32::from_le_bytes(header[12..16].try_into().unwrap()) as usize;
            if len > 16 << 20 {
                return Err(invalid("packet too large"));
            }
            let mut data = vec![0u8; len];
            self.stream.read_exact(&mut data)?;
            if packet_id == id {
                return Ok(data);
            }
        }
    }

    pub fn controllers(&mut self) -> io::Result<Vec<Controller>> {
        self.send(0, REQUEST_CONTROLLER_COUNT, &[])?;
        let count = Reader::new(&self.receive(REQUEST_CONTROLLER_COUNT)?).u32()?;
        (0..count).map(|i| self.controller(i)).collect()
    }

    fn controller(&mut self, index: u32) -> io::Result<Controller> {
        self.send(index, REQUEST_CONTROLLER_DATA, &PROTOCOL_VERSION.to_le_bytes())?;
        let data = self.receive(REQUEST_CONTROLLER_DATA)?;
        let mut r = Reader::new(&data);
        r.skip(4)?; // data size
        let device_type = r.i32()?;
        let name = r.string()?;
        let vendor = r.string()?;
        for _ in 0..3 {
            r.string()?; // description, version, serial
        }
        let location = r.string()?;
        let num_modes = r.u16()?;
        let active_mode = r.i32()?;
        let modes = (0..num_modes).map(|_| r.mode()).collect::<io::Result<_>>()?;
        for _ in 0..r.u16()? {
            r.string()?; // zone name
            r.skip(16)?; // type, leds min/max/count
            let matrix_len = r.u16()?;
            r.skip(matrix_len.into())?;
        }
        let num_leds = r.u16()?;
        Ok(Controller { index, device_type, name, vendor, location, active_mode, modes, num_leds })
    }

    /// Switches the controller to its "Static" (or "Direct") mode and sets every LED to `color`.
    pub fn set_color(&mut self, c: &Controller, color: Rgb) -> io::Result<()> {
        let usable = |m: &Mode| {
            m.color_mode == COLOR_MODE_PER_LED || (m.color_mode == COLOR_MODE_MODE_SPECIFIC && m.num_colors > 0)
        };
        let find = |name: &str| c.modes.iter().position(|m| usable(m) && m.name.eq_ignore_ascii_case(name));
        let index = find("Static")
            .or_else(|| find("Direct"))
            .or_else(|| c.modes.iter().position(|m| m.color_mode == COLOR_MODE_PER_LED))
            .ok_or_else(|| invalid("device has no static colour mode"))?;
        let mode = &c.modes[index];
        let rgba = [color.r, color.g, color.b, 0];

        if mode.color_mode == COLOR_MODE_MODE_SPECIFIC || c.active_mode != index as i32 {
            let mut raw = mode.raw.clone();
            if mode.color_mode == COLOR_MODE_MODE_SPECIFIC {
                let colors = raw.len() - 4 * usize::from(mode.num_colors);
                raw[colors..].chunks_mut(4).for_each(|px| px.copy_from_slice(&rgba));
            }
            let mut payload = Vec::with_capacity(8 + raw.len());
            payload.extend_from_slice(&((8 + raw.len()) as u32).to_le_bytes());
            payload.extend_from_slice(&(index as i32).to_le_bytes());
            payload.extend_from_slice(&raw);
            self.send(c.index, UPDATE_MODE, &payload)?;
        }
        if mode.color_mode == COLOR_MODE_PER_LED && c.num_leds > 0 {
            let leds = usize::from(c.num_leds);
            let mut payload = Vec::with_capacity(6 + 4 * leds);
            payload.extend_from_slice(&((6 + 4 * leds) as u32).to_le_bytes());
            payload.extend_from_slice(&c.num_leds.to_le_bytes());
            (0..leds).for_each(|_| payload.extend_from_slice(&rgba));
            self.send(c.index, UPDATE_LEDS, &payload)?;
        }
        Ok(())
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let bytes = self.data.get(self.pos..self.pos + n).ok_or_else(|| invalid("truncated packet"))?;
        self.pos += n;
        Ok(bytes)
    }

    fn skip(&mut self, n: usize) -> io::Result<()> {
        self.take(n).map(drop)
    }

    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn i32(&mut self) -> io::Result<i32> {
        Ok(self.u32()? as i32)
    }

    fn string(&mut self) -> io::Result<String> {
        let len = self.u16()?.into();
        let bytes = self.take(len)?;
        Ok(String::from_utf8_lossy(bytes.strip_suffix(&[0]).unwrap_or(bytes)).into_owned())
    }

    fn mode(&mut self) -> io::Result<Mode> {
        let start = self.pos;
        let name = self.string()?;
        self.skip(32)?; // value, flags, speed min/max, colours min/max, speed, direction
        let color_mode = self.u32()?;
        let num_colors = self.u16()?;
        self.skip(4 * usize::from(num_colors))?;
        let raw = self.data[start..self.pos].to_vec();
        Ok(Mode { name, color_mode, num_colors, raw })
    }
}

pub fn is_installed() -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("openrgb").is_file()))
}

pub fn service_enabled() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-enabled", SERVICE])
        .output()
        .is_ok_and(|o| o.stdout.starts_with(b"enabled"))
}

pub fn set_service_enabled(enabled: bool) -> io::Result<()> {
    let action = if enabled { "enable" } else { "disable" };
    let out = Command::new("systemctl").args(["--user", action, "--now", SERVICE]).output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
    }
}
