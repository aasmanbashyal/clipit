# Rustshot privacy for this local build

- Rustshot saves screenshots and recordings locally. It has no built-in
  upload service, automatic app update checks or telemetry. When Rustshot
  loads a valid config, it removes obsolete storage, upload and update
  settings. Older History entries can still contain upload metadata on
  disk until rewritten. Rustshot ignores those fields.
- Windows may place Pictures inside OneDrive. Check **Settings › Saving** and
  **Settings › Quick save** to choose folders outside a synced drive.
  Your system clipboard may also have its own sync and history settings.
- **Share…** opens the system share sheet. When you choose an app or
  recipient, the destination handles the shared file.
- **Open with…** writes an unsaved capture to a private `rustshot-open`
  folder for the app you pick. Rustshot cleans up temporary files older
  than a day when the tray app starts.
- Settings are stored locally in `config.toml` in your user config folder.
- **History** keeps an **original, unredacted image** along with annotations,
  a thumbnail, time, size, window title and saved path. Its default limits
  are 30 days and 2 GB. You can change the limits, disable History for
  future captures or clear existing entries in **Settings › History**.
  History lives in `%LOCALAPPDATA%\rustshot-data\history` on Windows,
  `$XDG_DATA_HOME/rustshot/history` on Linux and
  `~/Library/Application Support/rustshot/history` on macOS.
- Data files on demand (every install, store builds included; off with
  `download_data = false` or Settings › General › *Download language and
  blur files*): the camera bubble's background-blur model (when you first
  choose a blur) and a language file (when you choose a language, or on
  first run when your system language has a translation) are downloaded
  with that release's `SHA256SUMS` from
  `github.com/nappsllc/rustshot/releases/download/v<version>/`,
  checked against the SHA-256 built into
  Rustshot, and kept in `%LOCALAPPDATA%\rustshot-data\{models,lang}`
  (Linux: `$XDG_DATA_HOME/rustshot/…`, macOS: `~/Library/Application
  Support/rustshot/…`). When this version's release does not have the
  file (a build not released yet), one anonymous request to the GitHub
  Releases API (`api.github.com`) asks for the newest release, and the
  file is taken from there only if it has the same SHA-256. The requests
  carry nothing but the file's name and a `rustshot/<version>` user agent;
  no camera picture, screenshot or setting is ever sent. Downloads stay
  off until the config file is read (a broken config file: off).
  Uninstalling keeps these files with the history unless you tick *Also
  remove capture history and downloaded files*.
- Screen recording: the screen, system sound, microphone and camera are
  captured only while a recording runs, and the camera also while its
  bubble is shown before one (Record popover with Camera on). Sound, the
  microphone and the camera are each recorded only when you turn them on;
  your operating system asks for the microphone, camera and (macOS,
  Wayland, Flatpak) screen permission first.
  Recordings (MP4 or GIF) are written directly to your save folder.
  Settings › Recording lists the names of your microphones and cameras
  without opening them.
- Show clicks & keys (off by default; Settings › Recording): only while a
  recording runs, Rustshot listens to the mouse buttons and keys system-wide
  (Windows: low-level mouse and keyboard hooks; X11: XInput2 raw events;
  macOS: a listen-only event tap, which needs the Input Monitoring
  permission) to draw a ring where you click and the last shortcuts into
  the video's frames. The listening starts with the recording's first frame
  and stops with the recording (also when it fails to start). Keys are never
  written to a file, a log, the console or anywhere else, and never sent:
  each one is kept in memory for the 1.8 s it is shown, then dropped.
  Nothing is taken or shown while the recording is paused, nor while the
  lock screen, Ctrl+Alt+Del or a UAC prompt is up (Windows), and what came
  before is forgotten. By default only chords with Ctrl, Alt or Win (Super,
  Cmd) are drawn, so typed text never is: the modifiers are read when each
  key goes down (a release lost to the lock screen cannot leave one held),
  and AltGr (which Windows reports as Ctrl + Alt) and macOS's Option alone
  type characters, not chords. With *All keys* every key is drawn, except
  on Windows while the focus is, or may be, a password field: each focus
  change (and Tab, Enter or a click) makes the focus unknown until UI
  Automation says what has it (the element's *IsPassword*, or a classic
  password box; nothing else about it is read), and keys typed meanwhile are
  not drawn. Without All keys nothing is asked. All keys can still show
  passwords typed into terminals, remote desktops, games and some apps,
  which Windows cannot tell apart, and on Linux password fields are not
  detected at all: Settings and the start of a recording say so. On Wayland
  other apps' input cannot be seen, so nothing is drawn.
- Trim after recording: the trimmed copy is written beside the recording,
  synced to disk and read back, and only then replaces it in one rename
  (the original is kept whole if anything fails); nothing leaves your
  computer. On Windows the frames from the new start to the next key frame
  are decoded and encoded again locally.
- Windows hidden from screenshots: an app can ask the system to keep its
  windows out of every capture (password managers do this for their
  pickers). Rustshot respects that: their pixels are never captured, and
  by default (Settings › Capture › *Mark windows hidden from screenshots*,
  `mark_hidden_windows`) it paints a plain "Hidden from screenshots"
  placeholder where such a window was visible, so the capture does not
  look empty. Only the window's position and size are read (and, on
  Windows, its corner style); never its title, app name or content, and
  nothing about it is stored or sent.
- Scrolling capture: Rustshot scrolls only the window under the selection
  (Windows: wheel messages to that window, or UI Automation's scroll
  pattern of the element there; X11: wheel button presses while the pointer
  is over that window: it is moved there once, the run stops if you move it
  away, and it goes back at the end) and grabs the selected region after
  each step. The stitched picture is kept like any capture (History, or
  your save folder).
- OpenH264 (Linux without ffmpeg, only if you choose **Download OpenH264**
  when you first record MP4): Rustshot downloads Cisco's OpenH264 library
  once from Cisco (`http://ciscobinary.openh264.org/`, plain HTTP as Cisco
  serves it; the file is checked against a SHA-256 built into Rustshot) and
  keeps it in `$XDG_DATA_HOME/rustshot/openh264/` (usually
  `~/.local/share/rustshot/openh264/`; inside a Flatpak or Snap sandbox,
  the app's own data folder). The request carries no
  data about you or your recordings; Cisco sees your IP address, as with any
  download.
- Rustshot makes no other network requests.
