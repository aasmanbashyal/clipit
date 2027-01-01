#!/usr/bin/env bash
# Build dist/clipit-<version>-amd64.deb from target/release/clipit.
set -euo pipefail
cd "$(dirname "$0")/../.."

case "$(uname -s)" in
  Linux) ;;
  *) echo "error: deb.sh must run on Linux (uname=$(uname -s))" >&2; exit 1 ;;
esac
[[ "$(dpkg --print-architecture)" == amd64 ]] || { echo "error: the DEB requires an amd64 build" >&2; exit 1; }

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
bin=target/release/clipit
[ -x "$bin" ] || { echo "error: $bin missing (cargo build --release first)" >&2; exit 1; }

# Debian's clipboard manager already owns the package and command 'clipit'.
pkg=clipit-capture
id=io.github.aasmanbashyal.clipit
work="dist/stage-deb"
stage="$work/debian/$pkg"
rm -rf "$work"
mkdir -p "$stage/DEBIAN" \
         "$stage/usr/bin" \
         "$stage/usr/share/applications" \
         "$stage/usr/share/metainfo" \
         "$stage/usr/share/doc/$pkg"

install -m755 "$bin" "$stage/usr/bin/$pkg"
sed "s/^Exec=clipit /Exec=$pkg /" "packaging/linux/$id.desktop" > "$stage/usr/share/applications/$id.desktop"
sed "s|<binary>clipit</binary>|<binary>$pkg</binary>|" "packaging/linux/$id.metainfo.xml" > "$stage/usr/share/metainfo/$id.metainfo.xml"
for s in 128 256 512; do
  install -Dm644 "packaging/icons/clipit-$s.png" "$stage/usr/share/icons/hicolor/${s}x${s}/apps/$id.png"
done
install -m644 LICENSE "$stage/usr/share/doc/$pkg/copyright"
install -m644 THIRD_PARTY_NOTICES.md NOTICE "$stage/usr/share/doc/$pkg/"

# Let dpkg derive the required libc and X11 versions from the release ELF.
printf 'Source: %s\n\nPackage: %s\nArchitecture: amd64\n' "$pkg" "$pkg" > "$work/debian/control"
deps=$(cd "$work" && dpkg-shlibdeps -O "debian/$pkg/usr/bin/$pkg" | sed -n 's/^shlibs:Depends=//p')
[[ "$deps" == *libc6* ]] || { echo "error: missing runtime dependencies" >&2; exit 1; }

cat > "$stage/DEBIAN/control" <<EOF
Package: $pkg
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Maintainer: Aasman Bashyal <noreply@github.com>
Homepage: https://github.com/aasmanbashyal/clipit
Depends: $deps
Recommends: ffmpeg, libpulse0, pulseaudio-utils, libpipewire-0.3-0t64 | libpipewire-0.3-0, libopus0, bzip2, curl
Suggests: tesseract-ocr
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Description: screen capture, annotation and recording
 Capture a region or window, add numbered steps and arrows, and
 copy or save the result. Record the screen to MP4 or GIF.
EOF

dpkg-deb -Zxz --build --root-owner-group "$stage" "dist/clipit-$version-amd64.deb"
echo "wrote dist/clipit-$version-amd64.deb"
