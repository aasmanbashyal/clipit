//! Tray menu model shared by the per-OS backends (Windows notification
//! area, the Linux StatusNotifierItem, the macOS status item).

use crate::hotkey::HotEvent;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use crate::chan::Sender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    /// Shown (first) only while a recording runs.
    StopRecording,
    /// Pause / resume the recording; payload = paused now.
    Pause(bool),
    /// Mute the microphone (when one is recorded); payload = muted now.
    MuteMic(bool),
    /// Hide the camera bubble (when there is one); payload = hidden now.
    HideCamera(bool),
    /// Hide the recording's control pill; payload = hidden now.
    HidePill(bool),
    /// Stop and throw the recording away.
    Discard,
    Capture,
    /// Capture the whole screen, a window; record (when recording works here).
    CaptureFull,
    CaptureWindow,
    Record,
    /// Close every pin (shown while there are any).
    ClosePins,
    /// The History window; payload = captures kept today ("4 today").
    History(usize),
    Settings,
    /// Start at login; payload = currently enabled.
    Autostart(bool),
    /// Start at login fixed by policy (the Store build's startup task):
    /// shown greyed, with its state.
    AutostartLocked(bool),
    Quit,
    /// A line between groups.
    Separator,
    /// The capture launcher ("Capture…": source, delay, what follows).
    Launcher,
    /// A region capture after this many seconds ("Capture in 3 s").
    CaptureIn(u8),
    /// A delayed capture is counting down: call it off.
    CancelDelay,
    /// The Make QR code window (with the launcher items; not on macOS).
    MakeQr,
}

impl MenuItem {
    /// The item's text ("History… · 4 today" counts today's captures).
    pub fn label(self) -> std::borrow::Cow<'static, str> {
        match self {
            MenuItem::History(0) => tr!("tray.history").into(),
            MenuItem::History(n) => tr!("tray.history_today", n).into(),
            MenuItem::CaptureIn(n) => tr!("tray.capture_in_n", n).into(),
            MenuItem::CancelDelay => match DELAY_LEFT.load(Ordering::SeqCst) {
                0 => tr!("tray.cancel_delay").into(),
                n => tr!("tray.cancel_delay_n", n).into(),
            },
            m => m.fixed_label().into(),
        }
    }

    fn fixed_label(self) -> &'static str {
        match self {
            MenuItem::CaptureFull => tr!("tray.capture_screen"),
            MenuItem::CaptureWindow => tr!("tray.capture_window"),
            MenuItem::Record => tr!("tray.record_video"),
            MenuItem::History(_) => tr!("tray.history"),
            MenuItem::StopRecording => tr!("tray.stop_recording"),
            MenuItem::Pause(false) => tr!("tray.pause_recording"),
            MenuItem::Pause(true) => tr!("tray.resume_recording"),
            MenuItem::MuteMic(_) => tr!("tray.mute_microphone"),
            MenuItem::HideCamera(_) => tr!("tray.hide_camera"),
            MenuItem::HidePill(_) => tr!("tray.hide_recording_controls"),
            MenuItem::Discard => tr!("tray.discard_recording"),
            MenuItem::Capture => tr!("tray.capture_region"),
            MenuItem::ClosePins => tr!("tray.close_all_pins"),
            MenuItem::Settings => tr!("tray.settings"),
            MenuItem::Autostart(_) | MenuItem::AutostartLocked(_) => tr!("tray.start_at_login"),
            MenuItem::Quit => tr!("tray.quit_rustshot"),
            MenuItem::Separator => "",
            MenuItem::Launcher => tr!("tray.capture"),
            MenuItem::CaptureIn(_) => tr!("tray.capture_in"),
            MenuItem::CancelDelay => tr!("tray.cancel_delayed_capture"),
            MenuItem::MakeQr => tr!("qr.make"),
        }
    }

    /// A check item's state (None: not a check item).
    pub fn checked(self) -> Option<bool> {
        match self {
            MenuItem::MuteMic(on) | MenuItem::HideCamera(on) | MenuItem::HidePill(on) | MenuItem::Autostart(on) | MenuItem::AutostartLocked(on) => Some(on),
            _ => None,
        }
    }

    /// Shown but not clickable (greyed; only the Store build's locked
    /// startup task, so only the Windows tray draws it).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn grayed(self) -> bool {
        matches!(self, MenuItem::AutostartLocked(_))
    }

    /// A stable id per kind (the payload does not change it): dbusmenu
    /// item ids, NSMenuItem tags. Separators are numbered by position
    /// from [`SEPARATOR_IDS`].
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn id(self) -> i32 {
        match self {
            MenuItem::StopRecording => 1,
            MenuItem::Pause(_) => 2,
            MenuItem::MuteMic(_) => 3,
            MenuItem::HideCamera(_) => 4,
            MenuItem::HidePill(_) => 5,
            MenuItem::Discard => 6,
            MenuItem::Capture => 10,
            MenuItem::Settings => 11,
            MenuItem::Autostart(_) | MenuItem::AutostartLocked(_) => 13,
            MenuItem::Quit => 14,
            MenuItem::ClosePins => 15,
            MenuItem::CaptureFull => 16,
            MenuItem::CaptureWindow => 17,
            MenuItem::Record => 18,
            MenuItem::History(_) => 19,
            MenuItem::Launcher => 20,
            MenuItem::CaptureIn(3) => 21,
            MenuItem::CaptureIn(10) => 22,
            MenuItem::CaptureIn(_) => 23,
            MenuItem::CancelDelay => 24,
            MenuItem::MakeQr => 26,
            MenuItem::Separator => SEPARATOR_IDS,
        }
    }
}

