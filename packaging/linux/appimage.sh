#!/usr/bin/env bash
# Build dist/clipit-<version>-x86_64.AppImage from target/release/clipit.
# Downloads appimagetool (its own AppImage, run with APPIMAGE_EXTRACT_AND_RUN=1
# so no FUSE is required on CI).
set -euo pipefail
cd "$(dirname "$0")/../.."

case "$(uname -s)" in
  Linux) ;;
  *) echo "error: appimage.sh must run on Linux (uname=$(uname -s))" >&2; exit 1 ;;
esac

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
bin=target/release/clipit
[ -x "$bin" ] || { echo "error: $bin missing (cargo build --release first)" >&2; exit 1; }

stage="dist/AppDir"
rm -rf "$stage"
mkdir -p "$stage"
cp "$bin" "$stage/clipit"
chmod 755 "$stage/clipit"
cp packaging/linux/io.github.aasmanbashyal.clipit.desktop "$stage/io.github.aasmanbashyal.clipit.desktop"
cp packaging/icons/clipit-256.png "$stage/io.github.aasmanbashyal.clipit.png"
cp LICENSE "$stage/LICENSE"
cp THIRD_PARTY_NOTICES.md "$stage/"
cp NOTICE "$stage/NOTICE"
ln -sf io.github.aasmanbashyal.clipit.png "$stage/.DirIcon"
ln -sf clipit "$stage/AppRun"

tool="dist/.cache/appimagetool.AppImage"
if [ ! -x "$tool" ]; then
  mkdir -p dist/.cache
  curl -fsSL -o "$tool" \
    https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
  chmod +x "$tool"
fi

mkdir -p dist
export ARCH=x86_64
export APPIMAGE_EXTRACT_AND_RUN=1
"$tool" --no-appstream "$stage" "dist/clipit-$version-x86_64.AppImage"
echo "wrote dist/clipit-$version-x86_64.AppImage"
