use super::*;

mod capture_history;
mod drawing;
mod measurements;
mod object_edit;
mod palette;
mod pins;
mod pointer_qr;
mod scrolling;
mod snapping;
mod snips;
mod state;
mod text_capture;
mod trimming;
mod ui_size;

pub(super) const NONE: Mods = Mods { shift: false, ctrl: false, alt: false };
pub(super) const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };
pub(super) const ALT: Mods = Mods { shift: false, ctrl: false, alt: true };
pub(super) const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };
pub(super) const CTRL_SHIFT: Mods = Mods { shift: true, ctrl: true, alt: false };

pub(super) use edit_of as ed;

pub(super) fn down(a: &mut App, x: i32, y: i32) {
    a.on_event(Ev::Down { x, y });
}

pub(super) fn mv(a: &mut App, x: i32, y: i32) {
    a.on_event(Ev::Move { x, y });
}

pub(super) fn up(a: &mut App, x: i32, y: i32) {
    a.on_event(Ev::Up { x, y });
}

/// Press, move halfway, move to the destination, release.
pub(super) fn drag(a: &mut App, from: (i32, i32), to: (i32, i32)) {
    down(a, from.0, from.1);
    mv(a, (from.0 + to.0) / 2, (from.1 + to.1) / 2);
    mv(a, to.0, to.1);
    up(a, to.0, to.1);
}

/// Locate a visible control in the capture toolbar or its context strip.
fn control_rect(a: &mut App, action: Act) -> Option<FRect> {
    let mouse = a.mouse;
    let e = ed(a);
    e.prepare(None, mouse, Instant::now());
    let t = e.toolbar.as_ref()?;
    let target = toolbar::Kind::Btn(action);
    t.items.iter().find(|b| b.kind == target).map(|b| b.r).or_else(|| {
        let item = e.obj.mini.as_ref()?.items.iter().find(|b| b.kind == target)?;
        Some(e.view().rect(item.r))
    })
}

fn tap_action(a: &mut App, action: Act) {
    let r = control_rect(a, action).unwrap_or_else(|| panic!("missing {action:?}"));
    click(a, (r.x + r.w / 2.) as i32, (r.y + r.h / 2.) as i32);
}

pub(super) fn click(a: &mut App, x: i32, y: i32) {
    down(a, x, y);
    up(a, x, y);
}

pub(super) fn key_m(a: &mut App, vk: u32, mods: Mods) {
    a.on_event(Ev::Key { vk, up: false, repeat: false, mods });
}

pub(super) fn key(a: &mut App, vk: u32) {
    key_m(a, vk, NONE);
}

pub(super) fn type_str(a: &mut App, s: &str) {
    for u in s.encode_utf16() {
        a.on_event(Ev::Char(u));
    }
}

pub(super) fn hidden(a: &App) -> bool {
    matches!(a.st, State::Hidden)
}

pub(super) fn r(x: f32, y: f32, w: f32, h: f32) -> FRect {
    FRect { x, y, w, h }
}

/// Drags see `m` held until the guard drops.
pub(super) struct HeldMods;
pub(super) fn hold(m: Mods) -> HeldMods {
    FAKE_MODS.with(|c| c.set(Some(m)));
    HeldMods
}
impl Drop for HeldMods {
    fn drop(&mut self) {
        FAKE_MODS.with(|c| c.set(Some(Mods::default())));
    }
}

// ---- synthetic desktop for rendering tests ----

/// 2400x900 desktop: a shorter, offset left monitor and a taller right one.
pub(super) fn two_monitor_shot() -> Shot {
    let mut shot = synthetic_shot();
    let (w, h) = (2400u32, 900u32);
    let mut img = PixBuf::from_pixel(w, h, [30, 34, 44, 255]);
    let src = shot.image.clone();
    for y in 0..h {
        for x in 0..w {
            let i = (y as usize * w as usize + x as usize) * 4;
            let (sx, sy) = (x % src.width(), y.min(src.height() - 1));
            let j = (sy as usize * src.width() as usize + sx as usize) * 4;
            img.as_raw_mut()[i..i + 4].copy_from_slice(&src.as_raw()[j..j + 4]);
        }
    }
    shot.size = (w, h);
    shot.image = img;
    shot.monitors = vec![(0, 200, 1200, 700), (1200, 0, 1200, 900)];
    shot
}