/// The first separator's id (the next ones count up from it).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const SEPARATOR_IDS: i32 = 100;

/// The items of `menu` with their ids (separators numbered in order).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn with_ids(menu: &[MenuItem]) -> Vec<(i32, MenuItem)> {
    let mut sep = SEPARATOR_IDS;
    menu.iter()
        .map(|m| {
            if *m == MenuItem::Separator {
                sep += 1;
                (sep - 1, *m)
            } else {
                (m.id(), *m)
            }
        })
        .collect()
}

/// What the tray menu shows of a running recording (the pill's state).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RecMenu {
    pub paused: bool,
    /// The microphone's mute state when one is recorded.
    pub mic: Option<bool>,
    /// Whether the camera bubble is hidden, when there is one.
    pub cam: Option<bool>,
    /// Whether the control pill is hidden.
    pub pill_hidden: bool,
}

/// Menu contents; `autostart` = None hides "Start at login" (managed
/// installs). While a recording runs (`rec`) its items come first: Stop,
/// Pause/Resume, Mute microphone (when recorded), Hide camera (with a
/// bubble), Hide recording controls, Discard.
#[cfg_attr(not(test), allow(dead_code))] // the tray and dbusmenu tests
pub fn menu(autostart: Option<bool>, rec: Option<RecMenu>) -> Vec<MenuItem> {
    menu_with(autostart, rec, false)
}

/// [`menu`]; with `pins` (a pin is up) "Close all pins" follows Capture.
pub fn menu_with(autostart: Option<bool>, rec: Option<RecMenu>, pins: bool) -> Vec<MenuItem> {
    menu_full(autostart, rec, pins, None, false)
}

/// The menu: the capture actions (Record when `record`), "Close all pins"
/// with `pins`, then History (`history`: today's count; `None`: History
/// is off), then Settings, Start at login, Quit.
pub fn menu_full(autostart: Option<bool>, rec: Option<RecMenu>, pins: bool, history: Option<usize>, record: bool) -> Vec<MenuItem> {
    let mut v = menu_old(autostart, rec, pins);
    let at = v.iter().position(|m| *m == MenuItem::Capture).map_or(0, |i| i + 1);
    let mut caps = vec![MenuItem::CaptureFull, MenuItem::CaptureWindow];
    if record && rec.is_none() {
        caps.push(MenuItem::Record);
    }
    v.splice(at..at, caps);
    let set = v.iter().position(|m| *m == MenuItem::Settings).unwrap_or(v.len());
    if let Some(n) = history {
        v.insert(set, MenuItem::History(n));
    }
    v
}

