#!/usr/bin/env bash
# Stage the linux release into a relocatable tarball:
#   dist/clipit-<version>-linux-x86_64.tar.gz
# containing the binary, a .desktop entry and an install hint.
set -euo pipefail
cd "$(dirname "$0")/../.."

case "$(uname -s)" in
  Linux) ;;
  *) echo "error: package.sh must run on Linux (uname=$(uname -s))" >&2; exit 1 ;;
esac

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
bin=target/release/clipit
[ -x "$bin" ] || { echo "error: $bin missing (cargo build --release first)" >&2; exit 1; }

stage="dist/stage-linux"
rm -rf "$stage"
mkdir -p "$stage"
cp "$bin" "$stage/clipit"
cp packaging/linux/io.github.aasmanbashyal.clipit.desktop "$stage/"
cp packaging/icons/clipit-256.png "$stage/io.github.aasmanbashyal.clipit.png"
cp LICENSE "$stage/LICENSE"
cp THIRD_PARTY_NOTICES.md "$stage/"
cp NOTICE "$stage/NOTICE"
cat > "$stage/INSTALL.txt" <<EOF
Clipit $version (linux x86_64, X11)

1. Move the binary onto your PATH:
       install -Dm755 clipit ~/.local/bin/clipit
2. Install the desktop entry (global hotkeys via your session autostart):
       install -Dm644 io.github.aasmanbashyal.clipit.desktop ~/.local/share/applications/io.github.aasmanbashyal.clipit.desktop
       install -Dm644 io.github.aasmanbashyal.clipit.png ~/.local/share/icons/hicolor/256x256/apps/io.github.aasmanbashyal.clipit.png
3. Start the daemon (registers the global hotkeys):
       clipit daemon

Requires libX11, libXrandr, libXext and libXfixes at runtime (present on every X11/Xorg desktop).
Recording MP4 uses ffmpeg, or else Cisco's OpenH264 (downloaded on first use) with libopus; sound needs PulseAudio or PipeWire (libpulse, pactl from pulseaudio-utils). GIF needs nothing more.
Wayland sessions are not supported yet; run under XWayland for capture only.
EOF

mkdir -p dist
tar -C "$stage" -czf "dist/clipit-$version-linux-x86_64.tar.gz" .
echo "wrote dist/clipit-$version-linux-x86_64.tar.gz"