pub(super) fn synthetic_shot() -> Shot {
    let (w, h) = (1440u32, 900u32);
    let mut img = PixBuf::from_pixel(w, h, [0, 0, 0, 255]);
    let mut put = |x0: u32, y0: u32, x1: u32, y1: u32, c: [u8; 3]| {
        for y in y0..y1.min(h) {
            for x in x0..x1.min(w) {
                let i = (y as usize * w as usize + x as usize) * 4;
                img.as_raw_mut()[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    };
    for y in 0..h {
        let t = y as f32 / h as f32;
        put(0, y, w, y + 1, [(20.0 + 20.0 * t) as u8, (40.0 + 40.0 * t) as u8, (90.0 + 60.0 * t) as u8]);
    }
    put(120, 90, 1320, 810, [245, 246, 248]); // window
    put(120, 90, 1320, 130, [225, 228, 233]); // title bar
    put(120, 130, 340, 810, [236, 239, 243]); // sidebar
    for i in 0..8 {
        put(140, 160 + i * 40, 320, 182 + i * 40, [200, 206, 216]);
    }
    for i in 0..6 {
        put(370, 160 + i * 60, 1290 - i * 90, 172 + i * 60, [180, 188, 200]);
    }
    put(370, 540, 700, 760, [92, 140, 230]);
    put(740, 540, 1060, 760, [240, 170, 70]);
    put(1100, 540, 1290, 760, [110, 190, 140]);
    Shot {
        origin: (0, 0),
        size: (w, h),
        scale: 1.0,
        image: img,
        monitors: vec![(0, 0, w, h)],
    }
}

pub(super) fn preview_app(th: Theme, sel: Option<FRect>) -> App {
    preview_app_with(th, sel, synthetic_shot())
}

/// Quit asks the Edit windows with unsaved edits and waits for their
/// answers: done once none is left, given up on Cancel; with none
/// unsaved it quits at once.
#[test]
fn quit_asks_unsaved_edit_windows_first() {
    use crate::edit_ui::{QuitGate, quit_gate};
    assert_eq!(quit_gate(0, false), QuitGate::Now);
    assert_eq!(quit_gate(2, false), QuitGate::Wait);
    assert_eq!(quit_gate(1, true), QuitGate::Abort);
    assert_eq!(quit_gate(0, true), QuitGate::Abort);

    let mut app = preview_app(theme::DARK, None);
    app.st = State::Hidden;
    let a = app.edits.add_for_tests("2026-10-05/143200", true);
    let _b = app.edits.add_for_tests("2026-10-05/143300", false);
    assert!(app.on_hot(HotEvent::Quit), "still running: the window asks");
    assert!(app.quit_pending);
    app.quit_gate();
    assert!(app.quit_pending, "waiting for the answer");
    // Cancel in the window's question: the quit is off.
    app.edits.cancel_for_tests();
    app.quit_gate();
    assert!(!app.quit_pending);
    // Again; this time the window is saved (or closed).
    assert!(app.on_hot(HotEvent::Quit));
    a.store(false, Ordering::SeqCst);
    app.edits.remove_for_tests("2026-10-05/143200");
    app.quit_gate();
    assert!(!app.quit_pending, "quit");
    // Nothing unsaved: quit at once.
    let mut app = preview_app(theme::DARK, None);
    app.st = State::Hidden;
    let _c = app.edits.add_for_tests("2026-10-05/143400", false);
    assert!(!app.on_hot(HotEvent::Quit));
}

/// A Settings save: the next capture uses the new config (the open one
/// keeps its own).
#[test]
fn reload_takes_the_new_config() {
    let mut app = preview_app(theme::DARK, None);
    app.kind = RunKind::Daemon;
    let cfg = Config { save_format: "jpg".into(), ..Config::default() };
    app.reload_config(cfg.clone());
    assert_eq!(app.cfg, cfg);
    let State::Edit(edit) = &app.st else { panic!("capture still open") };
    assert_eq!(edit.cfg.save_format, "png");
}

/// Clipit started again: a capture while the tray icon shows;
/// Settings when it is hidden (the way back in) or when no capture can
/// start during recording.
#[test]
fn relaunch_captures_or_opens_settings() {
    let opened = || super::SETTINGS_OPENED.with(|n| n.get());
    let mut app = preview_app(theme::DARK, None);
    app.st = State::Hidden;
    let before = opened();
    assert!(app.relaunch(true));
    assert!(app.pending.is_some(), "tray icon shown: a capture");
    assert_eq!(opened(), before);
    app.pending = None;
    assert!(app.relaunch(false));
    assert!(app.pending.is_none(), "tray icon hidden: no capture");
    assert_eq!(opened(), before + 1, "Settings instead");
    app.rec = Some(rec_ui::Run::fake(false, false, Instant::now()));
    assert!(app.relaunch(true));
    assert!(app.pending.is_none());
    assert_eq!(opened(), before + 2, "no capture now: Settings, not nothing");
}

/// An on-demand run (no daemon, tray icon off) lives while its capture,
/// recording or countdown does, then quits; the daemon never does,
/// unless the tray icon is turned off (Windows), and then only once
/// nothing is open. Turning the icon on makes an on-demand run the daemon.
#[test]
fn on_demand_runs_quit_once_nothing_is_left() {
    let mut app = preview_app(theme::DARK, None);
    app.kind = RunKind::Daemon;
    app.st = State::Hidden;
    assert!(!app.leaving(), "the daemon stays");
    app.bg = Background::OnDemand;
    app.pending = Some(Pending::editor());
    assert!(app.leaving() && app.lingering(), "its capture is about to open");
    app.pending = None;
    assert!(!app.lingering(), "done: it quits");
    // A recording keeps it (its pill stops it; the while-recording keys work).
    app.rec = Some(rec_ui::Run::fake(false, false, Instant::now()));
    assert!(app.lingering());
    app.rec = None;
    let _ = app.delay.start(crate::launcher::Plan { source: crate::launcher::Source::Region, delay: 3, after: crate::launcher::After::Edit }, Instant::now(), &mut app.delay_show);
    assert!(app.lingering(), "a countdown");
    let _ = app.delay.cancel(&mut app.delay_show);
    assert!(!app.lingering());
    // The tray icon on again: the daemon from now on.
    let on = app.cfg.clone();
    app.reload_config(Config { show_tray: true, ..on.clone() });
    assert_eq!(app.bg, Background::Normal);
    assert!(!app.leaving());
    // Off (Windows): the daemon stops once nothing is open; --force stays.
    app.reload_config(Config { show_tray: false, ..on.clone() });
    assert_eq!(app.leaving(), cfg!(windows));
    app.reload_config(Config { show_tray: true, ..on.clone() });
    assert!(!app.leaving(), "on again before it went: stays");
    app.bg = Background::Forced;
    app.reload_config(Config { show_tray: false, ..on });
    assert!(!app.leaving(), "forced");
    // An on-demand run registers no global hotkeys.
    let c = without_globals(&Config::default());
    assert!(crate::hotkey::wanted(&c).iter().all(String::is_empty));
    assert_eq!(c.shortcuts, Config::default().shortcuts, "the while-recording chords stay");
}

/// Leaving with only background work left (an Edit window's export):
/// it waits, says so once, and gives up after the cap. `--force`
/// makes an on-demand run the forced daemon.
#[test]
fn leaving_waits_for_background_work() {
    let mut app = preview_app(theme::DARK, None);
    app.kind = RunKind::Daemon;
    app.st = State::Hidden;
    app.bg = Background::OnDemand;
    let (go, wait) = crate::chan::channel::<()>();
    crate::busy::spawn(move || {
        let _ = wait.recv();
    });
    let t0 = Instant::now();
    assert_eq!(app.linger(t0), Linger::Finishing);
    assert_eq!(app.linger(t0 + Duration::from_secs(60)), Linger::Finishing);
    assert_eq!(app.linger(t0 + LINGER_CAP), Linger::GaveUp);
    // Something opens meanwhile: the wait starts over.
    app.pending = Some(Pending::editor());
    assert_eq!(app.linger(t0 + LINGER_CAP), Linger::Open);
    assert!(app.finishing_since.is_none());
    app.pending = None;
    go.send(()).unwrap();
    // --force reached it: the forced daemon from now on.
    app.become_daemon();
    assert_eq!(app.bg, Background::Forced);
    assert!(!app.leaving());
}

pub(super) fn preview_app_with(th: Theme, sel: Option<FRect>, shot: Shot) -> App {
    let theme_name = if th == theme::DARK { "dark" } else { "light" };
    // Generic fixtures start in manual mode. The Mac workflow test uses
    // the real fresh-install defaults and drives a complete selection.
    let cfg = Config { theme: theme_name.into(), start_tool: "off".into(), copy_after_capture: false, ..Config::default() };
    let font = AnnotFont::load();
    let ui_font = Some(fonts::ui_font());
    let mut shot = shot;
    let base = std::mem::take(&mut shot.image);
    let mut edit = Edit::new(shot, base, cfg.clone(), th, font.clone(), ui_font, RecPop::new(RecOpts::from_config(&cfg), false));
    edit.sel = sel;
    App {
        cfg,
        kind: RunKind::OneShot,
        bg: Background::Normal,
        stopping: false,
        finishing_since: None,
        finishing_said: false,
        hot: None,
        pending: None,
        st: State::Edit(Box::new(edit)),
        exit_code: Arc::new(AtomicI32::new(0)),
        ocr: Vec::new(),
        edits: Box::leak(Box::new(crate::edit_ui::Windows::new())),
        quit_pending: false,
        font,
        ui_font,
        notice: None,
        hwnd: Hwnd::default(),
        mouse: (0, 0),
        focus_tries: 0,
        focused: true,
        rec: None,
        rec_opts: None,
        last_region: None,
        rec_area: None,
        wait_pins: false,
        history_root: None,
        last_entry: None,
        rec_poster: None,
        trim_job: None,
        scroll: None,
        scroll_meta: None,
        #[cfg(test)]
        scroll_asked: None,
        delay: Default::default(),
        delay_show: crate::launcher::Screen { th: theme::DARK, up: false },
        rec_spec: None,
        rec_cam: None,
        rec_bubble: None,
    }
}

pub(super) fn edit_of(app: &mut App) -> &mut Edit {
    match &mut app.st {
        State::Edit(e) => e,
        _ => unreachable!(),
    }
}

/// Press `vk` without finishing the capture (no export runs).
fn press(app: &mut App, vk: u32, mods: Mods) -> Edit {
    let State::Edit(e) = std::mem::replace(&mut app.st, State::Hidden) else { unreachable!() };
    let mut e = *e;
    app.handle_key(&mut e, vk, false, mods);
    e
}

/// A frame drawn mid-animation owes one more at the end values: the
/// fade-in's last frame (the toolbar a pixel short of its place) never
/// stays on screen once the animation is over and the ticks go idle.
#[test]
fn the_last_animation_frame_is_drawn() {
    let sel = FRect { x: 10.0, y: 10.0, w: 50.0, h: 40.0 };
    let mut app = preview_app(theme::DARK, Some(sel));
    let t0 = Instant::now();
    let e = edit_of(&mut app);
    e.mo = Motion::new(t0);
    e.hover = None;
    let ms = |n| t0 + Duration::from_millis(n);
    e.prepare(None, (0, 0), ms(60));
    assert!(animating(e, None, ms(60)), "the dim fades in over 120 ms");
    assert!(!animating(e, None, ms(500)));
    assert!(stale(e, None, ms(500)), "the frame at 60 ms is not the end state");
    e.prepare(None, (0, 0), ms(500));
    assert!(!stale(e, None, ms(600)), "the end state is on screen: idle");
}

#[test]
fn keymap_drives_handle_key() {
    let sel = FRect { x: 10.0, y: 10.0, w: 50.0, h: 40.0 };
    let mut app = preview_app(theme::DARK, Some(sel));
    let e = press(&mut app, 'S' as u32, CTRL_SHIFT);
    assert!(e.done && matches!(e.tasks[..], [Task::Save { path: None, ask: true }]), "Save As asks");
    let mut app = preview_app(theme::DARK, Some(sel));
    let e = press(&mut app, 'S' as u32, CTRL);
    assert!(e.done && matches!(e.tasks[..], [Task::Save { path: None, ask: false }]));

    let mut app = preview_app(theme::DARK, Some(sel));
    let e = press(&mut app, 'A' as u32, CTRL);
    assert_eq!(e.sel, Some(FRect { x: 0.0, y: 0.0, w: e.shot.size.0 as f32, h: e.shot.size.1 as f32 }));
    assert!(!e.done);

    let mut app = preview_app(theme::DARK, Some(sel));
    assert_eq!(press(&mut app, 'L' as u32, Mods::default()).tool, Some(Tool::Line));
    let mut app = preview_app(theme::DARK, Some(sel));
    assert_eq!(press(&mut app, 'L' as u32, Mods { shift: true, ..Mods::default() }).tool, None);
    let mut app = preview_app(theme::DARK, Some(sel));
    assert!(press(&mut app, wind::key::SPACE, Mods::default()).palette_open);

    // Remapped: Pencil on K, Cancel unbound from Esc.
    let mut app = preview_app(theme::DARK, Some(sel));
    let km = [("tool_pencil", "K"), ("cancel", "")].map(|(a, b)| (a.to_string(), b.to_string()));
    edit_of(&mut app).keys = Keymap::from_config(&km.into_iter().collect()).0;
    let mut e = press(&mut app, 'K' as u32, Mods::default());
    assert_eq!(e.tool, Some(Tool::Path));
    app.handle_key(&mut e, 'P' as u32, false, Mods::default());
    assert_eq!(e.tool, Some(Tool::Path), "P no longer bound");
    app.handle_key(&mut e, wind::key::ESCAPE, false, Mods::default());
    assert!(e.tool.is_some() && !e.done, "Esc unbound");
}

/// Selection with the Arrow tool, a Rect and an Arrow object inside it.
pub(super) fn annotated(th: Theme, sel: FRect) -> App {
    let mut app = preview_app(th, Some(sel));
    let e = edit_of(&mut app);
    e.tool = Some(Tool::Arrow);
    let red = C4::rgb(240, 68, 56);
    e.objects.push(Obj::Rect {
        radius: None,
        r: FRect { x: sel.x + 40.0, y: sel.y + 40.0, w: sel.w * 0.35, h: sel.h * 0.3 },
        color: red,
        width: 3.0,
    });
    e.objects.push(Obj::Arrow {
        a: Pt::new(sel.x + sel.w * 0.8, sel.y + sel.h * 0.8),
        b: Pt::new(sel.x + sel.w * 0.5, sel.y + sel.h * 0.5),
        color: red,
        width: 4.0,
    });
    e.dirty = true;
    app
}

fn one_rect(sel: FRect) -> Obj {
    Obj::Rect {
        radius: None,
        r: FRect { x: sel.x + 40.0, y: sel.y + 40.0, w: sel.w * 0.35, h: sel.h * 0.3 },
        color: C4::rgb(240, 68, 56),
        width: 3.0,
    }
}

/// A fresh edit has no `composed` copy; frame and export match what a
/// materialised copy of `base` would give.
#[test]
fn fresh_edit_has_no_composed_and_output_matches_base() {
    let sel = FRect { x: 100.0, y: 80.0, w: 300.0, h: 200.0 };
    let mut app = preview_app(theme::DARK, Some(sel));
    let e = edit_of(&mut app);
    assert!(e.composed.is_none());
    assert!(std::ptr::eq(e.composed(), &e.base));
    let want_crop = crop_to_image(&e.base.clone(), sel);
    assert!(crop_to_image(e.composed(), sel) == want_crop);
    let got = app.frame().expect("frame").clone();
    // Same edit with an explicit identical copy of base.
    let mut app2 = preview_app(theme::DARK, Some(sel));
    let e2 = edit_of(&mut app2);
    e2.composed = Some(e2.base.clone());
    let want = app2.frame().expect("frame").clone();
    // Animation state starts at the same instant-ish; compare the
    // captured area inside the selection, which no tween touches.
    let (x0, y0) = (sel.x as u32 + 8, sel.y as u32 + 8);
    let w = sel.w as u32 - 16;
    let h = sel.h as u32 - 16;
    assert!(got.crop(x0, y0, w, h) == want.crop(x0, y0, w, h));
    assert!(edit_of(&mut app).composed.is_none(), "frame() must not allocate it");
}

/// Committing an object allocates `composed`; undoing back to zero
/// objects drops it; redo brings it back.
#[test]
fn composed_allocated_on_commit_and_dropped_on_undo() {
    let sel = FRect { x: 100.0, y: 80.0, w: 300.0, h: 200.0 };
    let mut app = preview_app(theme::DARK, Some(sel));
    let e = edit_of(&mut app);
    e.commit_object(one_rect(sel));
    e.rebuild();
    assert!(e.composed.is_some());
    assert!(e.composed() != &e.base, "object is baked in");
    e.undo();
    e.rebuild();
    assert!(e.composed.is_none());
    assert!(e.composed() == &e.base);
    e.redo();
    e.rebuild();
    assert!(e.composed.is_some() && e.composed() != &e.base);
}

/// The Windows/Linux presenters convert the frame in place: no
/// staging thread-local remains (structural check on the source).
#[test]
fn presenters_have_no_staging_buffer() {
    for src in [include_str!("../../wind/win.rs"), include_str!("../../wind/linux.rs")] {
        let prod = src.split("#[cfg(test)]").next().unwrap();
        assert!(!prod.contains("static BGRA") && !prod.contains("static BGRX"), "staging buffer is back");
    }
}

/// The frame with every tween settled (and a toast past its fade-in).
pub(super) fn settled_frame(app: &mut App) -> PixBuf {
    if let State::Edit(e) = &mut app.st {
        for t in [&mut e.mo.dim, &mut e.mo.bar, &mut e.mo.pop, &mut e.mo.hint, &mut e.mo.hover] {
            t.snap(t.target());
        }
        if let Some(n) = e.notice.as_mut() {
            n.at = Instant::now() - Duration::from_millis(500);
        }
    }
    app.frame(); // settle: tweens that start in frame() (bar/pop/hint)
    if let State::Edit(e) = &mut app.st {
        for t in [&mut e.mo.bar, &mut e.mo.pop, &mut e.mo.hint] {
            t.snap(t.target());
        }
    }
    app.frame().expect("frame").clone()
}


fn two_mons() -> Vec<capture::IRect> {
    vec![(0, 0, 1000, 800), (1000, 0, 1000, 800)]
}

#[test]
fn pick_area_follows_selection_overlap() {
    let m = two_mons();
    let sel = FRect { x: 900.0, y: 100.0, w: 400.0, h: 100.0 };
    let a = pick_area(&m, Some(sel), Pt::new(0.0, 0.0));
    assert_eq!((a.x, a.w), (1000.0, 1000.0));
    let split = FRect { x: 800.0, y: 100.0, w: 400.0, h: 100.0 };
    let a = pick_area(&m, Some(split), Pt::new(1500.0, 10.0));
    assert_eq!(a.x, 0.0, "tie goes to the first monitor");
}

#[test]
fn pick_area_falls_back_to_pointer_then_first() {
    let m = vec![(0, 0, 1000, 800), (1100, 0, 1000, 800)];
    let a = pick_area(&m, None, Pt::new(1500.0, 10.0));
    assert_eq!(a.x, 1100.0);
    let a = pick_area(&m, None, Pt::new(1050.0, 10.0));
    assert_eq!(a.x, 0.0, "pointer in a gap");
}

#[test]
fn toast_fades_in_and_out() {
    let t = Toast::new("x", ToastKind::Info);
    let at = t.at;
    let ms = |n: u64| at + Duration::from_millis(n);
    assert!(t.opacity(ms(0)) < 0.01);
    assert_eq!(t.opacity(ms(120)), 1.0);
    assert!((t.opacity(ms(1650)) - 0.5).abs() < 0.02);
    assert!(!t.expired(ms(1650)));
    assert!(t.expired(ms(1701)));
    assert!(t.animating(ms(10)) && !t.animating(ms(800)) && t.animating(ms(1500)));
}

#[test]
fn square_constraint_keeps_quadrant() {
    let s = Pt::new(10.0, 10.0);
    let r = constrain_square(s, Pt::new(130.0, 50.0));
    assert_eq!((r.x, r.y), (130.0, 130.0));
    let r = constrain_square(s, Pt::new(-40.0, 5.0));
    assert_eq!((r.x, r.y), (-40.0, -40.0));
}

#[test]
fn resize_from_se_corner() {
    let orig = FRect {
        x: 10.0,
        y: 10.0,
        w: 100.0,
        h: 50.0,
    };
    let mods = Mods::default();
    let r = resize_rect(Handle::SE, orig, Pt::new(210.0, 160.0), 2.0, &mods, (1000.0, 1000.0));
    assert_eq!(r.x, 10.0);
    assert_eq!(r.y, 10.0);
    assert_eq!(r.w, 200.0);
    assert_eq!(r.h, 150.0);
}

#[test]
fn resize_aspect_lock() {
    let orig = FRect {
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 100.0,
    };
    let mods = Mods {
        ctrl: true,
        ..Default::default()
    };
    let r = resize_rect(Handle::SE, orig, Pt::new(200.0, 150.0), 2.0, &mods, (1000.0, 1000.0));
    // width 200, height forced to 100 (aspect 2), centered on y.
    assert_eq!(r.w, 200.0);
    assert!((r.h - 100.0).abs() < 0.01, "{}", r.h);
}

#[test]
fn crop_roundtrip_preserves_opaque() {
    let img = PixBuf::from_pixel(4, 4, [10, 20, 30, 255]);
    let back = crop_to_image(
        &img,
        FRect {
            x: 0.0,
            y: 0.0,
            w: 4.0,
            h: 4.0,
        },
    );
    assert_eq!(back.get_pixel(0, 0), [10, 20, 30, 255]);
}

#[test]
fn crop_clamps_to_bounds() {
    let pm = PixBuf::new(10, 10);
    let img = crop_to_image(
        &pm,
        FRect {
            x: -5.0,
            y: -5.0,
            w: 100.0,
            h: 100.0,
        },
    );
    assert_eq!(img.dimensions(), (10, 10));
}

#[test]
fn caret_boundaries_stay_on_chars() {
    let s = "héllo";
    assert_eq!(next_boundary(s, 0), 1);
    assert_eq!(next_boundary(s, 1), 3);
    assert_eq!(prev_boundary(s, 3), 1);
    assert_eq!(prev_boundary(s, 0), 0);
    assert_eq!(next_boundary(s, s.len()), s.len());
}

#[test]
fn text_box_pads_around_the_draft() {
    let td = TextDraft { pos: Pt::new(100.0, 50.0), text: String::new(), caret: 0, at: Instant::now() };
    let r = text_box_rect(1000.0, &td, 16.0, None, 1.0);
    assert_eq!((r.x, r.y), (96.0, 46.0));
    assert_eq!((r.w, r.h), (24.0, 28.0));
    let r = text_box_rect(110.0, &td, 16.0, None, 1.0);
    assert_eq!(r.x, 86.0, "kept on screen");
}

#[test]
fn settled_editor_is_not_stale() {
    let mut app = preview_app(theme::DARK, Some(FRect { x: 10.0, y: 10.0, w: 200.0, h: 100.0 }));
    let e = edit_of(&mut app);
    for t in [&mut e.mo.dim, &mut e.mo.bar, &mut e.mo.pop, &mut e.mo.hint, &mut e.mo.hover] {
        t.snap(t.target());
    }
    // Taken after setup: a slow setup under a loaded test run must not
    // make `now` predate the editor's own timestamps.
    let now = Instant::now();
    assert!(!stale(e, None, now), "idle tick: no frame");
    e.hover = Some(0);
    e.hover_at = now;
    assert!(stale(e, None, now), "tooltip pending");
    e.hover_at = now - Duration::from_secs(1);
    assert!(!stale(e, None, now), "tooltip settled");
    let mut toast = Toast::new("x", ToastKind::Info);
    assert!(stale(e, Some(&toast), now), "toast fading in");
    toast.at = now - Duration::from_millis(500);
    e.toast_drawn = Some(toast.at);
    assert!(!stale(e, Some(&toast), now), "toast steady");
    e.toast_drawn = None;
    e.text = Some(TextDraft { pos: Pt::new(0.0, 0.0), text: String::new(), caret: 0, at: now });
    assert!(stale(e, None, now), "caret never drawn");
    e.caret_drawn = Some(true);
    assert!(!stale(e, None, now), "same blink phase");
    e.text.as_mut().unwrap().at = now - Duration::from_millis(600);
    assert!(stale(e, None, now), "blink phase flipped");
}

#[test]
fn toast_set_or_cleared_between_frames_is_stale() {
    let now = Instant::now();
    let mut app = preview_app(theme::DARK, Some(FRect { x: 10.0, y: 10.0, w: 200.0, h: 100.0 }));
    let e = edit_of(&mut app);
    for t in [&mut e.mo.dim, &mut e.mo.bar, &mut e.mo.pop, &mut e.mo.hint, &mut e.mo.hover] {
        t.snap(t.target());
    }
    assert!(!stale(e, None, now), "settled");
    let mut toast = Toast::new("Saved", ToastKind::Success);
    toast.at = now - Duration::from_millis(500);
    assert!(stale(e, Some(&toast), now), "set between frames, age > 120 ms");
    e.toast_drawn = Some(toast.at);
    assert!(!stale(e, Some(&toast), now), "drawn");
    assert!(stale(e, None, now), "cleared between frames");
    e.toast_drawn = None;
    e.notice = Some(toast);
    assert!(stale(e, None, now), "edit toast set between frames");
    let mut newer = Toast::new("Failed", ToastKind::Error);
    newer.at = now - Duration::from_millis(300);
    e.toast_drawn = Some(newer.at);
    assert!(stale(e, None, now), "replaced by another toast");
}

/// The former per-pixel float dim, kept as the reference.
fn dim_rect_ref(img: &mut PixBuf, x: f32, y: f32, w: f32, h: f32, c: C4) {
    if w <= 0.0 || h <= 0.0 || c.a == 0 {
        return;
    }
    let (bw, bh) = (img.width() as i32, img.height() as i32);
    let x0 = x.floor().max(0.0) as i32;
    let y0 = y.floor().max(0.0) as i32;
    let (x1, y1) = (x1_clamp(x, w, bw), y1_clamp(y, h, bh));
    let a = c.a as f32 / 255.0;
    let k = 1.0 - a;
    let data = img.as_raw_mut();
    for y in y0.max(0)..y1.min(bh) {
        for x in x0.max(0)..x1.min(bw) {
            let i = ((y * bw + x) as usize) * 4;
            for (ch, sv) in [c.r, c.g, c.b].iter().enumerate() {
                data[i + ch] = (data[i + ch] as f32 * k + *sv as f32 * a).round() as u8;
            }
        }
    }
}

#[test]
fn dimmer_matches_float_blend_exhaustively() {
    for a in 0..=255u8 {
        for cv in 0..=255u8 {
            let c = C4::new(cv, 255 - cv, cv / 2, a);
            let d = Dimmer::new(c);
            let (af, k) = (a as f32 / 255.0, 1.0 - a as f32 / 255.0);
            for v in 0..=255u8 {
                let px = [v, v, v, 200, 255 - v, v, 255 - v, 9];
                let mut out = [0u8; 8];
                d.run(&px, &mut out, 1);
                for (j, &sv) in [c.r, c.g, c.b, 0, c.r, c.g, c.b, 0].iter().enumerate() {
                    let want = if j % 4 == 3 { px[j] } else { (px[j] as f32 * k + sv as f32 * af).round() as u8 };
                    assert_eq!(out[j], want, "a {a} c {c:?} v {v} byte {j}");
                }
            }
        }
    }
}

#[test]
fn backdrop_matches_four_dim_rects() {
    use compose::{backdrop_rect, PxRect};
    let src = synthetic_shot().image.crop(100, 80, 301, 211);
    let (ww, wh) = (src.width() as f32, src.height() as f32);
    let size = src.dimensions();
    let c = C4::new(8, 10, 14, 141);
    let bd = PixBufBackdrop { img: &src, dim: c };
    let whole = PxRect::image(size);
    for sr in [
        FRect { x: 40.0, y: 30.0, w: 120.0, h: 90.0 },
        FRect { x: 40.4, y: 30.6, w: 120.3, h: 90.2 },
        FRect { x: -5.0, y: 0.0, w: 400.0, h: 0.5 },
        FRect { x: 300.5, y: 210.5, w: 3.0, h: 3.0 },
    ] {
        let rects = [
            (0.0, 0.0, ww, sr.y),
            (0.0, sr.y1(), ww, wh - sr.y1()),
            (0.0, sr.y, sr.x, sr.h),
            (sr.x1(), sr.y, ww - sr.x1(), sr.h),
        ];
        let mut want = src.clone();
        for r in rects {
            dim_rect_ref(&mut want, r.0, r.1, r.2, r.3, c);
        }
        let mut got = PixBuf::from_pixel(src.width(), src.height(), [1, 2, 3, 4]);
        backdrop_rect(Some(sr), size, c.a, whole, &bd, got.as_raw_mut(), Order::Rgba);
        assert!(got == want, "{sr:?}");
    }
    let mut got = PixBuf::new(src.width(), src.height());
    backdrop_rect(None, size, 0, whole, &bd, got.as_raw_mut(), Order::Rgba);
    assert!(got == src, "alpha 0 copies");
}

// ---- rect composition: tilings and dirty rects ----

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

pub(super) fn snap_all(app: &mut App) {
    let e = edit_of(app);
    for t in [&mut e.mo.dim, &mut e.mo.bar, &mut e.mo.pop, &mut e.mo.hint, &mut e.mo.hover] {
        t.snap(t.target());
    }
}

/// Settle every tween (some start in `frame()`), then paint.
pub(super) fn settled(app: &mut App) -> PixBuf {
    snap_all(app);
    app.frame();
    snap_all(app);
    app.frame().expect("frame").clone()
}

/// A tween stuck at about a third of the way to `to`.
fn mid(to: f32) -> Tween {
    let now = Instant::now();
    let mut t = Tween::new(0.0, now);
    t.set(to, 1_000_000, now - Duration::from_secs(60));
    t
}

/// Compose the prepared scene through random tiles (both orders) and
/// compare with the whole-image frame `want`.
pub(super) fn assert_tiles_match(app: &mut App, want: &PixBuf, name: &str, seed: u64) {
    use compose::PxRect;
    let e = edit_of(app);
    let bd = PixBufBackdrop { img: e.composed(), dim: e.th.dim };
    let (w, h) = (e.shot.size.0 as i32, e.shot.size.1 as i32);
    let mut rng = Rng(seed | 1);
    let mut n = 0;
    let mut y = 0;
    while y < h {
        let cap = if rng.below(4) == 0 { 7 } else { 150 };
        let th = 1 + rng.below(cap) as i32;
        let mut x = 0;
        while x < w {
            let cap = if rng.below(4) == 0 { 9 } else { 260 };
            let tw = 1 + rng.below(cap) as i32;
            let r = PxRect::new(x, y, (x + tw).min(w), (y + th).min(h));
            let order = if n % 2 == 0 { Order::Bgra } else { Order::Rgba };
            n += 1;
            let mut out = vec![7u8; (r.w() * r.h() * 4) as usize];
            e.compose_rect(r, &bd, &mut out, order);
            for ty in 0..r.h() {
                for tx in 0..r.w() {
                    let i = ((ty * r.w() + tx) * 4) as usize;
                    let mut got = [out[i], out[i + 1], out[i + 2], out[i + 3]];
                    if order == Order::Bgra {
                        got.swap(0, 2);
                    }
                    let exp = want.get_pixel((r.x0 + tx) as u32, (r.y0 + ty) as u32);
                    assert_eq!(got, exp, "{name}: pixel ({}, {}) in tile {r:?} {order:?}", r.x0 + tx, r.y0 + ty);
                }
            }
            x += tw;
        }
        y += th;
    }
}

fn tiling_states() -> Vec<(&'static str, App)> {
    let big = FRect { x: 240.0, y: 140.0, w: 960.0, h: 540.0 };
    let mut v = Vec::new();
    v.push(("A hint", preview_app(theme::DARK, None)));
    v.push(("B toolbar", annotated(theme::DARK, big)));
    let mut app = annotated(theme::DARK, big);
    edit_of(&mut app).interact = Interact::NewSel { anchor: Pt::new(big.x, big.y), moved: true };
    v.push(("C dragging", app));
    let mut app = annotated(theme::DARK, big);
    edit_of(&mut app).palette_open = true;
    v.push(("D palette", app));
    let mut app = annotated(theme::LIGHT, big);
    app.frame();
    let e = edit_of(&mut app);
    let copy = e.toolbar.as_ref().unwrap().items.iter().position(|i| i.kind == toolbar::Kind::Btn(Act::Copy));
    e.hover = copy;
    e.hover_at = Instant::now() - Duration::from_secs(2);
    let mut toast = Toast::new("Size 4", ToastKind::Info);
    toast.at = Instant::now() - Duration::from_millis(500);
    e.notice = Some(toast);
    v.push(("light tooltip toast", app));
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    e.tool = Some(Tool::Text);
    let text = "Check this".to_string();
    e.text = Some(TextDraft { pos: Pt::new(400.0, 300.0), caret: 5, text, at: Instant::now() });
    v.push(("text", app));
    let sel = FRect { x: 100.0, y: 700.0, w: 800.0, h: 180.0 };
    let mut app = preview_app_with(theme::DARK, Some(sel), two_monitor_shot());
    let mut toast = Toast::new("Saved a-screenshot-with-a-long-name-that-runs-on.png", ToastKind::Success);
    toast.at = Instant::now() - Duration::from_millis(500);
    app.notice = Some(toast);
    v.push(("two monitors", app));
    v.push(("narrow", annotated(theme::DARK, FRect { x: 500.0, y: 300.0, w: 380.0, h: 200.0 })));
    v.push(("fractional", annotated(theme::DARK, FRect { x: 240.4, y: 140.6, w: 960.3, h: 540.2 })));
    // Drafts straddling the selection edge; pixelate needs its whole rect.
    for (name, d) in [
        ("draft pixelate", Obj::Pixelate { r: FRect { x: 180.0, y: 100.0, w: 300.5, h: 210.0 }, cell: 13.0 }),
        ("draft blur", Obj::Blur { r: FRect { x: 180.0, y: 100.0, w: 300.5, h: 210.0 }, sigma: 9.0 }),
        ("draft invert", Obj::Invert { r: FRect { x: 1100.0, y: 600.0, w: 200.0, h: 150.0 } }),
        ("draft arrow", Obj::Arrow { a: Pt::new(150.0, 120.0), b: Pt::new(700.0, 420.0), color: C4::rgb(20, 200, 90), width: 9.0 }),
        ("draft arrow translucent", Obj::Arrow { a: Pt::new(150.0, 620.0), b: Pt::new(700.0, 420.0), color: C4::new(20, 200, 90, 128), width: 12.0 }),
        ("draft marker", Obj::Marker { a: Pt::new(200.0, 600.0), b: Pt::new(900.0, 640.0), color: C4::rgb(250, 220, 0).with_alpha(90), width: 20.0 }),
        ("draft marker path", Obj::MarkerPath { pts: vec![Pt::new(200.0, 600.0), Pt::new(420.0, 660.0), Pt::new(600.0, 590.0), Pt::new(900.0, 640.0)], color: C4::rgb(250, 220, 0).with_alpha(90), width: 20.0 }),
        ("draft rect fill translucent", Obj::RectFill { r: FRect { x: 180.0, y: 300.0, w: 420.5, h: 160.0 }, color: C4::new(59, 130, 246, 110), width: 4.0, radius: None }),
        ("draft ellipse fill", Obj::EllipseFill { r: FRect { x: 1000.0, y: 500.0, w: 300.0, h: 180.0 }, color: C4::rgb(240, 68, 56), width: 3.0 }),
        ("draft counter tail", Obj::Counter { c: Pt::new(260.5, 160.0), n: 7, color: C4::new(240, 68, 56, 200), d: 40.0, tail: Some(Pt::new(120.0, 90.0)) }),
    ] {
        let mut app = annotated(theme::DARK, big);
        let e = edit_of(&mut app);
        e.interact = Interact::Drawing { start: Pt::new(0.0, 0.0) };
        e.draft = Some(d);
        v.push((name, app));
    }
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    e.objects.push(Obj::Pixelate { r: FRect { x: 200.0, y: 400.0, w: 333.0, h: 120.0 }, cell: 11.0 });
    e.hover = Some(3);
    e.pressed = Some(4);
    e.hot_handle = Some(2);
    v.push(("objects hover pressed", app));
    // The color picker (recents, a translucent color, a focus), the
    // eyedropper's loupe, the camera ring's palette.
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    e.cfg.recent_colors = vec!["#3b82f6cc".into(), "#2dc06f".into()];
    e.open_picker(pick::Target::Tool);
    let p = e.pick.as_mut().unwrap();
    p.set_color(C4::new(139, 92, 246, 150));
    p.focus = Some(pick::Part::Alpha);
    v.push(("picker", app));
    let mut app = annotated(theme::LIGHT, big);
    let e = edit_of(&mut app);
    e.open_picker(pick::Target::Tool);
    e.pick.as_mut().unwrap().eyedrop = true;
    e.loupe = Some(Pt::new(690.0, 548.0));
    v.push(("loupe", app));
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    e.rec.open = true;
    e.rec.load_cams();
    e.rec.opts.camera = true;
    e.rec.ring_pal = true;
    v.push(("ring palette", app));
    // Video mode: the panel (the meter clipping, the grip hint, a
    // hovered row), GIF in light, the microphone list, the panel above
    // a low selection (the estimate toast moved off it).
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    e.set_video(true);
    e.rec.opts.mic = true;
    e.rec.opts.camera = true;
    e.rec.meter = Some(rec_ui::meter::MicMeter::open(""));
    e.rec.bars = (7, true);
    e.rec.grip = Some(FRect { x: 264.0, y: 496.0, w: 160.0, h: 160.0 });
    e.hover = Some(12);
    e.hover_at = Instant::now() - Duration::from_secs(2);
    v.push(("video panel", app));
    let mut app = annotated(theme::LIGHT, big);
    let e = edit_of(&mut app);
    e.set_video(true);
    e.rec.opts.format = crate::rec::RecFormat::Gif;
    v.push(("video gif", app));
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    e.set_video(true);
    e.rec.opts.mic = true;
    e.rec.load_devs();
    e.rec.dev_open = Some(Dev::Mic);
    v.push(("video mic list", app));
    let mut app = annotated(theme::LIGHT, FRect { x: 240.0, y: 600.0, w: 960.0, h: 260.0 });
    edit_of(&mut app).set_video(true);
    v.push(("video above", app));
    // Numbered tags (one across the selection edge), a filled shape,
    // the number tool's bar and the fill toggle on.
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    for (i, (x, y)) in [(300.0, 200.0), (245.0, 500.0), (900.0, 650.0)].into_iter().enumerate() {
        e.objects.push(Obj::Counter { c: Pt::new(x, y), n: i as u32 + 1, color: C4::rgb(59, 130, 246), d: 36.0, tail: None });
    }
    e.objects.push(Obj::Counter { c: Pt::new(700.0, 300.0), n: 12, color: C4::rgb(250, 220, 0), d: 30.0, tail: Some(Pt::new(780.0, 380.0)) });
    e.objects.push(Obj::RectFill { r: FRect { x: 500.0, y: 450.0, w: 300.0, h: 80.0 }, color: C4::new(250, 220, 0, 120), width: 3.0, radius: None });
    e.tool = Some(Tool::Counter);
    v.push(("counters", app));
    // Blurs (one across the selection's edge, one over a pixelate),
    // styled texts, the text draft styled with its bar and font list.
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    e.objects.push(Obj::Pixelate { r: FRect { x: 600.0, y: 300.0, w: 200.0, h: 120.0 }, cell: 10.0 });
    e.objects.push(Obj::Blur { r: FRect { x: 200.0, y: 120.0, w: 300.0, h: 160.0 }, sigma: 10.0 });
    e.objects.push(Obj::Blur { r: FRect { x: 650.0, y: 330.0, w: 250.0, h: 200.0 }, sigma: 4.0 });
    let all = crate::text::TextFmt { bold: true, italic: true, underline: true, strike: true, family: crate::text::Family::Serif, align: crate::text::Align::Right };
    e.objects.push(Obj::Text { pos: Pt::new(300.0, 500.0), text: "Styled\nright".into(), color: C4::rgb(240, 68, 56), size: 30.0, fmt: all });
    e.mem.set_fmt(Tool::Text, crate::text::TextFmt { family: crate::text::Family::Mono, underline: true, align: crate::text::Align::Center, ..Default::default() });
    e.tool = Some(Tool::Text);
    e.obj.font_menu = true;
    e.text = Some(TextDraft { pos: Pt::new(900.0, 560.0), caret: 3, text: "Two\nlines".into(), at: Instant::now() });
    v.push(("blur and styled text", app));
    let mut app = annotated(theme::LIGHT, big);
    let e = edit_of(&mut app);
    e.tool = Some(Tool::Ellipse);
    e.mem.toggle_fill(Tool::Ellipse);
    v.push(("fill on", app));
    v
}

#[test]
fn random_tilings_match_whole_frame() {
    for (i, (name, mut app)) in tiling_states().into_iter().enumerate() {
        let want = settled(&mut app);
        assert_tiles_match(&mut app, &want, name, 0x9E37_79B9 + i as u64);
    }
}

/// Mid-animation: dim, toolbar scale/fade, palette, hint, hover and
/// toast at fractional opacities.
#[test]
fn random_tilings_match_mid_animation() {
    let big = FRect { x: 240.0, y: 140.0, w: 960.0, h: 540.0 };
    let mut app = annotated(theme::DARK, big);
    app.frame();
    let e = edit_of(&mut app);
    e.palette_open = true;
    e.hover = Some(1);
    (e.mo.dim, e.mo.bar, e.mo.pop, e.mo.hover) = (mid(1.0), mid(1.0), mid(1.0), mid(1.0));
    let mut toast = Toast::new("Halfway", ToastKind::Error);
    toast.at = Instant::now() - Duration::from_millis(30);
    e.notice = Some(toast);
    let want = app.frame().expect("frame").clone();
    assert_tiles_match(&mut app, &want, "mid toolbar", 77);

    let mut app = preview_app(theme::LIGHT, None);
    app.frame();
    let e = edit_of(&mut app);
    (e.mo.dim, e.mo.hint) = (mid(1.0), mid(1.0));
    let want = app.frame().expect("frame").clone();
    assert_tiles_match(&mut app, &want, "mid hint", 78);
}

/// Paint, apply `change`, paint again: every pixel that differs lies in
/// `dirty_rects(before, after)`. Returns the dirty area fraction.
pub(super) fn assert_dirty_covers(app: &mut App, name: &str, change: impl FnOnce(&mut App)) -> f64 {
    let before = app.frame().expect("frame").clone();
    let prev = edit_of(app).scene.clone().expect("scene");
    change(app);
    let after = app.frame().expect("frame").clone();
    let e = edit_of(app);
    let rects = e.dirty_rects(Some(&prev));
    let (w, h) = before.dimensions();
    let (a, b) = (before.as_raw(), after.as_raw());
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let i = (y as usize * w as usize + x as usize) * 4;
            if a[i..i + 4] != b[i..i + 4] {
                assert!(
                    rects.iter().any(|r| r.contains_px(x, y)),
                    "{name}: pixel ({x}, {y}) changed outside {rects:?}"
                );
            }
        }
    }
    let area: i64 = rects.iter().map(|r| r.w() as i64 * r.h() as i64).sum();        area as f64 / (w as f64 * h as f64)
}

/// A pixelate drag repaints only the cells along the moving edges, and
/// still covers every changed pixel (grow, shrink, fractional edges,
/// past the image edge, the anchor moving, cell size changing).
#[test]
fn dirty_rects_cover_pixelate_drag() {
    let big = FRect { x: 240.0, y: 140.0, w: 960.0, h: 540.0 };
    let mut app = annotated(theme::DARK, big);
    settled(&mut app);
    let set = |app: &mut App, r: FRect, cell: f32| {
        let e = edit_of(app);
        e.interact = Interact::Drawing { start: Pt::new(r.x, r.y) };
        e.draft = Some(Obj::Pixelate { r, cell });
    };
    let r0 = FRect { x: 180.0, y: 100.0, w: 700.0, h: 500.0 };
    assert_dirty_covers(&mut app, "start", |a| set(a, r0, 12.0));
    let f = assert_dirty_covers(&mut app, "grow", |a| set(a, FRect { w: 706.0, h: 503.0, ..r0 }, 12.0));
    assert!(f < 0.1, "grow repaints the edges only: {f}");
    let f = assert_dirty_covers(&mut app, "shrink", |a| set(a, FRect { w: 650.5, h: 470.25, ..r0 }, 12.0));
    assert!(f < 0.1, "shrink repaints the edges only: {f}");
    assert_dirty_covers(&mut app, "fractional", |a| set(a, FRect { x: 180.4, y: 100.6, w: 651.0, h: 471.0 }, 12.0));
    assert_dirty_covers(&mut app, "past the edge", |a| set(a, FRect { x: 180.0, y: 100.0, w: 1400.0, h: 900.0 }, 12.0));
    assert_dirty_covers(&mut app, "back", |a| set(a, FRect { w: 1300.0, h: 820.0, ..r0 }, 12.0));
    assert_dirty_covers(&mut app, "anchor moves", |a| set(a, FRect { x: 150.0, y: 90.0, w: 730.0, h: 510.0 }, 12.0));
    assert_dirty_covers(&mut app, "cell changes", |a| set(a, FRect { x: 150.0, y: 90.0, w: 730.0, h: 510.0 }, 13.0));
    let mut neg = annotated(theme::DARK, big);
    settled(&mut neg);
    assert_dirty_covers(&mut neg, "offscreen start", |a| set(a, FRect { x: -30.5, y: -20.0, w: 300.0, h: 200.0 }, 9.0));
    assert_dirty_covers(&mut neg, "offscreen grow", |a| set(a, FRect { x: -30.5, y: -20.0, w: 340.0, h: 230.0 }, 9.0));
}

/// A blur draft and committed blurs: every changed pixel lies in the
/// dirty rects (a corner drag, the anchor moving, the strength, past
/// the image edge; a committed blur moved, resized, restrengthened,
/// an object under it moved, a text's style changed).
#[test]
fn dirty_rects_cover_blur_edits() {
    use crate::objects::edit as oe;
    let big = FRect { x: 240.0, y: 140.0, w: 960.0, h: 540.0 };
    let mut app = annotated(theme::DARK, big);
    settled(&mut app);
    let set = |app: &mut App, r: FRect, sigma: f32| {
        let e = edit_of(app);
        e.interact = Interact::Drawing { start: Pt::new(r.x, r.y) };
        e.draft = Some(Obj::Blur { r, sigma });
    };
    let r0 = FRect { x: 180.0, y: 100.0, w: 500.0, h: 300.0 };
    assert_dirty_covers(&mut app, "start", |a| set(a, r0, 10.0));
    assert_dirty_covers(&mut app, "grow", |a| set(a, FRect { w: 506.0, h: 303.0, ..r0 }, 10.0));
    assert_dirty_covers(&mut app, "shrink", |a| set(a, FRect { w: 450.5, h: 270.25, ..r0 }, 10.0));
    assert_dirty_covers(&mut app, "anchor moves", |a| set(a, FRect { x: 150.0, y: 90.0, w: 530.0, h: 310.0 }, 10.0));
    assert_dirty_covers(&mut app, "stronger", |a| set(a, FRect { x: 150.0, y: 90.0, w: 530.0, h: 310.0 }, 16.0));
    assert_dirty_covers(&mut app, "past the edge", |a| set(a, FRect { x: 1200.0, y: 700.0, w: 900.0, h: 600.0 }, 16.0));
    let mut app = annotated(theme::DARK, big);
    let e = edit_of(&mut app);
    e.objects.push(Obj::Rect { r: FRect { x: 400.0, y: 300.0, w: 100.0, h: 80.0 }, color: C4::rgb(240, 68, 56), width: 6.0, radius: None });
    e.objects.push(Obj::Blur { r: FRect { x: 350.0, y: 250.0, w: 300.0, h: 200.0 }, sigma: 8.0 });
    e.objects.push(Obj::Text { pos: Pt::new(700.0, 500.0), text: "Plain".into(), color: C4::rgb(240, 68, 56), size: 24.0, fmt: Default::default() });
    e.dirty = true;
    settled(&mut app);
    let n = edit_of(&mut app).objects.len();
    type F = Box<dyn Fn(&mut Vec<Obj>)>;
    let edits: Vec<(&str, F)> = vec![
        ("move blur", Box::new(move |o| oe::translate(&mut o[n - 2], 7.0, 3.0))),
        ("resize blur", Box::new(move |o| oe::map_box(&mut o[n - 2], FRect { x: 357.0, y: 253.0, w: 300.0, h: 200.0 }, FRect { x: 340.0, y: 240.0, w: 260.0, h: 260.0 }))),
        ("blur strength", Box::new(move |o| oe::set_size(&mut o[n - 2], 20.0))),
        ("under the blur", Box::new(move |o| oe::translate(&mut o[n - 3], 30.0, 10.0))),
        ("bold italic", Box::new(move |o| oe::set_fmt(&mut o[n - 1], crate::text::TextFmt { bold: true, italic: true, ..Default::default() }))),
        ("serif underline", Box::new(move |o| oe::set_fmt(&mut o[n - 1], crate::text::TextFmt { family: crate::text::Family::Serif, underline: true, ..Default::default() }))),
    ];
    for (name, f) in edits {
        assert_dirty_covers(&mut app, name, move |app: &mut App| {
            let e = edit_of(app);
            f(&mut e.objects);
            e.dirty = true;
        });
    }
}

/// Selection resizes repaint the moving edges and the ends of the
/// strips that stay, not the whole outline, and still cover every
/// changed pixel (each handle, both directions, tiny selections, the
/// image edge, a hot handle).
#[test]
fn dirty_rects_cover_selection_resizes() {
    let big = FRect { x: 240.0, y: 140.0, w: 960.0, h: 540.0 };
    let mut app = annotated(theme::DARK, big);
    settled(&mut app);
    let set = |r: FRect| {
        move |app: &mut App| {
            let e = edit_of(app);
            e.interact = Interact::Resize { handle: Handle::SE, orig: big, aspect: 1.0 };
            e.sel = Some(r);
        }
    };
    assert_dirty_covers(&mut app, "start", set(big));
    let se = FRect { w: big.w + 3.0, h: big.h + 1.0, ..big };
    assert_dirty_covers(&mut app, "se", set(se));
    // The middle of the top and left edges stays.
    let rects = {
        let prev = edit_of(&mut app).scene.clone().unwrap();
        set(FRect { w: se.w + 3.0, h: se.h + 1.0, ..se })(&mut app);
        let _ = app.frame();
        edit_of(&mut app).dirty_rects(Some(&prev))
    };
    for (x, y) in [(big.x + big.w * 0.3, big.y), (big.x, big.y + big.h * 0.3)] {
        assert!(!rects.iter().any(|r| r.contains_px(x as i32, y as i32)), "({x}, {y}) repainted: {rects:?}");
    }
    let steps = [
        ("nw", FRect { x: big.x - 4.0, y: big.y - 2.0, w: big.w + 4.0, h: big.h + 2.0 }),
        ("nw back", FRect { x: big.x + 5.0, y: big.y + 3.0, w: big.w - 5.0, h: big.h - 3.0 }),
        ("e", FRect { x: big.x + 5.0, y: big.y + 3.0, w: big.w + 40.0, h: big.h - 3.0 }),
        ("s", FRect { x: big.x + 5.0, y: big.y + 3.0, w: big.w + 40.0, h: big.h - 60.0 }),
        ("w", FRect { x: big.x - 30.0, y: big.y + 3.0, w: big.w + 75.0, h: big.h - 60.0 }),
        ("n", FRect { x: big.x - 30.0, y: big.y - 50.0, w: big.w + 75.0, h: big.h - 7.0 }),
        ("thin", FRect { x: 400.0, y: 300.0, w: 3.0, h: 200.0 }),
        ("tiny", FRect { x: 400.0, y: 300.0, w: 3.0, h: 2.0 }),
        ("tiny grows", FRect { x: 400.0, y: 300.0, w: 9.0, h: 7.0 }),
        ("flat", FRect { x: 400.0, y: 300.0, w: 300.0, h: 4.0 }),
        ("to the edge", FRect { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 }),
        ("off the edge", FRect { x: 0.0, y: 0.0, w: 1200.0, h: 900.0 }),
        ("back", se),
    ];
    for (name, r) in steps {
        assert_dirty_covers(&mut app, name, set(r));
    }
    assert_dirty_covers(&mut app, "hot", |app| edit_of(app).hot_handle = Some(4));
    assert_dirty_covers(&mut app, "hot resize", set(FRect { w: se.w + 7.0, ..se }));
    assert_dirty_covers(&mut app, "cold resize", |app| {
        set(FRect { w: se.w + 9.0, ..se })(app);
        edit_of(app).hot_handle = None;
    });
}

#[test]
fn dirty_rects_cover_every_changed_pixel() {
    let big = FRect { x: 240.0, y: 140.0, w: 960.0, h: 540.0 };
    let mut app = annotated(theme::DARK, big);
    settled(&mut app);
    let small = |f: f64, name: &str| assert!(f < 0.5, "{name}: dirty area {f}");

    let f = assert_dirty_covers(&mut app, "drag", |app| {
        let e = edit_of(app);
        e.interact = Interact::MoveSel { start: Pt::new(0.0, 0.0), orig: big };
        e.sel = Some(FRect { x: big.x + 13.0, y: big.y + 7.0, ..big });
    });
    small(f, "drag");
    let f = assert_dirty_covers(&mut app, "resize", |app| {
        let e = edit_of(app);
        e.sel = Some(FRect { x: big.x + 13.0, y: big.y + 7.0, w: big.w + 20.0, h: big.h - 5.0 });
    });
    small(f, "resize");
    assert_dirty_covers(&mut app, "drop", |app| {
        let e = edit_of(app);
        e.interact = Interact::None;
        e.sel = Some(big);
    });
    snap_all(&mut app);
    let f = assert_dirty_covers(&mut app, "hover", |app| {
        let e = edit_of(app);
        e.hover = Some(2);
        e.hover_at = Instant::now();
        e.mo.hover = mid(1.0);
    });
    small(f, "hover");
    let f = assert_dirty_covers(&mut app, "hover settles", snap_all);
    small(f, "hover settles");
    let f = assert_dirty_covers(&mut app, "tooltip appears", |app| {
        edit_of(app).hover_at = Instant::now() - Duration::from_secs(2);
    });
    small(f, "tooltip");
    let f = assert_dirty_covers(&mut app, "hover moves", |app| edit_of(app).hover = Some(5));
    small(f, "hover moves");
    assert_dirty_covers(&mut app, "hover leaves", |app| edit_of(app).hover = None);
    assert_dirty_covers(&mut app, "hot handle", |app| edit_of(app).hot_handle = Some(4));
    assert_dirty_covers(&mut app, "pressed", |app| edit_of(app).pressed = Some(6));
    let f = assert_dirty_covers(&mut app, "palette opens", |app| edit_of(app).palette_open = true);
    small(f, "palette");
    assert_dirty_covers(&mut app, "palette fades in", snap_all);
    assert_dirty_covers(&mut app, "palette closes", |app| edit_of(app).palette_open = false);
    let f = assert_dirty_covers(&mut app, "toast set", |app| {
        edit_of(app).notice = Some(Toast::new("Size 5", ToastKind::Info));
    });
    small(f, "toast");
    assert_dirty_covers(&mut app, "toast steady", |app| {
        edit_of(app).notice.as_mut().unwrap().at = Instant::now() - Duration::from_millis(500);
    });
    assert_dirty_covers(&mut app, "toast fade frame", |app| {
        edit_of(app).notice.as_mut().unwrap().at = Instant::now() - Duration::from_millis(1650);
    });
    assert_dirty_covers(&mut app, "toast cleared", |app| edit_of(app).notice = None);
    assert_dirty_covers(&mut app, "app toast", |app| {
        let mut t = Toast::new("Saved Screenshot.png", ToastKind::Success);
        t.at = Instant::now() - Duration::from_millis(500);
        app.notice = Some(t);
    });
    assert_dirty_covers(&mut app, "app toast cleared", |app| app.notice = None);
    let f = assert_dirty_covers(&mut app, "tool switch", |app| edit_of(app).tool = Some(Tool::Rect));
    small(f, "tool");
    let f = assert_dirty_covers(&mut app, "draft", |app| {
        let e = edit_of(app);
        e.interact = Interact::Drawing { start: Pt::new(300.0, 200.0) };
        e.draft = e.make_draft(Tool::Rect, Pt::new(300.0, 200.0), Pt::new(420.0, 260.0));
    });
    small(f, "draft");
    assert_dirty_covers(&mut app, "draft grows", |app| {
        let e = edit_of(app);
        e.draft = e.make_draft(Tool::Rect, Pt::new(300.0, 200.0), Pt::new(520.0, 330.0));
    });
    let f = assert_dirty_covers(&mut app, "commit", |app| end_interaction(edit_of(app)));
    small(f, "commit");
    assert_dirty_covers(&mut app, "pixelate commit", |app| {
        edit_of(app).commit_object(Obj::Pixelate { r: FRect { x: 150.0, y: 100.0, w: 260.0, h: 200.0 }, cell: 12.0 });
    });
    let f = assert_dirty_covers(&mut app, "undo", |app| edit_of(app).undo());
    small(f, "undo");
    assert_dirty_covers(&mut app, "undo again", |app| edit_of(app).undo());
    assert_dirty_covers(&mut app, "redo", |app| edit_of(app).redo());
    assert_dirty_covers(&mut app, "text draft", |app| {
        let e = edit_of(app);
        e.tool = Some(Tool::Text);
        e.text = Some(TextDraft { pos: Pt::new(500.0, 400.0), text: "Hi".into(), caret: 2, at: Instant::now() });
    });
    let f = assert_dirty_covers(&mut app, "caret blink", |app| {
        edit_of(app).text.as_mut().unwrap().at = Instant::now() - Duration::from_millis(600);
    });
    small(f, "caret");
    assert_dirty_covers(&mut app, "typing", |app| {
        let td = edit_of(app).text.as_mut().unwrap();
        td.text.push_str(" there");
        td.caret = td.text.len();
        td.at = Instant::now();
    });
    assert_dirty_covers(&mut app, "fractional sel", |app| {
        edit_of(app).sel = Some(FRect { x: 240.5, y: 140.0, w: 960.0, h: 540.0 });
    });

    // No selection yet: hint, then the first selection appears.
    let mut app = preview_app(theme::DARK, None);
    settled(&mut app);
    assert_dirty_covers(&mut app, "first selection", |app| {
        let e = edit_of(app);
        e.interact = Interact::NewSel { anchor: Pt::new(100.0, 100.0), moved: true };
        e.sel = Some(FRect { x: 100.0, y: 100.0, w: 50.0, h: 40.0 });
    });
    assert_dirty_covers(&mut app, "hint fades", snap_all);
    let f = assert_dirty_covers(&mut app, "sel grows", |app| {
        edit_of(app).sel = Some(FRect { x: 100.0, y: 100.0, w: 90.0, h: 70.0 });
    });
    small(f, "sel grows");
    assert_dirty_covers(&mut app, "dim fade", |app| edit_of(app).mo.dim = mid(1.0));
}

/// Video mode: on and off, a source, the meter's bars, a row hovered,
/// the format, the list, the grip hint: every changed pixel lies in
/// the dirty rects, and a meter tick repaints only a little.
#[test]
fn dirty_rects_cover_video_mode() {
    let big = FRect { x: 240.0, y: 140.0, w: 960.0, h: 540.0 };
    let mut app = annotated(theme::DARK, big);
    settled(&mut app);
    assert_dirty_covers(&mut app, "video on", |a| edit_of(a).set_video(true));
    snap_all(&mut app);
    assert_dirty_covers(&mut app, "settled", snap_all);
    assert_dirty_covers(&mut app, "mic on", |a| {
        let e = edit_of(a);
        e.rec.opts.mic = true;
        e.rec.meter = Some(rec_ui::meter::MicMeter::open(""));
    });
    let f = assert_dirty_covers(&mut app, "meter tick", |a| edit_of(a).rec.bars = (5, false));
    assert!(f < 0.01, "meter damage was {f} of the display");
    assert_dirty_covers(&mut app, "clipping", |a| edit_of(a).rec.bars = (7, true));
    let f = assert_dirty_covers(&mut app, "row hover", |a| {
        let e = edit_of(a);
        e.hover = e.toolbar.as_ref().and_then(|t| t.items.iter().position(|i| matches!(i.kind, toolbar::Kind::Switch { act: Act::RecMic, .. })));
        e.hover_at = Instant::now() - Duration::from_secs(2);
    });
    assert!(f < 0.03, "hover damage was {f} of the display");
    assert_dirty_covers(&mut app, "source", |a| edit_of(a).rec.source = rec_ui::RecSource::Screen);
    assert_dirty_covers(&mut app, "gif", |a| edit_of(a).rec.opts.format = crate::rec::RecFormat::Gif);
    assert_dirty_covers(&mut app, "list", |a| {
        let e = edit_of(a);
        e.rec.opts.format = crate::rec::RecFormat::Mp4;
        e.rec.load_devs();
        e.rec.dev_open = Some(Dev::Mic);
    });
    assert_dirty_covers(&mut app, "grip", |a| edit_of(a).rec.grip = Some(FRect { x: 264.0, y: 496.0, w: 160.0, h: 160.0 }));
    assert_dirty_covers(&mut app, "grip moves", |a| edit_of(a).rec.grip = Some(FRect { x: 1016.0, y: 496.0, w: 160.0, h: 160.0 }));
    assert_dirty_covers(&mut app, "selection moves", |a| edit_of(a).sel = Some(FRect { x: 250.0, y: 150.0, ..big }));
    assert_dirty_covers(&mut app, "video off", |a| edit_of(a).set_video(false));
}

/// The estimate toast never sits on the panel: it moves to the top of
/// the monitor when the panel is at the bottom.
/// Video mode needs recording (`rec_ui::supported`: not on macOS in tests).
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn estimate_toast_keeps_off_the_panel() {
    for sel in [FRect { x: 240.0, y: 110.0, w: 960.0, h: 420.0 }, FRect { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 }, FRect { x: 300.0, y: 200.0, w: 400.0, h: 200.0 }] {
        let mut app = preview_app(theme::DARK, Some(sel));
        edit_of(&mut app).set_video(true);
        settled(&mut app);
        let e = edit_of(&mut app);
        let sc = e.scene.as_ref().unwrap();
        let t = sc.toast.as_ref().expect("the estimate");
        let ui = chrome::Ui { th: &sc.th, s: sc.s, font: e.ui_font };
        let r = chrome::toast_panel(&ui, &t.text, t.area, 1.0);
        let p = e.toolbar.as_ref().unwrap().bar;
        assert!(!(r.x < p.x1() && p.x < r.x1() && r.y < p.y1() && p.y < r.y1()), "{sel:?}: toast {r:?} on the panel {p:?}");
    }
}

/// Every pixel the chrome and draft change over the bare backdrop lies
/// inside `chrome_rects`.
#[test]
fn chrome_rects_bound_the_chrome() {
    for (name, mut app) in tiling_states() {
        let want = settled(&mut app);
        let e = edit_of(&mut app);
        let sc = e.scene.as_ref().unwrap();
        let size = sc.size;
        let mut bg = PixBuf::new(size.0, size.1);
        let bd = PixBufBackdrop { img: e.composed(), dim: e.th.dim };
        compose::backdrop_rect(sc.sel, size, sc.dim_alpha, compose::PxRect::image(size), &bd, bg.as_raw_mut(), Order::Rgba);
        let rects = e.chrome_rects();
        for y in 0..size.1 {
            for x in 0..size.0 {
                if bg.get_pixel(x, y) != want.get_pixel(x, y) {
                    assert!(rects.iter().any(|r| r.contains_px(x as i32, y as i32)), "{name}: ({x}, {y})");
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn still_selection_sleeps_but_pending_work_ticks() {
    let mut a = preview_app(theme::DARK, Some(FRect { x: 70., y: 80., w: 600., h: 400. }));
    edit_of(&mut a).assist.dismiss_hint(Instant::now());
    settled(&mut a);
    assert!(!a.needs_timer());
    edit_of(&mut a).pending.set("tool_arrow_size".into(), Some("4".into()), Instant::now());
    assert!(a.needs_timer());
    a.st = State::Hidden;
    assert!(!a.needs_timer());
    a.notice = Some(Toast::new("Ready", ToastKind::Info));
    assert!(a.needs_timer());
}

#[cfg(target_os = "macos")]
#[test]
fn mac_overlay_matches_full_render_during_edits_and_undo() {
    let sel = FRect { x: 80., y: 60., w: 920., h: 600. };
    let mut a = preview_app(theme::DARK, Some(sel));
    let size = edit_of(&mut a).shot.size;
    let check = |a: &mut App| {
        a.paint_overlay();
        let e = edit_of(a);
        let bd = PixBufBackdrop { img: e.composed(), dim: e.th.dim };
        let mut full = PixBuf::new(size.0, size.1);
        e.compose_rect(compose::PxRect::image(size), &bd, full.as_raw_mut(), Order::Rgba);
        wind::assert_display_matches(&full);
    };
    settled(&mut a);
    wind::with_test_display(size, || {
        check(&mut a);
        for (tool, x, y) in [(Tool::NumberedRect, 220, 205), (Tool::Pixelate, 640, 445), (Tool::Blur, 710, 190)] {
            let e = edit_of(&mut a);
            e.tool = Some(tool);
            let count = e.objects.len();
            a.on_event(Ev::Down { x, y });
            for (x, y) in [(253, 250), (261, 268), (533, 358), (492, 321)] {
                a.on_event(Ev::Move { x, y });
                check(&mut a);
            }
            a.on_event(Ev::Up { x: 492, y: 321 });
            check(&mut a);
            assert_eq!(edit_of(&mut a).objects.len(), count + 1, "{tool:?}");
            edit_of(&mut a).undo();
            check(&mut a);
            edit_of(&mut a).redo();
            check(&mut a);
        }
    });
}

// Synthetic 4K desktop, no display or clipboard access.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "benchmark; run in release"]
fn perf_mac_overlay_bench() {
    const W: u32 = 3840;
    const H: u32 = 2160;
    for (name, mag, step) in [("select", false, false), ("magnifier", true, false), ("numbered", false, true)] {
        let shot = Shot { origin: (0, 0), size: (W, H), scale: 1.5,
            image: PixBuf::from_pixel(W, H, [64, 90, 110, 255]), monitors: vec![(0, 0, W, H)] };
        let sel = step.then_some(FRect { x: 200., y: 120., w: 2300., h: 1500. });
        let mut a = preview_app_with(theme::DARK, sel, shot);
        let e = edit_of(&mut a);
        e.cfg.magnifier = mag;
        e.assist.dismiss_hint(Instant::now());
        if step { e.tool = Some(Tool::NumberedRect); }
        a.on_event(Ev::Down { x: 400, y: 300 });
        a.on_event(Ev::Move { x: 500, y: 400 });
        settled(&mut a);
        wind::with_test_display((W, H), || {
            a.paint_overlay();
            let mut times = Vec::new();
            for i in 1..=120 {
                let _pool = crate::macos_objc::Pool::new();
                let t = Instant::now();
                a.on_event(Ev::Move { x: 500 + i * 7, y: 400 + i * 4 });
                a.paint_overlay();
                times.push(t.elapsed());
            }
            times.sort_unstable();
            println!("BENCH 4K {name} median {:?}, p90 {:?}", times[60], times[108]);
        });
    }
}

/// Release-mode frame cost at 5120x1440 (states A-D of the perf report).
/// `cargo test --release perf_frame_bench -- --ignored --nocapture`
#[test]
#[ignore = "benchmark; run in release"]
fn perf_frame_bench() {
    let (w, h) = (5120u32, 1440u32);
    let src = synthetic_shot();
    let mut img = PixBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let i = (y as usize * w as usize + x as usize) * 4;
            let j = ((y % src.size.1) as usize * src.size.0 as usize + (x % src.size.0) as usize) * 4;
            img.as_raw_mut()[i..i + 4].copy_from_slice(&src.image.as_raw()[j..j + 4]);
        }
    }
    let shot = Shot { origin: (0, 0), size: (w, h), scale: 1.0, image: img, monitors: vec![(0, 0, w, h)] };
    let sel = FRect { x: 1000.0, y: 200.0, w: 2000.0, h: 900.0 };
    let median = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2]
    };
    for (name, s, drag, pal) in [
        ("A no sel, hint", None, false, false),
        ("B sel 2000x900 + toolbar", Some(sel), false, false),
        ("C dragging NewSel", Some(sel), true, false),
        ("D palette open", Some(sel), false, true),
    ] {
        let mut app = preview_app_with(theme::DARK, s, Shot { image: shot.image.clone(), monitors: shot.monitors.clone(), ..shot });
        {
            let e = edit_of(&mut app);
            e.palette_open = pal;
            if drag {
                e.interact = Interact::NewSel { anchor: Pt::new(sel.x, sel.y), moved: true };
            }
        }
        for _ in 0..2 {
            let _ = app.frame();
            let e = edit_of(&mut app);
            for t in [&mut e.mo.dim, &mut e.mo.bar, &mut e.mo.pop, &mut e.mo.hint, &mut e.mo.hover] {
                t.snap(t.target());
            }
        }
        let (mut tf, mut tp) = (Vec::new(), Vec::new());
        for _ in 0..30 {
            let t0 = Instant::now();
            let fb = app.frame().expect("frame");
            let t1 = Instant::now();
            bench_present_prep(fb);
            let t2 = Instant::now();
            std::hint::black_box(&*fb);
            tf.push((t1 - t0).as_secs_f64() * 1000.0);
            tp.push((t2 - t1).as_secs_f64() * 1000.0);
        }
        let (f, p) = (median(tf), median(tp));
        println!("BENCH {name}: frame {f:.2} ms, present prep {p:.2} ms, sum {:.2} ms", f + p);
    }
}

/// What `wind::imp::present` does before StretchDIBits.
fn bench_present_prep(fb: &mut PixBuf) {
    #[cfg(windows)]
    crate::wind::swap_rb(fb.as_raw_mut());
    #[cfg(not(windows))]
    let _ = fb;
}

#[cfg(windows)]
mod gdi_path;

/// Isolate steady-state hover and tool changes from screen acquisition.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "benchmark; run in release"]
fn perf_mac_rail_bench() {
    let (w, h) = (3840, 2160);
    let shot = Shot { origin: (0, 0), size: (w, h), scale: 2.,
        image: PixBuf::from_pixel(w, h, [57, 136, 174, 255]), monitors: vec![(0, 0, w, h)] };
    let mut a = preview_app_with(theme::DARK, Some(FRect { x: 500., y: 300., w: 2016., h: 1180. }), shot);
    edit_of(&mut a).assist.dismiss_hint(Instant::now());
    settled(&mut a);
    let points = [Tool::NumberedRect, Tool::Arrow, Tool::Path].map(|tool| {
        let r = control_rect(&mut a, Act::Tool(tool)).unwrap();
        ((r.x + r.w / 2.) as i32, (r.y + r.h / 2.) as i32)
    });
    wind::with_test_display((w, h), || {
        a.paint_overlay();
        for action in ["hover", "switch"] {
            let mut times = Vec::new();
            for i in 0..126 {
                let _pool = crate::macos_objc::Pool::new();
                let (x, y) = points[i % points.len()];
                let start = Instant::now();
                a.on_event(Ev::Move { x, y });
                if action == "switch" { click(&mut a, x, y); }
                snap_all(&mut a);
                a.paint_overlay();
                if i >= 6 { times.push(start.elapsed()); }
            }
            times.sort_unstable();
            println!("BENCH 4K {action} median {:?}, p90 {:?}", times[60], times[108]);
        }
    });
}
