# Changelog

## Clipit · Unreleased

- Introduced Clipit as a derivative of Rustshot, with a new icon and package identifiers.
- Added a compact right-side toolbar, blue selected controls and a shorter capture hint. Frosted controls follow the desktop colors on macOS and Linux.
- Made step numbers larger on Retina screens and widened the badge for multiple digits.
- Added a Settings window and a close button on each pin on macOS.
- Request Screen Recording permission on the first interactive Mac capture. Large controls wrap to keep the exit button clear on small displays.
- On macOS the tray app sleeps between events, redraws changed regions on each display and moves pins without uploading their images again.
- Captures share pixels until edited. Copy, save and history reuse a single PNG when the original pixels match.
- Kept the original cross-platform feature set, including annotation, recording, history and optional language packs.

Earlier [Rustshot releases](https://github.com/nappsllc/rustshot/releases) were published by PowerNapps.
