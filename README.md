# RGB Sync

One colour for all your RGB devices, or all of them off. A small GTK 4 / libadwaita app for Linux.

- Pick a colour, apply it to every selected device
- Per-device calibration (RGB gain and saturation), so different devices actually look the same
- Built-in hidraw drivers apply in well under 100 ms, with no daemon
- Any other device works through [OpenRGB](https://openrgb.org), if installed
- Settings are reapplied at login

## Devices

| Built-in driver | Devices |
|---|---|
| MSI Mystic Light | motherboards using the 185-byte protocol |
| Logitech HID++ | wired devices with feature 0x8070 (most G-series mice) |
| Ajazz | AK820 Max Plus (USB and 2.4 GHz dongle) |

Everything else goes through OpenRGB. Enable *More devices via OpenRGB* in the app. This starts
`openrgb --server` as a systemd user service, bound to 127.0.0.1.

The udev rule grants access to the hardware listed above. For other devices, install OpenRGB, which ships its own rules.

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

Protocol details come from [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (MSI, Logitech, SDK)
and [ajazz-linux](https://github.com/prasoondev/ajazz-linux) (Ajazz).

Licensed under GPL-2.0-or-later.
