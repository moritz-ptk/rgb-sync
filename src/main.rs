mod app;
mod color;
mod config;
mod device;
mod drivers;
mod error;
mod hid;
mod openrgb;
mod profiles;

use config::Config;
use device::{Device, OpenRgbStatus, Outcome};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::Duration;

const USAGE: &str = "\
Usage: rgb-sync [--apply | --list]

  (no option)  open the window
  --apply      apply the saved colour to all enabled devices
  --list       list detected devices
";

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        None => app::run(),
        Some("--apply") => apply(),
        Some("--list") => list(),
        Some("-h" | "--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(arg) => {
            eprint!("rgb-sync: unknown option '{arg}'\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn list() -> ExitCode {
    let config = Config::load();
    let (devices, status) = device::discover();
    for d in &devices {
        let mark = if config.is_enabled(&d.id) { 'x' } else { ' ' };
        println!("[{mark}] {:<36} {:<13} {:<8} {}", d.name, d.kind.label(), d.source(), d.id);
    }
    println!("\nOpenRGB: {status:?}");
    ExitCode::SUCCESS
}

fn enabled(devices: Vec<Device>, config: &Config) -> Vec<Device> {
    devices.into_iter().filter(|d| config.is_enabled(&d.id)).collect()
}

fn report(outcomes: &[Outcome]) -> bool {
    for o in outcomes {
        match &o.result {
            Ok(()) => println!("ok      {}", o.device),
            Err(e) => println!("failed  {}: {e}", o.device),
        }
    }
    outcomes.iter().all(|o| o.result.is_ok())
}

/// Used at login, when devices and the OpenRGB server may still be starting up.
fn apply() -> ExitCode {
    let config = Config::load();

    let mut builtin = device::discover_hid();
    let mut outcomes = device::apply(&enabled(builtin.clone(), &config), &config);
    for _ in 0..3 {
        if outcomes.iter().all(|o| o.result.is_ok()) {
            break;
        }
        sleep(Duration::from_secs(2));
        builtin = device::discover_hid();
        outcomes = device::apply(&enabled(builtin.clone(), &config), &config);
    }
    let mut ok = report(&outcomes);

    // Wait until the OpenRGB server is up and its device count has settled.
    let wait = device::openrgb_status() == OpenRgbStatus::Starting;
    let mut previous = None;
    for _ in 0..30 {
        let (devices, status) = device::discover_openrgb(&builtin);
        if status == OpenRgbStatus::Ready && previous == Some(devices.len()) {
            ok &= report(&device::apply(&enabled(devices, &config), &config));
            break;
        }
        if status != OpenRgbStatus::Ready && !wait {
            break;
        }
        previous = (status == OpenRgbStatus::Ready).then_some(devices.len());
        sleep(Duration::from_secs(2));
    }

    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
