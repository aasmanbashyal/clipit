# Packaging Clipit

Run commands from the repository root. Build output goes in `dist/`.
Keep `LICENSE`, `NOTICE` and `THIRD_PARTY_NOTICES.md` with the app.

## macOS

```sh
bash packaging/macos/bundle.sh --personal
codesign --verify --deep --strict dist/Clipit.app
```

Use `bundle.sh` without `--personal` for a universal build. Check both
architectures with `lipo -archs dist/Clipit.app/Contents/MacOS/clipit`
before running `bash packaging/macos/package.sh` for the ZIP and disk image.
Local builds use an ad hoc signature by default. A notarized build needs
a Developer ID signing identity and Apple credentials.
The separate `mas.sh` script uses the App Store provisioning profile.

## Windows and Linux

Build with `cargo build --release --locked` on the target system first.

- On Windows, use NSIS for `packaging/installer.nsi` or the Windows SDK
  for `packaging/windows/msix.ps1`. See [the CI commands](../.github/workflows/ci.yml),
  [sandbox checks](../tests/windows/README.md) and
  [MSIX certification notes](../packaging/windows/certification.md).
- On Linux, `packaging/linux/package.sh`, `deb.sh` and `appimage.sh` build
  the tarball, Debian package and AppImage. Build the amd64 DEB on Ubuntu 22.04
  with `dpkg-dev` to match the release's glibc baseline. The package and
  executable are called `clipit-capture` because Debian already ships
  [a clipboard manager named clipit](https://packages.debian.org/bookworm/amd64/clipit/filelist).
  The [Flatpak manifest](../packaging/flatpak)
  and [Snap recipe](../snap/snapcraft.yaml) describe sandbox permissions.
  See [the Linux checks](../tests/linux/README.md) for X11 and Wayland tests.

## Releases

The desktop release uses `clipit-v0.7.0` and publishes the universal DMG,
the Windows installer and portable ZIP, the amd64 DEB and `SHA256SUMS`
from the same tested commit. Keep the portable executable and its three
license and notice files together.

A `vX.Y.Z` tag matching `Cargo.toml` triggers [the full release workflow](../.github/workflows/release.yml).
It packages builds, optional data packs and `SHA256SUMS`. The app still
uses the verified [Rustshot v0.6.7 data](../PRIVACY.md) by default.
English is embedded.

Store jobs are opt-in. Set the corresponding `PUBLISH_*` variable only
after configuring package ownership, credentials and signing. Review
microphone, camera, screen capture and global shortcut permissions for
the target store. The app requests microphone and camera access only
for features the user enables.
