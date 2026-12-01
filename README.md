# RGB Sync

One colour for all your RGB devices, or all of them off. A small GTK 4 / libadwaita app for Linux.

- Pick a colour and apply it to every selected device
- Per-device, per-colour calibration (RGB gain and saturation), so different devices actually look the same
- Built-in drivers apply in well under a second, with no daemon
- Anything else works through [OpenRGB](https://openrgb.org), if installed
- Settings are reapplied at login

## Devices

| Built-in driver | Devices |
|---|---|
| Razer Chroma | about 175 mice, keyboards, laptops, mouse mats and docks |
| Razer Kraken | Kraken V3, V3 X, V3 HyperSense, Kitty V2 Pro, Kitty Black Edition V2 |
| Logitech HID++ | wired G-series devices with feature 0x8070 |
| MSI Mystic Light | motherboards using the 185-byte protocol |
| Ajazz | AK820 Max Plus (USB and 2.4 GHz dongle) |

Everything else (Corsair, SteelSeries, ASUS Aura, HyperX, NZXT, RAM, GPUs and many more) goes
through OpenRGB. Enable *More devices via OpenRGB* in the app. This starts `openrgb --server` as a
systemd user service, bound to 127.0.0.1. Devices with a built-in driver are not listed twice.

The udev rule grants access to the lighting interfaces of the hardware above; interfaces that carry
keystrokes stay closed.

## Calibration

Expand a device in the list to adjust it. Calibrating against white works best. Until a device is
calibrated, a default profile for its vendor and type applies, e.g. a correction for addressable
LED strips and fans, which tend to look bluish-green. *Reset to default* returns to that profile.

## Build and install

```sh
sudo apt install cargo libgtk-4-dev libadwaita-1-dev
packaging/build-deb.sh
sudo apt install ./target/rgb-sync_*.deb
```

```
rgb-sync           open the window
rgb-sync --apply   apply the saved colour (runs at login)
rgb-sync --list    list detected devices
```

Settings are stored in `~/.config/rgb-sync/config.json`.

## Credits

Protocol details come from [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (MSI, Logitech,
Razer, SDK) and [ajazz-linux](https://github.com/prasoondev/ajazz-linux) (Ajazz). The LED strip
correction is FastLED's `TypicalLEDStrip`.

Licensed under GPL-2.0-or-later.
