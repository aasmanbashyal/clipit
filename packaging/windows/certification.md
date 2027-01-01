# Clipit for Windows

Draft listing for an MSIX submission. Confirm the publisher identity, package
name and release version in Partner Center before submitting.

## Description

Select a window, a region or your whole screen. Add numbered rectangles,
arrows and text to explain a task. Copy the result or save it locally.

- Capture a region with Win+Shift+X. Use Ctrl+C to copy or Enter to save.
- Copy text, read QR codes, blur details and pin a capture above other windows.
- Record MP4 or GIF with optional microphone, camera and input indicators.
- Reopen local captures from History to edit annotations. History keeps an
  unredacted original by default and can be disabled in Settings.

Clipit is based on Rustshot by PowerNapps (Denis Platonov) and distributed
under the Apache License 2.0. The package includes the license and notices.

[Source](https://github.com/aasmanbashyal/clipit) ·
[Support](https://github.com/aasmanbashyal/clipit/issues) ·
[Privacy](https://github.com/aasmanbashyal/clipit/blob/main/PRIVACY.md)

## Certification notes

No account or test credentials are needed. Launch Clipit, press Win+Shift+X,
drag a region, annotate it and press Enter. Open Settings from the tray or
the Clipit Settings entry in Start.

The startup task "Clipit hotkeys" starts the background process at sign-in.
Launch at login and Windows Startup settings control the task. With the
tray icon disabled the sign-in launch exits immediately.

The ms-screenclip protocol lists Clipit under Settings > Apps > Default apps.
The user selects the handler for Win+Shift+S and Print Screen. Clipit never changes
the default itself.

The desktop process uses full trust for capture, global shortcuts and local
file access. Recording uses the microphone and webcam only when enabled.
Optional translations and the blur model are downloaded on demand from
Rustshot v0.6.7 on GitHub and checked against built-in hashes. Turn off
**Download language and blur files** in Settings to disable these requests.
