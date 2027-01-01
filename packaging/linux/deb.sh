#!/usr/bin/env bash
# Build dist/clipit-<version>-amd64.deb from target/release/clipit.
set -euo pipefail
cd "$(dirname "$0")/../.."

case "$(uname -s)" in
  Linux) ;;
  *) echo "error: deb.sh must run on Linux (uname=$(uname -s))" >&2; exit 1 ;;
esac

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
bin=target/release/clipit
[ -x "$bin" ] || { echo "error: $bin missing (cargo build --release first)" >&2; exit 1; }

stage="dist/stage-deb"
rm -rf "$stage"
mkdir -p "$stage/DEBIAN" \
         "$stage/usr/bin" \
         "$stage/usr/share/applications" \
         "$stage/usr/share/metainfo" \
         "$stage/usr/share/doc/clipit"

install -m755 "$bin" "$stage/usr/bin/clipit"
install -m644 packaging/linux/io.github.aasmanbashyal.clipit.desktop "$stage/usr/share/applications/io.github.aasmanbashyal.clipit.desktop"
install -m644 packaging/linux/io.github.aasmanbashyal.clipit.metainfo.xml "$stage/usr/share/metainfo/io.github.aasmanbashyal.clipit.metainfo.xml"
for s in 128 256 512; do
  install -Dm644 "packaging/icons/clipit-$s.png" "$stage/usr/share/icons/hicolor/${s}x${s}/apps/io.github.aasmanbashyal.clipit.png"
done
install -m644 LICENSE "$stage/usr/share/doc/clipit/copyright"
install -m644 THIRD_PARTY_NOTICES.md "$stage/usr/share/doc/clipit/THIRD_PARTY_NOTICES.md"
install -m644 NOTICE "$stage/usr/share/doc/clipit/NOTICE"

cat > "$stage/DEBIAN/control" <<EOF
Package: clipit
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Maintainer: Aasman Bashyal <noreply@github.com>
Depends: libx11-6, libxrandr2, libxext6, libxfixes3
Recommends: ffmpeg, libpulse0, pulseaudio-utils, libpipewire-0.3-0t64 | libpipewire-0.3-0, libopus0, bzip2, curl
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Description: screenshot tool with annotations and numbered rectangles
 Clipit captures the screen or a region. Add arrows, text, numbered
 rectangles or blur, then save to a chosen folder or copy the result
 to the clipboard. The tray app provides global hotkeys.
EOF

mkdir -p dist
dpkg-deb --build --root-owner-group "$stage" "dist/clipit-$version-amd64.deb"
echo "wrote dist/clipit-$version-amd64.deb"