fn menu_old(autostart: Option<bool>, rec: Option<RecMenu>, pins: bool) -> Vec<MenuItem> {
    let mut v = Vec::new();
    if let Some(r) = rec {
        v.extend([MenuItem::StopRecording, MenuItem::Pause(r.paused)]);
        if let Some(m) = r.mic {
            v.push(MenuItem::MuteMic(m));
        }
        if let Some(c) = r.cam {
            v.push(MenuItem::HideCamera(c));
        }
        v.extend([MenuItem::HidePill(r.pill_hidden), MenuItem::Discard, MenuItem::Separator]);
    }
    v.push(MenuItem::Capture);
    if pins {
        v.push(MenuItem::ClosePins);
    }
    v.push(MenuItem::Settings);
    if let Some(on) = autostart {
        v.push(MenuItem::Autostart(on));
    }
    v.extend([MenuItem::Separator, MenuItem::Quit]);
    v
}

/// Add launcher commands and a countdown cancellation action to the tray.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extras {
    /// "Capture…", "Capture in 3 s", "Capture in 10 s" (not while recording).
    pub launcher: bool,
    /// A delayed capture is counting down.
    pub delay: bool,
}

/// Include the launcher actions after Capture and put Cancel first during a countdown.
pub fn menu_more(autostart: Option<bool>, rec: Option<RecMenu>, pins: bool, history: Option<usize>, record: bool, x: &Extras) -> Vec<MenuItem> {
    let mut v = menu_full(autostart, rec, pins, history, record);
    if x.launcher && rec.is_none() {
        let last = [MenuItem::Record, MenuItem::CaptureWindow].iter().find_map(|l| v.iter().position(|m| m == l)).map_or(0, |i| i + 1);
        v.splice(last..last, [MenuItem::Launcher, MenuItem::CaptureIn(3), MenuItem::CaptureIn(10)]);
        if cfg!(not(target_os = "macos")) {
            let at = last + 3;
            v.insert(at, MenuItem::MakeQr);
        }
    }
    if x.delay {
        v.splice(0..0, [MenuItem::CancelDelay, MenuItem::Separator]);
    }
    v
}

/// Current menu for this install.
pub fn current_menu() -> Vec<MenuItem> {
    let status = crate::autostart::status();
    let auto = status.map(crate::autostart::Status::on);
    // The macOS menu has no history window. Avoid reading settings and
    // scanning the history directory each time the status item opens.
    let history = (!cfg!(target_os = "macos") && crate::config::load().history).then(|| {
        let (y, m, d, ..) = crate::export::local_ymdhms();
        crate::history::today_count(&crate::history::default_root(), (y, m, d))
    });
    let x = Extras {
        launcher: true,
        delay: DELAYING.load(Ordering::SeqCst),
    };
    let mut v = menu_more(auto, rec_menu(), crate::pin::count() > 0, history, crate::rec_ui::supported(), &x);
    if status.is_some_and(crate::autostart::Status::locked) {
        lock_autostart(&mut v);
    }
    v
}

/// "Start at login" fixed by policy: its item greyed.
pub fn lock_autostart(menu: &mut [MenuItem]) {
    for m in menu {
        if let MenuItem::Autostart(on) = *m {
            *m = MenuItem::AutostartLocked(on);
        }
    }
}

/// Seconds left of a delayed capture (0: none counting).
static DELAY_LEFT: AtomicU64 = AtomicU64::new(0);
/// A delayed capture is set up (Cancel is offered, even in its last second).
static DELAYING: AtomicBool = AtomicBool::new(false);

/// A delayed capture's countdown: `Some(seconds left)`, or `None` once it
/// ended. The menu gains "Cancel capture", the tip says the seconds.
pub fn set_delay(left: Option<u64>) {
    let was = DELAYING.swap(left.is_some(), Ordering::SeqCst);
    let n = left.unwrap_or(0);
    if DELAY_LEFT.swap(n, Ordering::SeqCst) == n && was == left.is_some() {
        return;
    }
    bump();
    #[cfg(all(windows, not(test)))]
    crate::tray_win::refresh_tip();
    #[cfg(all(target_os = "macos", not(test)))]
    {
        crate::tray_macos::refresh_tip();
        crate::tray_macos::refresh();
    }
}

