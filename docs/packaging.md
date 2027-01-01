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
Personal builds use an ad hoc signature by default. Distribution requires
your signing identity and, for a notarized build, Apple credentials.
The separate `mas.sh` script uses the App Store provisioning profile.

## Windows and Linux

Build with `cargo build --release --locked` on the target system first.

- On Windows, use NSIS for `packaging/installer.nsi` or the Windows SDK
  for `packaging/windows/msix.ps1`. See [the CI commands](../.github/workflows/ci.yml),
  [sandbox checks](../tests/windows/README.md) and
  [MSIX certification notes](../packaging/windows/certification.md).
- On Linux, `packaging/linux/package.sh`, `deb.sh` and `appimage.sh` build
  the tarball, Debian package and AppImage. The [Flatpak manifest](../packaging/flatpak)
  and [Snap recipe](../snap/snapcraft.yaml) describe sandbox permissions.
  See [the Linux checks](../tests/linux/README.md) for X11 and Wayland tests.

## Releases

A `vX.Y.Z` tag matching `Cargo.toml` triggers [the release workflow](../.github/workflows/release.yml).
It packages builds, optional data packs and `SHA256SUMS`. The app still
uses the verified [Rustshot v0.6.7 data](../PRIVACY.md) by default.
English is embedded.

Store jobs are opt-in. Set the corresponding `PUBLISH_*` variable only
after configuring package ownership, credentials and signing. Review
microphone, camera, screen capture and global shortcut permissions for
the target store. The app requests microphone and camera access only
for features the user enables.
