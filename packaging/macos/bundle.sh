#!/usr/bin/env bash
# Build a universal Clipit.app or use --personal for this Mac.
# Signing defaults to ad hoc. Set MACOS_SIGN_IDENTITY for a local identity.
set -euo pipefail
cd "$(dirname "$0")/../.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
build="${BUILD_NUMBER:-$version}"

app="dist/Clipit.app"
identifier=io.github.aasmanbashyal.clipit
target="${CARGO_TARGET_DIR:-target}"
case "$*" in
  --personal)
    cargo build --locked --release
    ;;
  "")
    # A package labelled universal must contain both architectures.
    if command -v rustup >/dev/null; then
      rustup target add x86_64-apple-darwin aarch64-apple-darwin
    fi
    cargo build --locked --release --target x86_64-apple-darwin --target aarch64-apple-darwin
    ;;
  *) echo "usage: $0 [--personal]" >&2; exit 2 ;;
esac

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
bin="$app/Contents/MacOS/clipit"
if [[ "${1:-}" == --personal ]]; then
  cp "$target/release/clipit" "$bin"
else
  lipo -create "$target"/{x86_64,aarch64}-apple-darwin/release/clipit -output "$bin"
  for arch in x86_64 arm64; do lipo "$bin" -verify_arch "$arch"; done
fi
cp LICENSE NOTICE THIRD_PARTY_NOTICES.md "$app/Contents/Resources/"
iconset="dist/clipit.iconset"
rm -rf "$iconset"
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
  cp "packaging/icons/clipit-$s.png" "$iconset/icon_${s}x${s}.png"
  cp "packaging/icons/clipit-$((s * 2)).png" "$iconset/icon_${s}x${s}@2x.png"
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/clipit.icns"
rm -rf "$iconset"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>clipit</string>
  <key>CFBundleIdentifier</key><string>$identifier</string>
  <key>CFBundleName</key><string>Clipit</string>
  <key>CFBundleDisplayName</key><string>Clipit</string>
  <key>CFBundleIconFile</key><string>clipit</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$build</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSHighResolutionCapable</key><true/>
  <key>LSUIElement</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>NSHumanReadableCopyright</key><string>Clipit © 2027 Aasman Bashyal. Based on Rustshot © 2026 PowerNapps (Apache-2.0)</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>ITSAppUsesNonExemptEncryption</key><false/>
  <key>NSMicrophoneUsageDescription</key><string>Clipit records your microphone into a screen recording when you turn Microphone on.</string>
  <key>NSCameraUsageDescription</key><string>Clipit shows your camera in a bubble on screen while you record when you turn Camera on.</string>
</dict>
</plist>
EOF

codesign --force --sign "${MACOS_SIGN_IDENTITY:--}" \
  --entitlements packaging/macos/devid.entitlements "$app"
codesign --verify --strict "$app"
echo "built $app"
