# Changelog

## Clipit 0.7.0 · January 1, 2027

- Introduced Clipit as a derivative of Rustshot, with a new icon and package identifiers.
- Added a compact right-side toolbar, blue selected controls and a shorter capture hint. Frosted controls follow the desktop colors on macOS and Linux.
- Added translucent step badges with three sizes and extra room for multiple digits. Removed the corner control from the toolbar.
- Kept the same camera buttons when switching capture modes. Settings wrap or move to stay clear of screen edges, the Mac menu bar and the Dock.
- Added a checkmark and a live color preview to the right-click ring. Its center opens the custom picker near the pointer.
- Added a Settings window and a close button on each pin on macOS.
- Moved the Mac Screen Recording prompt to the first interactive capture.
- Kept the font menu anchored to its button and fixed a camera preview race when starting a recording without a countdown.
- Named the Debian package and command `clipit-capture` so it can coexist with the ClipIt clipboard manager.
- On macOS the tray app sleeps between events, redraws changed regions on each display and moves pins without uploading their images again.
- Captures share pixels until edited. Copy, save and history reuse a single PNG when the original pixels match.
- Kept the original cross-platform feature set, including annotation, recording, history and optional language packs.

Earlier [Rustshot releases](https://github.com/nappsllc/rustshot/releases) were published by PowerNapps.
