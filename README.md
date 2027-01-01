<p align="center"><img src="packaging/icons/clipit-128.png" alt="" width="96" height="96"></p>
<h1 align="center">Clipit</h1>

Select part of your screen, draw numbered steps, then copy or save the result.
Clipit is a native Rust app for macOS, Windows and Linux, based on
[Rustshot by PowerNapps](https://github.com/nappsllc/rustshot).

![Clipit’s right-side tools and two numbered annotations on a sample window](docs/screenshots/overlay-dark.png)

## On your Mac

Install the Xcode Command Line Tools and a current stable Rust toolchain.
From the repository root, build a signed app for this Mac.

```sh
bash packaging/macos/bundle.sh --personal
```

1. Quit Rustshot so it releases its shortcuts. Move `dist/Clipit.app` to
   Applications and open it.
2. Press **⌘⇧X**. If macOS asks for access, enable Clipit in
   **System Settings → Privacy & Security → Screen & System Audio Recording**.
   Choose **Quit & Reopen**, then press **⌘⇧X** again. The menu bar’s
   **Allow Screen Recording…** command opens the permission settings if needed.
3. Drag to select an area. Drag inside it to number steps.
   Open **…** on the right for more tools. Click the sliders to pick a badge
   size with **S**, **M** or **L**.
4. Press **Return** or **⌘S** to save and copy, **⌘C** to copy only, or **Esc**
   to cancel.

Right-click to open the color ring. Drag toward a color and release to apply
it, or click the center **+** for a custom color, opacity and eyedropper.
The checkmark shows the current color. Arrow keys preview colors, Return
applies one, and Esc closes the ring.

These are the defaults on a new Mac installation. To get the same behavior
with existing preferences, set `start_tool = "numbered_rectangle"`,
`accept_on_select = "off"` and `copy_after_capture = true` in Settings.

The app has its own bundle identifier, `io.github.aasmanbashyal.clipit`.
Local builds use ad hoc signing unless you set `MACOS_SIGN_IDENTITY`.
A new build may need permission again.

## Capture and edit

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| Select a region | ⌘⇧X | Win / Super + Shift + X |
| Capture a window | ⌘⇧E | Win / Super + Shift + E |
| Save the full screen | ⌘⇧F | Win / Super + Shift + F |
| Copy text with OCR | ⌘⇧Z | Win / Super + Shift + Z |
| Start or stop recording | ⌘⇧G | Win / Super + Shift + G |

- Annotate with arrows, shapes, text and numbered rectangles. Blur or
  pixelate sensitive areas, read QR codes, or pin a snip above other windows.
- Record MP4 or GIF, with optional microphone, camera and input indicators.
- See the [user guide](docs/guide.md) for [recording options](docs/guide.md#recording),
  [editing](docs/guide.md#annotating) and [platform differences](docs/guide.md#platform-notes).
  The separate History, Edit, launcher and QR creation windows and scrolling
  capture are unavailable on macOS.
  Capture history can be listed with `clipit history --list`.

## Settings and privacy

Open **Settings…** from the menu bar or tray to change the theme, accent
and shortcuts. **Open config file** opens the underlying TOML file. On Mac,
click **×** at the upper left of a pin to remove it, or choose **Close all
pins** in the menu bar.

Clipit saves locally. It has no telemetry, built-in uploader or app updater.
**History keeps an unredacted original** alongside annotations by default.
Set `history = false` to stop retaining future captures.

On first use, Clipit imports a valid Rustshot configuration if Clipit has
none. It skips retired upload credentials and leaves the original file,
screenshots and history in place. Clipit starts a separate history. Use
`clipit config` to locate your settings and `clipit config --check` to
validate them. See the [configuration reference](docs/configuration.md).

Optional translations and the camera blur model come from
[Rustshot v0.6.7](https://github.com/nappsllc/rustshot/releases/tag/v0.6.7).
Clipit verifies each download against the hash built into the app.
Set `download_data = false` to disable those downloads, or point
`CLIPIT_DATA_DIR` at this checkout’s `assets` folder to use the included files.
See [privacy and network access](PRIVACY.md) for details, including
the optional Linux video encoder.

## Build and test

Use stable Rust with MSVC on Windows. On Debian or Ubuntu, install
`libx11-dev libxrandr-dev libxext-dev libxfixes-dev`. Linux OCR uses
Tesseract. Wayland capture uses XWayland and the desktop portal.

```sh
cargo build --locked --release
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Run `target/release/clipit` (`clipit.exe` on Windows) for the background
app or add `--help` for the command line. For example, `clipit gui --clip`
opens a selection and copies it on acceptance. `clipit full --raw` sends
a PNG to standard output.

[Performance measurements](docs/performance.md) · [Packaging](docs/packaging.md) ·
[Translations](docs/translating.md) · [Changes](docs/changes.md)

## Credits

Clipit is maintained by Aasman Bashyal. The original Rustshot project is
© 2026 PowerNapps (Denis Platonov). Both this derivative and the source
version it builds on use the [Apache License 2.0](LICENSE).
See [NOTICE](NOTICE) and [third-party notices](THIRD_PARTY_NOTICES.md)
for attribution, including Inter, Lucide and MediaPipe.