/// The daemon event of a menu item (None: the item does its work here,
/// see [`activate`]).
pub fn item_event(item: MenuItem) -> Option<HotEvent> {
    Some(match item {
        MenuItem::StopRecording => HotEvent::StopRecording,
        MenuItem::Pause(_) => HotEvent::RecPause,
        MenuItem::MuteMic(_) => HotEvent::RecMute,
        MenuItem::HideCamera(_) => HotEvent::RecCamera,
        MenuItem::HidePill(_) => HotEvent::RecPill,
        MenuItem::Discard => HotEvent::RecDiscard,
        MenuItem::Capture => HotEvent::Capture,
        MenuItem::CaptureFull => HotEvent::CaptureFull,
        MenuItem::CaptureWindow => HotEvent::CaptureWindow,
        MenuItem::Record => HotEvent::Record,
        MenuItem::History(_) => HotEvent::History,
        MenuItem::ClosePins => HotEvent::ClosePins,
        MenuItem::Quit => HotEvent::Quit,
        MenuItem::CaptureIn(n) => HotEvent::Launch(crate::launcher::Plan::region_in(n as u32)),
        MenuItem::CancelDelay => HotEvent::CancelDelay,
        MenuItem::Settings
        | MenuItem::Autostart(_)
        | MenuItem::AutostartLocked(_)
        | MenuItem::Separator
        | MenuItem::Launcher
        | MenuItem::MakeQr => return None,
    })
}

/// Carry out `item`: its event goes to `tx`; Settings and Start
/// at login run here. `Err`: what to tell the user.
pub fn activate(item: MenuItem, tx: &Sender<HotEvent>) -> Result<(), String> {
    if let Some(ev) = item_event(item) {
        let _ = tx.send(ev);
        return Ok(());
    }
    match item {
        MenuItem::Settings => crate::settings_ui::show(),
        MenuItem::Launcher => crate::launcher::show(),
        MenuItem::MakeQr => crate::qr_make::show(),
        MenuItem::Autostart(_) => {
            use crate::autostart::Refusal;
            let res = crate::actions::toggle_autostart();
            bump();
            match res {
                Ok(_) => {}
                // Turned off in Windows: only the user can turn it on
                // there; Settings says where.
                Err(Refusal::ByUser) => crate::settings_ui::show_message(crate::autostart::BY_USER_STEPS.get()),
                Err(Refusal::Policy) => notify(crate::autostart::POLICY.get()),
                Err(Refusal::Failed(e)) => return Err(tr!("tray.autostart_failed", e)),
            }
        }
        _ => {}
    }
    Ok(())
}

/// What a click on the icon itself does: stop a recording, else capture
/// (macOS: a click opens the menu).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn click_event() -> HotEvent {
    if is_recording() { HotEvent::StopRecording } else { HotEvent::Capture }
}

static RECORDING: AtomicBool = AtomicBool::new(false);
static REC_MENU: Mutex<RecMenu> = Mutex::new(RecMenu { paused: false, mic: None, cam: None, pill_hidden: false });

/// Whether a recording runs (the tray menu and icon follow it).
pub fn is_recording() -> bool {
    RECORDING.load(Ordering::SeqCst)
}

