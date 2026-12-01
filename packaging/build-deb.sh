#!/bin/sh
# Builds target/rgb-sync_<version>_<arch>.deb
set -eu
cd "$(dirname "$0")/.."

name=rgb-sync
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
arch=$(dpkg --print-architecture)
root=target/deb

cargo build --release

rm -rf "$root"
install -Dm755 target/release/$name                    "$root/usr/bin/$name"
install -Dm644 packaging/dev.rgbsync.RgbSync.desktop   "$root/usr/share/applications/dev.rgbsync.RgbSync.desktop"
install -Dm644 packaging/dev.rgbsync.RgbSync.svg       "$root/usr/share/icons/hicolor/scalable/apps/dev.rgbsync.RgbSync.svg"
install -Dm644 packaging/rgb-sync-autostart.desktop    "$root/etc/xdg/autostart/rgb-sync-autostart.desktop"
install -Dm644 packaging/70-rgb-sync.rules             "$root/usr/lib/udev/rules.d/70-rgb-sync.rules"
install -Dm644 packaging/rgb-sync-openrgb.service      "$root/usr/lib/systemd/user/rgb-sync-openrgb.service"

mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<EOF
Package: $name
Version: $version
Architecture: $arch
Maintainer: rgb-sync <noreply@localhost>
Depends: libgtk-4-1 (>= 4.12), libadwaita-1-0 (>= 1.6), libc6
Recommends: openrgb
Section: utils
Priority: optional
Description: One colour for all your RGB devices
 Sets a single static colour (or off) on all selected RGB devices, with
 per-device calibration. Built-in hidraw drivers for MSI Mystic Light,
 Logitech HID++ and Ajazz AK820 Max Plus; everything else via OpenRGB.
EOF
echo /etc/xdg/autostart/rgb-sync-autostart.desktop > "$root/DEBIAN/conffiles"

cat > "$root/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = configure ]; then
    udevadm control --reload-rules || true
    udevadm trigger --subsystem-match=hidraw --action=change || true
fi
EOF
cat > "$root/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
udevadm control --reload-rules 2>/dev/null || true
EOF
chmod 755 "$root/DEBIAN/postinst" "$root/DEBIAN/postrm"

dpkg-deb --build --root-owner-group "$root" "target/${name}_${version}_${arch}.deb"
