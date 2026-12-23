#!/usr/bin/env bash
# Package the native executable. Pass a verified AppImage type 2 runtime as $1.
set -euo pipefail
runtime=$(realpath "${1:?Pass the path to the AppImage runtime-x86_64}")
[[ $(uname -m) == x86_64 && -s $runtime ]] || exit 1
cd "$(dirname "$0")/.."
cargo build --locked --release
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/Mardiq.AppDir"
install -Dm755 target/release/mardiq "$root/usr/bin/mardiq"
install -Dm644 packaging/mardiq.desktop "$root/usr/share/applications/mardiq.desktop"
install -Dm644 assets/icon.png "$root/usr/share/icons/hicolor/128x128/apps/mardiq.png"
install -Dm644 assets/DejaVu-LICENSE.txt "$root/usr/share/doc/mardiq/DejaVu-LICENSE.txt"
install -Dm644 assets/lucide/LICENSE "$root/usr/share/doc/mardiq/Lucide-LICENSE.txt"

# Keep the desktop entry, icons and executable identical in both packages.
ln -s usr/bin/mardiq "$root/AppRun"
ln -s usr/share/applications/mardiq.desktop "$root/mardiq.desktop"
ln -s usr/share/icons/hicolor/128x128/apps/mardiq.png "$root/mardiq.png"
ln -s mardiq.png "$root/.DirIcon"
mksquashfs "$root" "$work/app.sfs" -noappend -all-root -comp gzip -b 1M -no-progress
cat "$runtime" "$work/app.sfs" > "$work/Mardiq-x86_64.AppImage"
install -m755 "$work/Mardiq-x86_64.AppImage" dist/

mkdir -p "$work/deb/DEBIAN"
mv "$root/usr" "$work/deb/usr"
# Use the actual build's highest required glibc ABI, ignoring weak symbols.
glibc=$(LC_ALL=C readelf --version-info target/release/mardiq |
    sed -n 's/.*Name: GLIBC_\([0-9.]*\)  Flags: none.*/\1/p' | sort -V | tail -1)
cat > "$work/deb/DEBIAN/control" <<CONTROL
Package: mardiq
Version: $version
Section: editors
Priority: optional
Architecture: amd64
Maintainer: Mardiq <rihokirss@users.noreply.github.com>
Homepage: https://github.com/rihokirss/Mardiq
Installed-Size: $(du -sk "$work/deb/usr" | cut -f1)
Depends: libc6 (>= ${glibc:?}), libgcc-s1, libgl1, libegl1, libx11-6, libxcursor1, libxi6, libxrandr2, libxkbcommon-x11-0, libwayland-client0
Recommends: xdg-desktop-portal, xdg-utils
Description: Native Markdown reader and editor
 Edit formatted Markdown or source, preview diagrams and export PDF documents.
CONTROL
dpkg-deb --build --root-owner-group -Zxz -z6 "$work/deb" dist/mardiq_amd64.deb
