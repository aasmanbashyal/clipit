<p align="center">
  <img src="packaging/icons/clipit-128.png" width="84" height="84" alt="">
</p>
<h1 align="center">Clipit</h1>
<p align="center">
  Capture a screenshot, mark the steps, or record a walkthrough.<br>
  A native Rust app for macOS, Windows, and Linux.
</p>
<p align="center">
  <strong><a href="https://github.com/aasmanbashyal/clipit/releases/download/clipit-v0.7.0/clipit-0.7.0-macos-universal.dmg">macOS · DMG</a></strong>
  &nbsp; · &nbsp;
  <strong><a href="https://github.com/aasmanbashyal/clipit/releases/download/clipit-v0.7.0/clipit-0.7.0-setup.exe">Windows · EXE</a></strong>
  &nbsp; · &nbsp;
  <strong><a href="https://github.com/aasmanbashyal/clipit/releases/download/clipit-v0.7.0/clipit-0.7.0-amd64.deb">Debian / Ubuntu · DEB</a></strong>
</p>
<p align="center">
  <a href="https://github.com/aasmanbashyal/clipit/releases/latest">Latest release</a> ·
  <a href="docs/guide.md">User guide</a> ·
  <a href="docs/configuration.md">Configuration</a> ·
  <a href="PRIVACY.md">Privacy</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/overlay-dark.png">
  <img alt="Clipit highlighting a trip title and Save trip button with numbered rectangles, with annotation tools on the right" src="docs/screenshots/overlay-light.png" width="100%">
</picture>

## Install Clipit 0.7.0

| Platform | Download | Installation |
| --- | --- | --- |
| macOS 11+ · Apple Silicon and Intel | [Universal DMG][mac] | Open the disk image, drag Clipit to Applications, then launch it from there. |
| Windows 10 or 11 · x64 | [Installer EXE][win] · [Portable ZIP][portable] | Run the installer or extract the ZIP and open `clipit.exe`. |
| Debian 12+ or Ubuntu 22.04+ · amd64 | [DEB package][deb] | In the download folder, run `sudo apt install ./clipit-0.7.0-amd64.deb`. Launch Clipit from Applications or run `clipit-capture`. |

[Release notes][release] · [SHA-256 checksums][sums]

The Mac build has an ad hoc signature and has not been notarized by Apple.
The Windows executables are unsigned. Both systems may show a warning on first launch.
See [Apple’s guide to opening downloaded apps](https://support.apple.com/en-us/102445).

**On your Mac**, press <kbd>⌘</kbd> + <kbd>⇧</kbd> + <kbd>X</kbd> to start a capture.
When prompted, enable Clipit in **System Settings → Privacy & Security → Screen & System Audio Recording**.
Choose **Quit & Reopen**. You can return to this setting from **Allow Screen Recording…** in the menu bar.
Recording requires macOS 12.3 or later, and system audio requires macOS 13 or later.

**Moving from Rustshot?** Quit Rustshot to free its shortcuts. On first launch, Clipit can import your existing preferences.
It leaves the original files and history in place and skips retired upload credentials.

## Make your first capture

1. **Select** a region by dragging, or click a window when window snapping is available.
2. **Annotate** with the tools on the right. Choose the numbered rectangle and draw a box around each step.
   Use the sliders for **S**, **M**, or **L** badges. Right-click to choose a color, or select **+** for the eyedropper and opacity controls.
3. **Copy** with <kbd>⌘</kbd> + <kbd>C</kbd> on macOS or <kbd>Ctrl</kbd> + <kbd>C</kbd> on Windows and Linux.
   Press <kbd>Enter</kbd> to save or <kbd>Esc</kbd> to cancel.

Pin a screenshot above other windows to keep a reference in view. On macOS, use **×** on the pin to dismiss it or choose **Close all pins** in the menu bar.

<details>
<summary><strong>Record a walkthrough</strong></summary>

Choose the video camera in the capture toolbar to keep your selection and switch to recording.
Pick a screen, window, or region where supported. Record an MP4 with optional microphone,
system audio, and camera, or make a silent GIF. [Recording options](docs/guide.md#recording)

![Clipit recording controls for source, camera, audio, output format, and countdown](docs/screenshots/video-mode.png)

</details>

## Keyboard shortcuts

| Action | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Select a region | ⌘ ⇧ X | Win + Shift + X | Super + Shift + X |
| Select a window | ⌘ ⇧ E | Win + Shift + E | Super + Shift + E |
| Save the full screen | ⌘ ⇧ F | Win + Shift + F | Super + Shift + F |
| Copy text with OCR | ⌘ ⇧ Z | Win + Shift + Z | Super + Shift + Z |
| Start or stop recording | ⌘ ⇧ G | Win + Shift + G | Super + Shift + G |

Change shortcuts in **Settings** from the menu bar or system tray. On Wayland, the desktop portal handles screen capture
and some shortcuts may depend on your compositor. Linux OCR uses Tesseract.
See [platform support](docs/guide.md#platform-notes) for feature differences, including the separate History and Edit windows on Windows and Linux.

## Privacy and storage

Clipit saves captures locally and has no telemetry, built-in uploader, or automatic app updater.
**History retains the original, unredacted screenshot by default**, even when you blur part of an export.
Turn off History in Settings or set `history = false` to stop retaining future captures.

Optional translations and the camera blur model are downloaded on demand and checked against built-in hashes.
Set `download_data = false` to disable these downloads. See [privacy and network access](PRIVACY.md)
for storage locations, sharing, and the optional Linux video encoder.

## Build from source

Use stable Rust. On macOS, install the Xcode Command Line Tools. On Windows, use the MSVC toolchain.
On Debian or Ubuntu, install `build-essential libx11-dev libxrandr-dev libxext-dev libxfixes-dev`.

```sh
cargo build --locked --release
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Run `target/release/clipit --help` for command-line options. On Windows the executable is `clipit.exe`.
On macOS, `bash packaging/macos/bundle.sh --personal` builds `dist/Clipit.app` for your Mac.
A locally rebuilt app may need fresh screen recording permission.

[Packaging](docs/packaging.md) · [Performance measurements](docs/performance.md) · [Translations](docs/translating.md) · [Changelog](docs/changes.md)

## Credits and license

Clipit is maintained by **Aasman Bashyal** and builds on [Rustshot](https://github.com/nappsllc/rustshot)
by **PowerNapps (Denis Platonov)**, © 2026. Both projects use the [Apache License 2.0](LICENSE).
See [NOTICE](NOTICE) and [third-party notices](THIRD_PARTY_NOTICES.md) for attribution, including Inter, Lucide, and MediaPipe.

[release]: https://github.com/aasmanbashyal/clipit/releases/tag/clipit-v0.7.0
[mac]: https://github.com/aasmanbashyal/clipit/releases/download/clipit-v0.7.0/clipit-0.7.0-macos-universal.dmg
[win]: https://github.com/aasmanbashyal/clipit/releases/download/clipit-v0.7.0/clipit-0.7.0-setup.exe
[portable]: https://github.com/aasmanbashyal/clipit/releases/download/clipit-v0.7.0/clipit-0.7.0-windows-x86_64.zip
[deb]: https://github.com/aasmanbashyal/clipit/releases/download/clipit-v0.7.0/clipit-0.7.0-amd64.deb
[sums]: https://github.com/aasmanbashyal/clipit/releases/download/clipit-v0.7.0/SHA256SUMS