/// The recording's menu state, while one runs.
pub fn rec_menu() -> Option<RecMenu> {
    is_recording().then(|| *REC_MENU.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A recording started or ended: the menu gets (or loses) its recording
/// items and the tray icon its red dot.
pub fn set_recording(on: bool) {
    RECORDING.store(on, Ordering::SeqCst);
    ELAPSED.store(if on { 0 } else { NO_TIME }, Ordering::SeqCst);
    *REC_MENU.lock().unwrap_or_else(|e| e.into_inner()) = RecMenu::default();
    bump();
    // Tests never post to a tray window (it could be the user's daemon's).
    #[cfg(all(windows, not(test)))]
    crate::tray_win::refresh_state();
    #[cfg(all(target_os = "macos", not(test)))]
    crate::tray_macos::refresh();
}

/// The recording's pill state changed (paused, muted, camera, pill
/// hidden): the menu follows. Returns whether it changed.
pub fn set_rec_menu(m: RecMenu) -> bool {
    let mut cur = REC_MENU.lock().unwrap_or_else(|e| e.into_inner());
    if *cur == m {
        return false;
    }
    *cur = m;
    drop(cur);
    bump();
    true
}

/// Pins came or went: the menu gains or loses "Close all pins" (Windows
/// builds it when it opens).
pub fn pins_changed() {
    bump();
    #[cfg(all(target_os = "macos", not(test)))]
    crate::tray_macos::refresh();
}

/// Bumped whenever what the tray shows changes (the Linux tray polls it).
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn bump() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

/// The tray state's generation: a change means the menu, icon or tip may
/// have changed.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

const NO_TIME: u64 = u64::MAX;
/// The whole seconds recorded, for the tip; [`NO_TIME`] when not recording.
static ELAPSED: AtomicU64 = AtomicU64::new(NO_TIME);

/// The time recorded so far (paused time excluded): the tray's tip
/// follows it, redrawn when the whole seconds change. Returns whether
/// they did.
pub fn set_elapsed(d: std::time::Duration) -> bool {
    if !is_recording() {
        return false;
    }
    let s = d.as_secs();
    let changed = ELAPSED.swap(s, Ordering::SeqCst) != s;
    if changed {
        bump();
    }
    #[cfg(all(windows, not(test)))]
    if changed {
        crate::tray_win::refresh_tip();
    }
    #[cfg(all(target_os = "macos", not(test)))]
    if changed {
        crate::tray_macos::refresh_tip();
    }
    changed
}

/// The tray icon's tooltip: "Clipit", or "Clipit — recording 1:23"
/// while a recording runs.
pub fn tip_text() -> String {
    match DELAY_LEFT.load(Ordering::SeqCst) {
        0 => tip_for(is_recording(), ELAPSED.load(Ordering::SeqCst)),
        n => delay_tip(n),
    }
}

/// The tip while a delayed capture counts down.
fn delay_tip(n: u64) -> String {
    tr!("tray.tip.delay", n)
}

fn tip_for(recording: bool, secs: u64) -> String {
    match (recording, secs) {
        (false, _) => "Clipit".into(),
        (true, NO_TIME) => tr!("tray.tip.recording").into(),
        (true, s) => tr!("tray.tip.recording_time", time = crate::rec_ui::fmt_time(std::time::Duration::from_secs(s))),
    }
}

/// "Saved <path>" (with what was left out, e.g. "microphone not
/// recorded: <reason>"): a tray balloon whose click opens the folder
/// (Windows); stdout elsewhere.
pub fn notify_saved(path: &std::path::Path, warnings: &[String]) {
    #[cfg(windows)]
    crate::tray_win::notify_saved(path, &saved_text(path, warnings));
    #[cfg(not(windows))]
    println!("{}", saved_text(path, warnings));
}

/// "Saved <path> — microphone not recorded: <reason>".
pub fn saved_text(path: &std::path::Path, warnings: &[String]) -> String {
    let mut t = tr!("notice.saved", name = path.display());
    for w in warnings {
        t.push_str(" — ");
        t.push_str(w);
    }
    t
}

/// Start the tray for the running daemon. `tx` receives Capture/Quit;
/// `visible` (`show_tray`) false: no icon until [`set_visible`].
pub fn spawn(tx: Sender<HotEvent>, visible: bool) {
    VISIBLE.store(visible, Ordering::SeqCst);
    #[cfg(windows)]
    crate::tray_win::spawn(tx);
    #[cfg(all(target_os = "linux", not(test)))]
    crate::tray_linux::spawn(tx);
    #[cfg(all(target_os = "macos", not(test)))]
    crate::tray_macos::spawn(tx);
    #[cfg(all(not(windows), any(test, not(any(target_os = "linux", target_os = "macos")))))]
    let _ = tx;
}

static VISIBLE: AtomicBool = AtomicBool::new(true);

/// Whether the icon is wanted (`show_tray`).
pub fn is_visible() -> bool {
    VISIBLE.load(Ordering::SeqCst)
}

/// Show or hide the icon (Settings changed `show_tray`); the daemon,
/// its hotkeys and a second launch work either way.
pub fn set_visible(on: bool) {
    VISIBLE.store(on, Ordering::SeqCst);
    bump();
    #[cfg(all(windows, not(test)))]
    crate::tray_win::refresh_visible();
    #[cfg(all(target_os = "macos", not(test)))]
    crate::tray_macos::refresh();
}

/// Tell the user `text` outside any window: a tray balloon on Windows,
/// stderr elsewhere (for now).
pub fn notify(text: &str) {
    // Tests never pop balloons on the user's daemon: they read `take_notes`.
    #[cfg(test)]
    {
        NOTES.with(|n| n.borrow_mut().push(text.to_string()));
    }
    // No icon, no balloon: stderr instead.
    #[cfg(all(windows, not(test)))]
    if is_visible() {
        crate::tray_win::notify(text);
    } else {
        eprintln!("clipit: {text}");
    }
    #[cfg(not(windows))]
    eprintln!("clipit: {text}");
}

/// With the tray icon off nothing runs in the background: Windows (the
/// Store build too: its manifest declares `ms-screenclip`), where
/// Win+Shift+S / Print Screen can start Clipit on demand. Linux and
/// macOS keep the daemon running without an icon, its hotkeys working.
pub fn hidden_means_no_daemon() -> bool {
    cfg!(windows) && crate::screenclip_win::available()
}

/// [`notify`] about the hotkeys: a click on the balloon opens Settings ›
/// Key bindings (Windows).
pub fn notify_keys(text: &str) {
    notify(text);
    #[cfg(all(windows, not(test)))]
    if is_visible() {
        crate::tray_win::click_opens_keys();
    }
}

#[cfg(test)]
thread_local! {
    static NOTES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Tests: the balloons this thread asked for since the last call.
#[cfg(test)]
pub fn take_notes() -> Vec<String> {
    NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()))
}

/// The app icon ([`crate::app_icon::rgba`]) blended into `fb` with its top-left
/// at physical px (x, y), `size` px square.
pub fn draw_app_icon(fb: &mut crate::uifb::Fb, x: i32, y: i32, size: u32) {
    let n = size as usize;
    for (i, p) in crate::app_icon::rgba(size, false).as_chunks::<4>().0.iter().enumerate() {
        if p[3] != 0 {
            fb.blend_px(x + (i % n) as i32, y + (i / n) as i32, crate::uifb::C4::new(p[0], p[1], p[2], p[3]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tip says the time recorded while a recording runs.
    #[test]
    fn tip_says_the_recorded_time() {
        assert_eq!(tip_for(false, 42), "Clipit");
        assert_eq!(tip_for(true, NO_TIME), "Clipit — recording");
        assert_eq!(tip_for(true, 0), "Clipit — recording 0:00");
        assert_eq!(tip_for(true, 83), "Clipit — recording 1:23");
        assert_eq!(tip_for(true, 3723), "Clipit — recording 1:02:03");
    }

    #[test]
    fn saved_text_says_what_was_left_out() {
        let p = std::path::Path::new("C:/shots/a.mp4");
        assert_eq!(saved_text(p, &[]), format!("Saved {}", p.display()));
        let w = ["microphone not recorded: no device".to_string(), "system sound not recorded: busy".to_string()];
        assert_eq!(
            saved_text(p, &w),
            format!("Saved {} — microphone not recorded: no device — system sound not recorded: busy", p.display())
        );
    }

    #[test]
    fn menu_composition() {
        assert_eq!(
            menu(Some(true), None),
            vec![
                MenuItem::Capture,
                MenuItem::CaptureFull,
                MenuItem::CaptureWindow,
                MenuItem::Settings,
                MenuItem::Autostart(true),
                MenuItem::Separator,
                MenuItem::Quit
            ]
        );
        assert_eq!(menu(None, None).len(), 6);
        // The full menu: Record with the capture actions, History before Settings.
        let f = menu_full(None, None, false, Some(4), true);
        assert_eq!(f[..6], [MenuItem::Capture, MenuItem::CaptureFull, MenuItem::CaptureWindow, MenuItem::Record, MenuItem::History(4), MenuItem::Settings]);
        assert!(!menu_full(None, None, false, None, true).iter().any(|m| matches!(m, MenuItem::History(_))), "History off");
        assert!(!menu_full(None, Some(RecMenu::default()), false, Some(0), true).contains(&MenuItem::Record), "not while recording");
        assert!(!menu(None, None).iter().any(|m| matches!(m, MenuItem::Autostart(_))));
        // The Store build's startup task fixed by policy: the same item,
        // greyed, its state shown, no event.
        for on in [true, false] {
            let mut v = menu(Some(on), None);
            lock_autostart(&mut v);
            assert!(!v.iter().any(|m| matches!(m, MenuItem::Autostart(_))));
            let locked = *v.iter().find(|m| matches!(m, MenuItem::AutostartLocked(_))).expect("still shown");
            assert_eq!((locked.checked(), locked.grayed(), locked.label().as_ref(), locked.id()), (Some(on), true, "Start at login", 13));
            assert!(item_event(locked).is_none());
            assert!(!MenuItem::Autostart(on).grayed());
        }
        assert_eq!(*menu(None, None).last().unwrap(), MenuItem::Quit);
        assert!(!menu(Some(false), None).contains(&MenuItem::StopRecording));
        assert!(!menu(Some(true), None).contains(&MenuItem::ClosePins), "no pins: no Close all pins");
    }

    /// With pins up, "Close all pins" follows Capture (recording or not)
    /// and tells the daemon to close them.
    #[test]
    fn menu_with_pins() {
        let m = menu_with(None, None, true);
        assert_eq!(m[..5], [MenuItem::Capture, MenuItem::CaptureFull, MenuItem::CaptureWindow, MenuItem::ClosePins, MenuItem::Settings]);
        let r = menu_with(None, Some(RecMenu::default()), true);
        let i = r.iter().position(|m| *m == MenuItem::Capture).unwrap();
        assert_eq!(r[i + 3], MenuItem::ClosePins);
        assert_eq!(MenuItem::ClosePins.label(), "Close all pins");
        assert_eq!(MenuItem::ClosePins.checked(), None);
        assert_eq!(format!("{:?}", item_event(MenuItem::ClosePins)), "Some(ClosePins)");
        let ids = with_ids(&menu_with(Some(true), Some(RecMenu { mic: Some(false), cam: Some(true), ..RecMenu::default() }), true));
        let mut seen: Vec<i32> = ids.iter().map(|(i, _)| *i).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), ids.len(), "ids stay unique");
    }

    /// While recording, the recording's items come first: what the pill
    /// can do, with the pill's state.
    #[test]
    fn menu_while_recording() {
        let r = RecMenu::default();
        let m = menu(None, Some(r));
        assert_eq!(
            m[..5],
            [MenuItem::StopRecording, MenuItem::Pause(false), MenuItem::HidePill(false), MenuItem::Discard, MenuItem::Separator]
        );
        assert_eq!(&m[5..], &menu(None, None)[..]);
        // A microphone and a camera bubble add their items; the labels and
        // checks follow the state.
        let r = RecMenu { paused: true, mic: Some(true), cam: Some(false), pill_hidden: true };
        let m = menu(Some(false), Some(r));
        assert_eq!(
            m[..7],
            [
                MenuItem::StopRecording,
                MenuItem::Pause(true),
                MenuItem::MuteMic(true),
                MenuItem::HideCamera(false),
                MenuItem::HidePill(true),
                MenuItem::Discard,
                MenuItem::Separator
            ]
        );
        assert_eq!(MenuItem::Pause(true).label(), "Resume recording");
        assert_eq!(MenuItem::Pause(false).label(), "Pause recording");
        assert_eq!(MenuItem::MuteMic(true).checked(), Some(true));
        assert_eq!(MenuItem::HideCamera(false).checked(), Some(false));
        assert_eq!(MenuItem::HidePill(true).checked(), Some(true));
        assert_eq!(MenuItem::StopRecording.checked(), None);
        // Each recording item sends its event to the daemon.
        let ev = |i| format!("{:?}", item_event(i));
        assert_eq!(ev(MenuItem::StopRecording), "Some(StopRecording)");
        assert_eq!(ev(MenuItem::Pause(true)), "Some(RecPause)");
        assert_eq!(ev(MenuItem::MuteMic(false)), "Some(RecMute)");
        assert_eq!(ev(MenuItem::HideCamera(false)), "Some(RecCamera)");
        assert_eq!(ev(MenuItem::HidePill(false)), "Some(RecPill)");
        assert_eq!(ev(MenuItem::Discard), "Some(RecDiscard)");
        assert_eq!(ev(MenuItem::Settings), "None");
    }

    /// Ids are stable per kind (the payload does not change them) and
    /// unique within a menu; separators count up from SEPARATOR_IDS.
    #[test]
    fn menu_ids() {
        assert_eq!(MenuItem::Pause(true).id(), MenuItem::Pause(false).id());
        let r = RecMenu { paused: false, mic: Some(false), cam: Some(false), pill_hidden: false };
        let ids = with_ids(&menu(Some(true), Some(r)));
        let mut seen: Vec<i32> = ids.iter().map(|(i, _)| *i).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), ids.len());
        let seps: Vec<i32> = ids.iter().filter(|(_, m)| *m == MenuItem::Separator).map(|(i, _)| *i).collect();
        assert_eq!(seps, [SEPARATOR_IDS, SEPARATOR_IDS + 1]);
    }

    #[test]
    fn launcher_follows_capture_and_cancel_comes_first() {
        let x = Extras { launcher: true, delay: false };
        let m = menu_more(Some(true), None, false, Some(2), true, &x);
        // Make QR code… after the launcher's items (not on macOS).
        assert_eq!(m.iter().position(|i| *i == MenuItem::MakeQr), cfg!(not(target_os = "macos")).then_some(7));
        let m: Vec<MenuItem> = m.into_iter().filter(|i| *i != MenuItem::MakeQr).collect();
        assert_eq!(
            m[..9],
            [
                MenuItem::Capture,
                MenuItem::CaptureFull,
                MenuItem::CaptureWindow,
                MenuItem::Record,
                MenuItem::Launcher,
                MenuItem::CaptureIn(3),
                MenuItem::CaptureIn(10),
                MenuItem::History(2),
                MenuItem::Settings,
            ]
        );
        // Without Record (not supported here), after Capture window.
        let m2 = menu_more(None, None, false, None, false, &x);
        assert_eq!(m2[3], MenuItem::Launcher);
        // Nothing new without extras: the old menu.
        assert_eq!(menu_more(None, None, true, Some(0), true, &Extras::default()), menu_full(None, None, true, Some(0), true));
        // Not while recording; Cancel first while counting down.
        let r = menu_more(None, Some(RecMenu::default()), false, None, true, &x);
        assert!(!r.contains(&MenuItem::Launcher));
        let d = menu_more(None, None, false, None, true, &Extras { delay: true, ..x });
        assert_eq!(d[..2], [MenuItem::CancelDelay, MenuItem::Separator]);
        let ids = with_ids(&d);
        let mut seen: Vec<i32> = ids.iter().map(|(i, _)| *i).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), ids.len());
    }

    #[test]
    fn launcher_items_and_their_events() {
        assert_eq!(MenuItem::Launcher.label(), "Capture\u{2026}");
        assert_eq!(MenuItem::CaptureIn(3).label(), "Capture in 3 s");
        assert_eq!(MenuItem::CaptureIn(10).label(), "Capture in 10 s");
        assert_ne!(MenuItem::CaptureIn(3).id(), MenuItem::CaptureIn(10).id());
        let ev = |i| format!("{:?}", item_event(i));
        assert_eq!(ev(MenuItem::CaptureIn(3)), format!("Some(Launch({:?}))", crate::launcher::Plan::region_in(3)));
        assert_eq!(ev(MenuItem::CancelDelay), "Some(CancelDelay)");
        assert_eq!(ev(MenuItem::Launcher), "None");
        assert_eq!(delay_tip(3), "Clipit \u{2014} capturing in 3 s");
    }

    #[test]
    fn labels() {
        assert_eq!(MenuItem::StopRecording.label(), "Stop recording");
        assert_eq!(MenuItem::Capture.label(), "Capture region");
        assert_eq!(MenuItem::History(0).label(), "History\u{2026}");
        assert_eq!(MenuItem::History(4).label(), "History\u{2026} \u{b7} 4 today");
        assert_eq!(MenuItem::History(4).id(), MenuItem::History(0).id());
        assert_eq!(format!("{:?}", item_event(MenuItem::History(2))), "Some(History)");
        assert_eq!(MenuItem::Settings.label(), "Settings…");
        assert_eq!(MenuItem::Autostart(false).label(), "Start at login");
        assert_eq!(MenuItem::Quit.label(), "Quit Clipit");
    }
}
