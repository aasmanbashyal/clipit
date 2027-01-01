//! macOS overlay: one borderless NSWindow per display and a Cocoa
//! event loop. The hidden daemon sleeps until AppKit or a producer wakes
//! it. Active windows keep their own animation deadlines.
//! Also the decorated `run_window` (titled NSWindow, main thread only).

use super::*;

use crate::capture::{CGPoint, CGRect, CGSize, IRect, Shot};
use core::ffi::{c_char, c_void, CStr};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use crate::macos_image::{Image, RGBX};
use crate::macos_objc::Pool;
use crate::editor::PxRect;
use std::sync::Arc;
use std::time::{Duration, Instant};

// --- frameworks -----------------------------------------------------------

// AppKit/Foundation/QuartzCore are used only for Objective-C classes (every
// call goes through objc_msgSend); an item-less extern block still emits its
// -framework flag at link time, and the frameworks must be loaded at process
// start so the classes exist before `main`.
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    static NSDefaultRunLoopMode: *mut c_void;
}

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowLevelForKey(key: i32) -> i32;
    fn CGEventSourceFlagsState(state_id: u32) -> u64;
    #[cfg(test)]
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    #[cfg(test)]
    fn CGColorSpaceRelease(space: *mut c_void);
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> usize;
    fn objc_allocateClassPair(
        superclass: *mut c_void,
        name: *const c_char,
        extra_bytes: usize,
    ) -> *mut c_void;
    fn objc_registerClassPair(class: *mut c_void);
    fn class_addMethod(
        class: *mut c_void,
        sel: usize,
        imp: *const c_void,
        types: *const c_char,
    ) -> i8;
    fn objc_msgSend();
}

// --- objc runtime helpers -------------------------------------------------

/// Look up a class by name (null if the framework owning it never loaded).
pub fn objc_cls(name: &CStr) -> *mut c_void {
    unsafe { objc_getClass(name.as_ptr()) }
}

/// Register or look up a selector; the runtime caches these process-wide.
pub fn objc_sel(name: &CStr) -> usize {
    unsafe { sel_registerName(name.as_ptr()) }
}

/// `+[NSString stringWithUTF8String:]` — autoreleased, so only valid inside
/// an autorelease pool (the pump keeps one alive on every pass).
pub fn ns_string(s: &str) -> *mut c_void {
    unsafe {
        let bytes = std::ffi::CString::new(s).unwrap_or_default();
        let cls = objc_cls(c"NSString");
        msg1(cls, objc_sel(c"stringWithUTF8String:"), bytes.as_ptr())
    }
}

// The C symbol is an untyped variadic-ish function pointer: every call first
// transmutes it to the exact method signature (integer payloads travel in
// registers either way on arm64/x86-64; BOOL reads the low byte, structs
// follow the platform C ABI because the payloads are repr(C)).

pub unsafe fn msg0<R: Copy>(recv: *mut c_void, sel: usize) -> R {
    unsafe {
        let f: unsafe extern "C" fn(*mut c_void, usize) -> R =
            core::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f(recv, sel)
    }
}

pub unsafe fn msg1<A1: Copy, R: Copy>(recv: *mut c_void, sel: usize, a1: A1) -> R {
    unsafe {
        let f: unsafe extern "C" fn(*mut c_void, usize, A1) -> R =
            core::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f(recv, sel, a1)
    }
}

pub unsafe fn msg2<A1: Copy, A2: Copy, R: Copy>(recv: *mut c_void, sel: usize, a1: A1, a2: A2) -> R {
    unsafe {
        let f: unsafe extern "C" fn(*mut c_void, usize, A1, A2) -> R =
            core::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f(recv, sel, a1, a2)
    }
}

pub unsafe fn msg3<A1: Copy, A2: Copy, A3: Copy, R: Copy>(
    recv: *mut c_void,
    sel: usize,
    a1: A1,
    a2: A2,
    a3: A3,
) -> R {
    unsafe {
        let f: unsafe extern "C" fn(*mut c_void, usize, A1, A2, A3) -> R =
            core::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f(recv, sel, a1, a2, a3)
    }
}

pub unsafe fn msg4<A1: Copy, A2: Copy, A3: Copy, A4: Copy, R: Copy>(
    recv: *mut c_void,
    sel: usize,
    a1: A1,
    a2: A2,
    a3: A3,
    a4: A4,
) -> R {
    unsafe {
        let f: unsafe extern "C" fn(*mut c_void, usize, A1, A2, A3, A4) -> R =
            core::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f(recv, sel, a1, a2, a3, a4)
    }
}

// A dispatch block runs inside nextEventMatchingMask, but does not by
// itself return control to the driver. Post a private, process-local event.
const APP_DEFINED: u64 = 15;
const WAKE: i16 = 0x4350;

pub(crate) fn wake() {
    if MAIN_WINDOW.load(Ordering::Acquire) != 0 {
        crate::macos_objc::on_main(core::ptr::null_mut(), post_wake);
    }
}

extern "C" fn post_wake(_: *mut c_void) {
    unsafe {
        let _pool = Pool::new();
        let event: unsafe extern "C" fn(
            *mut c_void, usize, u64, CGPoint, u64, f64, isize, *mut c_void, i16, isize, isize,
        ) -> *mut c_void = core::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let ev = event(
            objc_cls(c"NSEvent"),
            objc_sel(c"otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:"),
            APP_DEFINED, CGPoint::default(), 0, 0.0, 0, core::ptr::null_mut(), WAKE, 0, 0,
        );
        if !ev.is_null() {
            let app: *mut c_void = msg0(objc_cls(c"NSApplication"), objc_sel(c"sharedApplication"));
            let _: () = msg2(app, objc_sel(c"postEvent:atStart:"), ev, 0i8);
        }
    }
}

/// Wait for the first event, then drain without allocating a date per event.
fn next_event(app: *mut c_void, first: &mut bool, deadline: Option<Instant>) -> *mut c_void {
    unsafe {
        let until: *mut c_void = if !std::mem::take(first) {
            core::ptr::null_mut()
        } else if let Some(t) = deadline {
            let wait = t.saturating_duration_since(Instant::now()).as_secs_f64();
            msg1(objc_cls(c"NSDate"), objc_sel(c"dateWithTimeIntervalSinceNow:"), wait)
        } else {
            msg0(objc_cls(c"NSDate"), objc_sel(c"distantFuture"))
        };
        msg4(app, objc_sel(c"nextEventMatchingMask:untilDate:inMode:dequeue:"),
            u64::MAX, until, NSDefaultRunLoopMode, 1i8)
    }
}

/// Live modifier state via `CGEventSourceFlagsState` (session-state flags:
/// Shift 1<<17, Control 1<<18, Option 1<<19, Command 1<<20). `Mods` has no
/// meta field, so Command is folded into `ctrl`.
pub fn current_mods() -> Mods {
    mods_of(unsafe { CGEventSourceFlagsState(1) })
}

thread_local! {
    static KEY_FLAGS: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn global_ctrl_meta(ctrl: bool) -> (bool, bool) {
    let flags = KEY_FLAGS.get();
    let cmd = flags & (1 << 20) != 0;
    (if cmd { flags & (1 << 18) != 0 } else { ctrl }, cmd)
}

// --- process-wide state ---------------------------------------------------

/// Set by `close` (always inside a driver callback on the pump thread; an
/// atomic also makes a cross-thread close safe, like wind_linux's).
static QUIT: AtomicBool = AtomicBool::new(false);
/// Set by `invalidate`/`show_overlay`, consumed once per loop pass.
static PRESENT: AtomicBool = AtomicBool::new(false);
/// The overlay's persistent key window (0 = none); read by `capture_macos`.
pub static MAIN_WINDOW: AtomicUsize = AtomicUsize::new(0);
/// NSWindowCollectionBehavior of the overlay and the recording windows:
/// CanJoinAllSpaces (1 << 0) | Stationary (1 << 4) | IgnoresCycle (1 << 6)
/// | FullScreenAuxiliary (1 << 8).
const COLLECT_OVERLAY: u64 = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);

/// Cached overlay class (NSWindow subclass), created on first use.
static OVERLAY_CLASS: AtomicUsize = AtomicUsize::new(0);

/// The part of the editor image displayed by one window. All displays
/// share the shot's pixel grid, including a 1x display beside a Retina one.
#[derive(Clone, Copy)]
struct Viewport {
    rect: IRect,
    scale: f64,
}

impl Viewport {
    /// Only native window placement needs the global origin of the shot.
    fn frame(self, origin: (i32, i32), main_height: f64) -> CGRect {
        let (x, y, w, h) = self.rect;
        let global = (origin.0 + x, origin.1 + y, w, h);
        let (x, y, width, height) = crate::capture::pts::rect_pt(global, self.scale);
        CGRect {
            origin: CGPoint { x, y: main_height - y - height },
            size: CGSize { width, height },
        }
    }

    /// AppKit supplies window-local points from the bottom left. The
    /// editor expects pixels from the top left of the captured image.
    fn client_pos(self, p: CGPoint) -> (i32, i32) {
        let (x, y, _, h) = self.rect;
        let px = f64::from(x) + p.x * self.scale;
        let py = f64::from(y) + f64::from(h) - p.y * self.scale;
        (px.round() as i32, py.round() as i32)
    }

    fn bounds(self) -> PxRect {
        let (x, y, w, h) = self.rect;
        PxRect::new(x, y, x + w as i32, y + h as i32)
    }

    /// Each layer is positioned in its own window's bottom-left coordinates.
    fn tile_frame(self, rect: PxRect) -> CGRect {
        let v = self.bounds();
        CGRect {
            origin: CGPoint {
                x: f64::from(rect.x0 - v.x0) / self.scale,
                y: f64::from(v.y1 - rect.y1) / self.scale,
            },
            size: CGSize {
                width: f64::from(rect.w()) / self.scale,
                height: f64::from(rect.h()) / self.scale,
            },
        }
    }
}

struct Overlay {
    window: *mut c_void,
    viewport: Viewport,
    root: *mut c_void, // the content view owns this layer
    tiles: Vec<Tile>,
}

std::thread_local! {
    /// Visible windows on the pump thread. The pump owns MAIN_WINDOW,
    /// and the other windows live only until the overlay is hidden.
    static OVERLAYS: RefCell<Vec<Overlay>> = const { RefCell::new(Vec::new()) };
}

// --- public API -----------------------------------------------------------

/// Whether `hwnd` is the running overlay's window (not 0, not stale).
fn is_overlay(hwnd: Hwnd) -> bool {
    hwnd.0 != 0 && MAIN_WINDOW.load(Ordering::SeqCst) == hwnd.0
}

/// Ask for a repaint of the window's client area. An unknown or stale
/// handle is a no-op.
pub fn invalidate(hwnd: Hwnd) {
    if !with_slot(hwnd, |s| s.present = true) && is_overlay(hwnd)
        && !PRESENT.swap(true, Ordering::SeqCst) && !crate::macos_objc::is_main_thread()
    {
        wake();
    }
}

/// The event loops read `tick_ms(win)` each pass; nothing to re-arm.
pub fn retime(_hwnd: Hwnd, _ms: u64) {}

/// The shared window lifecycle test uses a single, synthetic surface.
#[cfg(test)]
pub fn show_at(hwnd: Hwnd, x: i32, y: i32, w: i32, h: i32) {
    let size = (w as u32, h as u32);
    let shot = Shot {
        origin: (x, y),
        size,
        scale: crate::capture::backing() as f32,
        image: PixBuf::default(),
        monitors: vec![(0, 0, size.0, size.1)],
    };
    show_overlay(hwnd, &shot, (0, 0));
}

/// With separate Spaces, macOS clips a spanning window to one display.
/// Use the same monitor rectangles for placement, painting and input.
pub fn show_overlay(hwnd: Hwnd, shot: &Shot, active: (i32, i32)) {
    if !is_overlay(hwnd) {
        return;
    }
    hide(hwnd);
    let main_height = crate::capture::main_display_height();
    let key = shot.monitors.iter().position(|r| (r.0, r.1) == active).unwrap_or(0);
    let mut windows = Vec::with_capacity(shot.monitors.len());
    unsafe {
        for (i, &rect) in shot.monitors.iter().enumerate() {
            let window = if i == key { hwnd.0 as *mut c_void } else { create_window(false) };
            if window.is_null() {
                eprintln!("failed to create overlay window for display {i}");
                continue;
            }
            let viewport = Viewport { rect, scale: f64::from(shot.scale) };
            let frame = viewport.frame(shot.origin, main_height);
            let _: () = msg2(window, objc_sel(c"setFrame:display:"), frame, 0i8);
            if i != key {
                let _: () = msg1(window, objc_sel(c"orderFront:"), core::ptr::null_mut::<c_void>());
            }
            let view: *mut c_void = msg0(window, objc_sel(c"contentView"));
            let root = msg0(view, objc_sel(c"layer"));
            windows.push(Overlay { window, viewport, root, tiles: tiles(viewport.bounds()) });
        }
    }
    OVERLAYS.set(windows);
    crate::capture::focus_our_window();
    PRESENT.store(true, Ordering::SeqCst);
}

pub fn hide(hwnd: Hwnd) {
    if !is_overlay(hwnd) {
        return;
    }
    for Overlay { window, root, .. } in OVERLAYS.take() {
        unsafe {
            let _: () = msg1(window, objc_sel(c"orderOut:"), core::ptr::null_mut::<c_void>());
            if window as usize != hwnd.0 {
                let _: () = msg0(window, objc_sel(c"close"));
                let _: () = msg0(window, objc_sel(c"release"));
            } else {
                // This window can be reused on a different display. Never
                // flash the previous screenshot while awaiting the first frame.
                let _: () = msg1(root, objc_sel(c"setSublayers:"), core::ptr::null_mut::<c_void>());
            }
        }
    }
}

/// Never destroy the window from here: callers run inside driver callbacks
/// on the pump thread, exactly like `DestroyWindow` on Win32 (whose effect
/// is also deferred until the current dispatch returns). An unknown or
/// stale handle is a no-op.
pub fn close(hwnd: Hwnd) {
    if !with_slot(hwnd, |s| s.quit = true) && is_overlay(hwnd) {
        QUIT.store(true, Ordering::SeqCst);
        if !crate::macos_objc::is_main_thread() {
            wake();
        }
    }
}

/// Activation policy + `finishLaunching`, once per process whichever of
/// the overlay and `run_window` comes first. Accessory policy: no Dock
/// tile, no menu bar (the overlay is the whole UI; activation still works
/// for a borderless window).
unsafe fn launch_app(app: *mut c_void) {
    static LAUNCHED: std::sync::Once = std::sync::Once::new();
    LAUNCHED.call_once(|| unsafe {
        let _: () = msg1(app, objc_sel(c"setActivationPolicy:"), 1i64);
        let _: () = msg0(app, objc_sel(c"finishLaunching"));
    });
}

/// Create the (initially hidden) overlay and pump messages until quit.
/// Returns when the window is destroyed.
pub fn run(driver: &mut dyn Driver) -> i32 {
    QUIT.store(false, Ordering::SeqCst);
    PRESENT.store(false, Ordering::SeqCst);
    // Outer pool: setup and teardown autoreleased objects (the loop below
    // keeps its own per pass). Drops on every return path.
    let pool = Pool::new();
    let code = pump_loop(driver);
    drop(pool);
    code
}

// --- pump -----------------------------------------------------------------

fn pump_loop(driver: &mut dyn Driver) -> i32 {
    unsafe {
        let app_cls = objc_cls(c"NSApplication");
        if app_cls.is_null() {
            eprintln!("failed to load AppKit (NSApplication missing)");
            return 1;
        }
        let app: *mut c_void = msg0(app_cls, objc_sel(c"sharedApplication"));
        if app.is_null() {
            eprintln!("failed to create NSApplication");
            return 1;
        }
        launch_app(app);
        let window = create_window(true);
        if window.is_null() {
            eprintln!("failed to create overlay window");
            return 1;
        }
        MAIN_WINDOW.store(window as usize, Ordering::SeqCst);
        driver.on_create(Hwnd(window as usize));

        let mut cursor: Option<Cursor> = None;
        let mut key: Option<bool> = None;
        let me = Hwnd(window as usize);
        let mut last_tick = Instant::now();
        while !QUIT.load(Ordering::SeqCst) {
            let _pool = Pool::new();
            let tick = driver.needs_timer().then(|| last_tick + Duration::from_millis(tick_ms(me)));
            let deadline = tick.into_iter().chain(crate::notice::deadline(last_tick)).min();
            let mut first = !PRESENT.load(Ordering::SeqCst);
            let mut repaint = false;
            let mut wake = false;
            while !QUIT.load(Ordering::SeqCst) {
                let ev = next_event(app, &mut first, deadline);
                if ev.is_null() {
                    break;
                }
                if (msg0::<u64>(ev, objc_sel(c"type")) == APP_DEFINED
                    && msg0::<i16>(ev, objc_sel(c"subtype")) == WAKE) || aux_event(ev)
                {
                    // Consume commands and panel input before blocking again.
                    wake = true;
                    continue;
                }
                // AppKit dispatches system-defined hotkeys and status-bar
                // clicks when they are dequeued during the blocking wait.
                let target: *mut c_void = msg0(ev, objc_sel(c"window"));
                // Drop the borrow before dispatch: the event may hide all
                // the windows or start a new capture.
                let viewport = OVERLAYS.with_borrow(|windows| {
                    windows.iter().find(|o| o.window == target).map(|o| o.viewport)
                });
                let Some(viewport) = viewport else {
                    let _: () = msg1(app, objc_sel(c"sendEvent:"), ev);
                    continue;
                };
                if dispatch_nsevent(ev, driver, viewport) {
                    repaint = true;
                }
            }
            if !QUIT.load(Ordering::SeqCst) && (wake || deadline.is_some_and(|d| Instant::now() >= d)) {
                last_tick = Instant::now();
                repaint |= driver.on_event(Ev::Timer);
            }
            repaint |= PRESENT.swap(false, Ordering::SeqCst);
            if repaint && !QUIT.load(Ordering::SeqCst) {
                driver.paint_overlay();
            }
            // Focus lost (another app or window is key) or back: the
            // pointer shows again, or may hide.
            let is_key: i8 = msg0(window, objc_sel(c"isKeyWindow"));
            if !QUIT.load(Ordering::SeqCst) && key != Some(is_key != 0) {
                key = Some(is_key != 0);
                driver.on_event(Ev::Focus(is_key != 0));
            }
            let want = driver.cursor();
            if cursor != Some(want) {
                set_cursor(want);
                cursor = Some(want);
            }
        }
        // A hidden pointer is app-wide on macOS: never leave it hidden.
        set_cursor(Cursor::Arrow);
        driver.on_quit();
        forget_tick(me);
        hide(me);
        let _: () = msg0(window, objc_sel(c"close"));
        let _: () = msg0(window, objc_sel(c"release"));
        MAIN_WINDOW.store(0, Ordering::SeqCst);
        0
    }
}

// --- window ---------------------------------------------------------------

fn create_window(keyable: bool) -> *mut c_void {
    unsafe {
        // Only the persistent window takes keyboard focus. Otherwise AppKit
        // can activate the first display ordered in front on initial launch.
        let class = if keyable { overlay_class() } else { objc_cls(c"NSWindow") };
        if class.is_null() {
            return core::ptr::null_mut();
        }
        let w: *mut c_void = msg0(class, objc_sel(c"alloc"));
        // The designated initializer (there is no public
        // `initWithStyleMask:backing:defer:`); the frame is set later.
        let w: *mut c_void = msg4(
            w,
            objc_sel(c"initWithContentRect:styleMask:backing:defer:"),
            CGRect::default(),
            0u64, // NSWindowStyleMaskBorderless (no chrome, outer == inner)
            2u64, // NSBackingStoreBuffered
            0i8,  // defer = NO
        );
        if w.is_null() {
            return core::ptr::null_mut();
        }
        let _: () = msg1(w, objc_sel(c"setReleasedWhenClosed:"), 0i64);
        // The display can change between consecutive hotkey presses.
        let _: () = msg1(w, objc_sel(c"setAnimationBehavior:"), 2i64); // NSWindowAnimationBehaviorNone
        // Floating keeps us above normal windows without reaching the
        // screensaver/menu-bar levels (kCGFloatingWindowLevelKey = 5 → 3).
        let level = CGWindowLevelForKey(5) as i64;
        let _: () = msg1(w, objc_sel(c"setLevel:"), level);
        // NSWindowCollectionBehavior: CanJoinAllSpaces (1 << 0) | Stationary
        // (1 << 4) | IgnoresCycle (1 << 6) | FullScreenAuxiliary (1 << 8):
        // on every Space and over full-screen apps (WS_EX_TOPMOST parity),
        // not moved by Exposé, not in the Cmd-` window cycle.
        let _: () = msg1(w, objc_sel(c"setCollectionBehavior:"), COLLECT_OVERLAY);
        let _: () = msg1(w, objc_sel(c"setAcceptsMouseMovedEvents:"), 1i64);
        let _: () = msg1(w, objc_sel(c"setHasShadow:"), 0i64);
        // Keep the desktop visible until the first rendered capture arrives.
        let _: () = msg1(w, objc_sel(c"setOpaque:"), 0i8);
        let bg: *mut c_void = msg0(objc_cls(c"NSColor"), objc_sel(c"clearColor"));
        let _: () = msg1(w, objc_sel(c"setBackgroundColor:"), bg);
        let view: *mut c_void = msg0(objc_cls(c"NSView"), objc_sel(c"alloc"));
        let view: *mut c_void = msg1(view, objc_sel(c"initWithFrame:"), CGRect::default());
        if view.is_null() {
            let _: () = msg0(w, objc_sel(c"close"));
            let _: () = msg0(w, objc_sel(c"release"));
            return core::ptr::null_mut();
        }
        // Host our own layer. An AppKit-managed backing layer can erase the
        // frozen frame on focus changes, a resize or its first display pass.
        let layer: *mut c_void = msg0(objc_cls(c"CALayer"), objc_sel(c"layer"));
        let _: () = msg1(view, objc_sel(c"setLayer:"), layer);
        let _: () = msg1(view, objc_sel(c"setWantsLayer:"), 1i8);
        let _: () = msg1(w, objc_sel(c"setContentView:"), view);
        let _: () = msg0(view, objc_sel(c"release")); // the window retains it
        w
    }
}

/// NSWindow subclass that answers YES to `canBecomeKeyWindow`: borderless
/// windows refuse key status by default, and without a key window the
/// window server never routes keyboard events to this process. Built once.
fn overlay_class() -> *mut c_void {
    unsafe {
        let cached = OVERLAY_CLASS.load(Ordering::SeqCst);
        if cached != 0 {
            return cached as *mut c_void;
        }
        let base = objc_cls(c"NSWindow");
        if base.is_null() {
            return core::ptr::null_mut();
        }
        let class = objc_allocateClassPair(base, c"ClipitOverlay".as_ptr(), 0);
        if class.is_null() {
            return objc_cls(c"ClipitOverlay"); // another call won the race
        }
        let imp: unsafe extern "C" fn(*mut c_void, usize) -> i8 = can_become_key;
        if class_addMethod(
            class,
            objc_sel(c"canBecomeKeyWindow"),
            imp as *const c_void,
            c"c@:".as_ptr(), // BOOL return, self, _cmd
        ) == 0
        {
            eprintln!("warning: could not override canBecomeKeyWindow");
        }
        objc_registerClassPair(class);
        OVERLAY_CLASS.store(class as usize, Ordering::SeqCst);
        class
    }
}

/// `-canBecomeKeyWindow` → YES.
unsafe extern "C" fn can_become_key(_this: *mut c_void, _cmd: usize) -> i8 {
    1
}

// --- decorated window (run_window) ----------------------------------------

/// Per-thread state of a running `run_window` (win 0 = none). `close` and
/// `invalidate` route here for that window, so a dialog never touches the
/// overlay's QUIT/PRESENT flags.
#[derive(Clone, Copy)]
struct WinSlot {
    win: usize,
    quit: bool,
    present: bool,
    /// The close button fired `performClose:` (turned into `Ev::Close`).
    close_req: bool,
}

const NO_SLOT: WinSlot = WinSlot { win: 0, quit: false, present: false, close_req: false };

std::thread_local! {
    static WINDOWED: Cell<WinSlot> = const { Cell::new(NO_SLOT) };
}

/// Apply `f` to this thread's `run_window` slot when `hwnd` is that window.
fn with_slot(hwnd: Hwnd, f: impl FnOnce(&mut WinSlot)) -> bool {
    WINDOWED.with(|c| {
        let mut s = c.get();
        if s.win == 0 || s.win != hwnd.0 {
            return false;
        }
        f(&mut s);
        c.set(s);
        true
    })
}

#[cfg_attr(not(test), allow(unused_imports))]
pub use window::{resize, run_window, scale};

/// Raise only the current thread's live Settings window.
pub fn raise(hwnd: Hwnd) {
    if with_slot(hwnd, |_| {}) {
        unsafe {
            let app: *mut c_void = msg0(objc_cls(c"NSApplication"), objc_sel(c"sharedApplication"));
            let win = hwnd.0 as *mut c_void;
            let _: () = msg1(app, objc_sel(c"activateIgnoringOtherApps:"), 1i64);
            let _: () = msg1(win, objc_sel(c"makeKeyAndOrderFront:"), core::ptr::null_mut::<c_void>());
        }
    }
}

/// Titled AppKit windows run on the main thread.
mod window {
    #![cfg_attr(not(test), allow(dead_code))]
    use super::*;

    #[cfg(target_arch = "x86_64")]
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_msgSend_stret();
    }

    /// A message returning a CGRect. 32 bytes come back through a hidden
    /// pointer on x86-64, which needs `objc_msgSend_stret`; arm64 returns
    /// it via x8 through plain `objc_msgSend`.
    unsafe fn msg_rect(recv: *mut c_void, sel: usize) -> CGRect {
        unsafe {
            #[cfg(target_arch = "x86_64")]
            {
                let f: unsafe extern "C" fn(*mut c_void, usize) -> CGRect =
                    core::mem::transmute(objc_msgSend_stret as unsafe extern "C" fn());
                f(recv, sel)
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                msg0(recv, sel)
            }
        }
    }

    /// A message taking and returning a CGRect (see `msg_rect`).
    unsafe fn msg_rect1(recv: *mut c_void, sel: usize, a1: CGRect) -> CGRect {
        unsafe {
            #[cfg(target_arch = "x86_64")]
            {
                let f: unsafe extern "C" fn(*mut c_void, usize, CGRect) -> CGRect =
                    core::mem::transmute(objc_msgSend_stret as unsafe extern "C" fn());
                f(recv, sel, a1)
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                msg1(recv, sel, a1)
            }
        }
    }

    /// Height in points the frame adds above the content (the title bar).
    unsafe fn title_bar_height(win: *mut c_void) -> f64 {
        unsafe {
            let frame = msg_rect(win, objc_sel(c"frame"));
            let content = msg_rect1(win, objc_sel(c"contentRectForFrameRect:"), frame);
            (frame.size.height - content.size.height).max(0.0)
        }
    }

    /// Backing scale of a window (2.0 on Retina): points -> pixels.
    fn backing(hwnd: Hwnd) -> f32 {
        if hwnd.0 == 0 {
            return 1.0;
        }
        let s: f64 = unsafe { msg0(hwnd.0 as *mut c_void, objc_sel(c"backingScaleFactor")) };
        if s > 0.0 { s as f32 } else { 1.0 }
    }

    /// UI scale of a `run_window` window: its backing scale times the UI
    /// size (its content is the spec's size times the UI size, in points).
    pub fn scale(hwnd: Hwnd) -> f32 {
        crate::uisize::apply(backing(hwnd))
    }

    /// Give a `run_window` window the content size `w`×`h` (logical px)
    /// at the current UI size; `Ev::Resize` follows from the pump.
    pub fn resize(hwnd: Hwnd, w: u32, h: u32) {
        if hwnd.0 == 0 {
            return;
        }
        let m = f64::from(crate::uisize::mult());
        let size = CGSize { width: f64::from(w) * m, height: f64::from(h) * m };
        unsafe {
            let _: () = msg1(hwnd.0 as *mut c_void, objc_sel(c"setContentSize:"), size);
        }
    }

    static WINDOW_CLASS: AtomicUsize = AtomicUsize::new(0);

    /// NSWindow subclass whose `performClose:` (the close button's action)
    /// only records the request: the driver decides, as on Win32/X11.
    fn window_class() -> *mut c_void {
        unsafe {
            let cached = WINDOW_CLASS.load(Ordering::SeqCst);
            if cached != 0 {
                return cached as *mut c_void;
            }
            let base = objc_cls(c"NSWindow");
            if base.is_null() {
                return core::ptr::null_mut();
            }
            let class = objc_allocateClassPair(base, c"ClipitWindow".as_ptr(), 0);
            if class.is_null() {
                return objc_cls(c"ClipitWindow"); // registered already
            }
            let imp: unsafe extern "C" fn(*mut c_void, usize, *mut c_void) = perform_close;
            class_addMethod(class, objc_sel(c"performClose:"), imp as *const c_void, c"v@:@".as_ptr());
            objc_registerClassPair(class);
            WINDOW_CLASS.store(class as usize, Ordering::SeqCst);
            class
        }
    }

    /// `-performClose:` → flag `Ev::Close` for the pump.
    unsafe extern "C" fn perform_close(this: *mut c_void, _cmd: usize, _sender: *mut c_void) {
        with_slot(Hwnd(this as usize), |s| s.close_req = true);
    }

    /// Content size in points (the content view's bounds).
    unsafe fn content_size(window: *mut c_void) -> (f64, f64) {
        unsafe {
            let view: *mut c_void = msg0(window, objc_sel(c"contentView"));
            if view.is_null() {
                return (0.0, 0.0);
            }
            let r = msg_rect(view, objc_sel(c"bounds"));
            (r.size.width, r.size.height)
        }
    }

    fn phys(size: (f64, f64), s: f64) -> (u32, u32) {
        (((size.0 * s).round() as u32).max(1), ((size.1 * s).round() as u32).max(1))
    }

    /// Open a normal titled NSWindow centred on the display under the
    /// pointer and pump events until the driver calls `wind::close(hwnd)`.
    /// The close button only sends `Ev::Close`; `Ev::Resize` (pixels)
    /// follows `on_create` and every size/backing-scale change; mouse
    /// coordinates are client pixels, top-left origin.
    ///
    /// Limitation: AppKit only works on the main thread, so this refuses to
    /// run elsewhere — and the daemon's main thread is busy in the overlay
    /// pump, so dialogs on macOS need that pump to host them (later work).
    pub fn run_window(spec: WindowSpec, driver: &mut dyn Driver) -> anyhow::Result<()> {
        let _outer = Pool::new();
        unsafe {
            let is_main: i8 = msg0(objc_cls(c"NSThread"), objc_sel(c"isMainThread"));
            if is_main == 0 {
                anyhow::bail!("run_window: AppKit windows must be created on the main thread");
            }
            let app_cls = objc_cls(c"NSApplication");
            if app_cls.is_null() {
                anyhow::bail!("failed to load AppKit (NSApplication missing)");
            }
            let app: *mut c_void = msg0(app_cls, objc_sel(c"sharedApplication"));
            launch_app(app);
            let class = window_class();
            if class.is_null() {
                anyhow::bail!("failed to create the window class");
            }
            // Logical px are points times the UI size.
            let m = f64::from(crate::uisize::mult());
            let (w, h) = (spec.w.max(1) as f64 * m, spec.h.max(1) as f64 * m);
            let content = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w, height: h } };
            // Titled | Closable (| Miniaturizable) (| Resizable): the traffic
            // lights; a button the window does not have shows disabled.
            // Content under the title bar: | FullSizeContentView (our
            // surface runs to the top edge; the content view is the whole
            // window, the title bar transparent over its top 28 pt).
            let under = driver.under_titlebar();
            let style: u64 = 1
                | 2
                | if spec.controls.minimize() { 4 } else { 0 }
                | if spec.resizable { 8 } else { 0 }
                | if under { 1 << 15 } else { 0 };
            let win: *mut c_void = msg0(class, objc_sel(c"alloc"));
            let win: *mut c_void = msg4(
                win,
                objc_sel(c"initWithContentRect:styleMask:backing:defer:"),
                content,
                style,
                2u64, // NSBackingStoreBuffered
                0i64, // defer = NO
            );
            if win.is_null() {
                anyhow::bail!("failed to create NSWindow");
            }
            let _: () = msg1(win, objc_sel(c"setReleasedWhenClosed:"), 0i64);
            // Still set when hidden: the Window menu, Mission Control and
            // the Dock's window list show it.
            let _: () = msg1(win, objc_sel(c"setTitle:"), ns_string(&spec.title));
            if under {
                // The header row is the visual title (NSWindowTitleHidden).
                let _: () = msg1(win, objc_sel(c"setTitleVisibility:"), 1i64);
                let _: () = msg1(win, objc_sel(c"setTitlebarAppearsTransparent:"), 1i64);
            }
            if spec.resizable {
                let min = CGSize { width: spec.min.0 as f64 * m, height: spec.min.1 as f64 * m };
                let _: () = msg1(win, objc_sel(c"setContentMinSize:"), min);
            }
            let _: () = msg1(win, objc_sel(c"setAcceptsMouseMovedEvents:"), 1i64);
            let view: *mut c_void = msg0(objc_cls(c"NSView"), objc_sel(c"alloc"));
            let view: *mut c_void = msg1(view, objc_sel(c"initWithFrame:"), content);
            if !view.is_null() {
                let _: () = msg1(view, objc_sel(c"setWantsLayer:"), 1i64);
                let _: () = msg1(win, objc_sel(c"setContentView:"), view);
                let _: () = msg0(view, objc_sel(c"release")); // the window retains it
            }
            // Centre on the display under the pointer (Quartz points, y
            // down); the title bar adds to the frame above the content.
            let (cx, cy) = crate::capture::cursor_pos();
            let mons = crate::capture::monitors().unwrap_or_default();
            if let Some(m) = mons.iter().find(|m| m.contains(cx, cy)).or(mons.first()) {
                let outer_h = h + title_bar_height(win);
                // Monitors are in pixels; the window is placed in points.
                let (mx, my, mw, mh) = crate::capture::to_points_i((m.x, m.y, m.w, m.h));
                let (x, y) = centre_in((mx, my, mw as i32, mh as i32), w as i32, outer_h.round() as i32);
                let top_left = CGPoint { x: x as f64, y: crate::capture::main_display_height() - y as f64 };
                let _: () = msg1(win, objc_sel(c"setFrameTopLeftPoint:"), top_left);
            } else {
                let _: () = msg0(win, objc_sel(c"center"));
            }
            let hwnd = Hwnd(win as usize);
            let mut s = backing(hwnd) as f64;
            set_layer_scale(win, s);
            let prev = WINDOWED.with(|c| c.replace(WinSlot { win: hwnd.0, ..NO_SLOT }));
            let quit = || WINDOWED.with(|c| c.get().quit);
            let mut size = phys(content_size(win), s);
            let mut lang = crate::i18n::generation();
            let mut title = crate::wind::Title::new(&spec.title);
            driver.on_create(hwnd);
            if !quit() {
                driver.on_event(Ev::Resize(size.0, size.1));
            }
            let mut frame = None;
            if !quit() {
                // Themed before it is first shown.
                frame = driver.frame_colors();
                apply_frame(win, frame, under);
                let _: () = msg1(app, objc_sel(c"activateIgnoringOtherApps:"), 1i64);
                let _: () = msg1(win, objc_sel(c"makeKeyAndOrderFront:"), core::ptr::null_mut::<c_void>());
            }
            let mut key = false;
            let mut pressed = false;
            let mut cursor: Option<Cursor> = None;
            let mut next_tick = Instant::now() + Duration::from_millis(tick_ms(hwnd));
            while !quit() {
                next_tick = next_tick.min(Instant::now() + Duration::from_millis(tick_ms(hwnd)));
                let pool = Pool::new();
                let mut repaint = false;
                let mut first = true;
                while !quit() {
                    let ev = next_event(app, &mut first, Some(next_tick));
                    if ev.is_null() {
                        break;
                    }
                    let target: *mut c_void = msg0(ev, objc_sel(c"window"));
                    let ty: u64 = msg0(ev, objc_sel(c"type"));
                    let ours = target == win;
                    // Content under the title bar: a press in its strip
                    // moves the window unless one of our buttons is there.
                    let strip = if ours && under && ty == LEFT_DOWN { strip_press(ev, &*driver, content_size(win), s) } else { None };
                    if ours && strip != Some(true) {
                        repaint |= dispatch_window(ev, ty, driver, content_size(win), s, &mut pressed);
                    }
                    // Keys stay ours (no responder chain: it would beep),
                    // as does a press on our button in the strip (or the
                    // title bar would start a drag); everything else also
                    // goes to AppKit so the title bar, traffic lights and
                    // resize edges work.
                    if !(ours && (ty == KEY_DOWN || ty == KEY_UP || strip == Some(false))) {
                        let _: () = msg1(app, objc_sel(c"sendEvent:"), ev);
                    }
                }
                let mut close_req = false;
                with_slot(hwnd, |v| close_req = core::mem::take(&mut v.close_req));
                if close_req {
                    driver.on_event(Ev::Close);
                    repaint = true;
                }
                let now_s = backing(hwnd) as f64;
                if now_s != s {
                    s = now_s;
                    set_layer_scale(win, s);
                }
                let now = phys(content_size(win), s);
                if !quit() && now != size {
                    size = now;
                    driver.on_event(Ev::Resize(now.0, now.1));
                    repaint = true;
                }
                let is_key: i8 = msg0(win, objc_sel(c"isKeyWindow"));
                if !quit() && (is_key != 0) != key {
                    key = is_key != 0;
                    driver.on_event(Ev::Focus(key));
                    repaint = true;
                }
                if !quit() && Instant::now() >= next_tick {
                    next_tick = Instant::now() + Duration::from_millis(tick_ms(hwnd));
                    // The UI language switched: lay out again, retitle.
                    if let Some(t) = crate::wind::relocalize(&mut lang, driver, size) {
                        if let Some(t) = title.retitle(t) {
                            let _: () = msg1(win, objc_sel(c"setTitle:"), ns_string(&t));
                        }
                        repaint = true;
                    }
                    repaint |= driver.on_event(Ev::Timer);
                }
                with_slot(hwnd, |v| repaint |= core::mem::take(&mut v.present));
                if repaint && !quit() {
                    let want = driver.frame_colors();
                    if want != frame {
                        frame = want;
                        apply_frame(win, frame, under);
                    }
                    // Unsaved changes: the document-edited dot in the
                    // close button (the title text stays as it is).
                    if title.set_edited(driver.edited()).is_some() {
                        let _: () = msg1(win, objc_sel(c"setDocumentEdited:"), i64::from(title.is_edited()));
                    }
                }
                if repaint
                    && !quit()
                    && let Some(fb) = driver.frame()
                {
                    let view: *mut c_void = msg0(win, objc_sel(c"contentView"));
                    let layer = msg0(view, objc_sel(c"layer"));
                    transaction(|| set_pixels(layer, s, fb.width() as usize, RGBX, fb.shared_pixels()));
                }
                let want = driver.cursor();
                if cursor != Some(want) {
                    set_cursor(want);
                    cursor = Some(want);
                }
                drop(pool);
            }
            driver.on_quit();
            forget_tick(hwnd);
            let _: () = msg1(win, objc_sel(c"orderOut:"), core::ptr::null_mut::<c_void>());
            let _: () = msg0(win, objc_sel(c"close"));
            let _: () = msg0(win, objc_sel(c"release"));
            WINDOWED.with(|c| c.set(prev));
            Ok(())
        }
    }

    /// The title bar in the design's colours: transparent over a window
    /// background of the caption colour, in the dark or light appearance
    /// of OUR theme (traffic lights and title text to match). A window
    /// whose content runs `under` it (board 12) keeps it transparent over
    /// our own surface; the others keep the content view below it.
    /// `None`: AppKit's defaults.
    unsafe fn apply_frame(win: *mut c_void, c: Option<FrameColors>, under: bool) {
        unsafe {
            let _: () = msg1(win, objc_sel(c"setTitlebarAppearsTransparent:"), i64::from(c.is_some() || under));
            let appearance: *mut c_void = match c {
                Some(c) => msg1(
                    objc_cls(c"NSAppearance"),
                    objc_sel(c"appearanceNamed:"),
                    ns_string(if c.dark { "NSAppearanceNameDarkAqua" } else { "NSAppearanceNameAqua" }),
                ),
                None => core::ptr::null_mut(),
            };
            let _: () = msg1(win, objc_sel(c"setAppearance:"), appearance);
            let bg: *mut c_void = match c {
                Some(c) => {
                    let [r, g, b] = c.caption.map(|v| f64::from(v) / 255.0);
                    msg4(objc_cls(c"NSColor"), objc_sel(c"colorWithSRGBRed:green:blue:alpha:"), r, g, b, 1.0f64)
                }
                None => msg0(objc_cls(c"NSColor"), objc_sel(c"windowBackgroundColor")),
            };
            if !bg.is_null() {
                let _: () = msg1(win, objc_sel(c"setBackgroundColor:"), bg);
            }
        }
    }

    /// The layer shows frames at pixel density (2x images on Retina).
    unsafe fn set_layer_scale(win: *mut c_void, s: f64) {
        unsafe {
            let view: *mut c_void = msg0(win, objc_sel(c"contentView"));
            if view.is_null() {
                return;
            }
            let layer: *mut c_void = msg0(view, objc_sel(c"layer"));
            if !layer.is_null() {
                let _: () = msg1(layer, objc_sel(c"setContentsScale:"), s);
            }
        }
    }

    /// Mouse events in client pixels (top-left origin); keys as the overlay.
    /// Only the content rect is client area: moves, presses and wheel over
    /// the title bar or frame are left to AppKit. A press that started
    /// inside keeps its drags and release wherever they land (SetCapture
    /// parity).
    unsafe fn dispatch_window(
        ev: *mut c_void,
        ty: u64,
        driver: &mut dyn Driver,
        content: (f64, f64),
        s: f64,
        pressed: &mut bool,
    ) -> bool {
        unsafe {
            let (content_w, content_h) = content;
            let pos = || {
                let p: CGPoint = msg0(ev, objc_sel(c"locationInWindow"));
                // Window coordinates are y-up with the content at the bottom.
                let inside = p.x >= 0.0 && p.x < content_w && p.y >= 0.0 && p.y < content_h;
                ((p.x * s).round() as i32, ((content_h - p.y) * s).round() as i32, inside)
            };
            match ty {
                MOUSE_MOVED | LEFT_DRAGGED => {
                    let (x, y, inside) = pos();
                    if inside || (ty == LEFT_DRAGGED && *pressed) {
                        driver.on_event(Ev::Move { x, y });
                    }
                    false
                }
                LEFT_DOWN => {
                    let (x, y, inside) = pos();
                    if !inside {
                        return false;
                    }
                    *pressed = true;
                    driver.on_event(Ev::Down { x, y });
                    true
                }
                LEFT_UP => {
                    if !core::mem::take(pressed) {
                        return false;
                    }
                    let (x, y, _) = pos();
                    driver.on_event(Ev::Up { x, y });
                    true
                }
                SCROLL_WHEEL => {
                    let (x, y, inside) = pos();
                    if !inside {
                        return false;
                    }
                    let delta = wheel_delta(ev);
                    driver.on_event(Ev::Wheel { delta, x, y });
                    true
                }
                KEY_DOWN | KEY_UP => dispatch_key(ev, driver, ty),
                _ => false,
            }
        }
    }

    /// A press in the transparent title bar's strip of a window whose
    /// content runs under it (the top 28 pt, [`Overlap::MACOS`]): `true`
    /// when it is the title bar's (the traffic lights' zone, or a spot the
    /// driver leaves to it: AppKit moves the window), `false` when it is
    /// ours (a button reaching into the strip). `None`: not in the strip.
    unsafe fn strip_press(ev: *mut c_void, driver: &dyn Driver, content: (f64, f64), s: f64) -> Option<bool> {
        unsafe {
            let p: CGPoint = msg0(ev, objc_sel(c"locationInWindow"));
            let top = content.1 - p.y;
            let o = Overlap::MACOS;
            if !(0.0..f64::from(o.top)).contains(&top) || !(0.0..content.0).contains(&p.x) {
                return None;
            }
            if p.x < f64::from(o.left) {
                return Some(true);
            }
            Some(driver.drags_window((p.x * s).round() as i32, (top * s).round() as i32))
        }
    }
}

// --- event pump -----------------------------------------------------------

/// NSEventType values (stable ABI numbering).
const LEFT_DOWN: u64 = 1;
const LEFT_UP: u64 = 2;
const RIGHT_DOWN: u64 = 3;
const RIGHT_UP: u64 = 4;
const RIGHT_DRAGGED: u64 = 7;
const MOUSE_MOVED: u64 = 5;
const LEFT_DRAGGED: u64 = 6;
const KEY_DOWN: u64 = 10;
const KEY_UP: u64 = 11;
const SCROLL_WHEEL: u64 = 22;

/// A scroll event's vertical delta in Win32 units: ±120 a notch, away
/// from the user positive whatever the natural-scrolling setting.
/// A wheel reports lines (a notch is one); a trackpad or Magic Mouse
/// reports precise deltas in points, many events a gesture: ten points
/// make a line, so a swipe is notches a piece at a time, not one (or
/// dozens) every event. Never zero for a nonzero scroll.
unsafe fn wheel_delta(ev: *mut c_void) -> i32 {
    unsafe {
        let dy: f64 = msg0(ev, objc_sel(c"scrollingDeltaY"));
        let precise: i8 = msg0(ev, objc_sel(c"hasPreciseScrollingDeltas"));
        let inverted: i8 = msg0(ev, objc_sel(c"isDirectionInvertedFromDevice"));
        wheel_units(dy, precise != 0, inverted != 0)
    }
}

/// [`wheel_delta`]'s arithmetic: `dy` in lines, or in points when
/// `precise`; `inverted` undoes natural scrolling.
fn wheel_units(dy: f64, precise: bool, inverted: bool) -> i32 {
    let lines = if precise { dy / 10.0 } else { dy };
    let mut delta = (lines * 120.0).round() as i32;
    if delta == 0 && dy != 0.0 {
        delta = if dy < 0.0 { -1 } else { 1 };
    }
    if inverted { -delta } else { delta }
}
// FlagsChanged (12) is deliberately absent: modifier-only changes are not
// keys on any backend (wind_linux ignores them the same way).

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NSRange {
    location: u64,
    length: u64,
}

/// Map one NSEvent onto `Ev` calls; returns whether a repaint is due (input
/// and timer repaint, WM_MOUSEMOVE-style motion never does).
fn dispatch_nsevent(ev: *mut c_void, driver: &mut dyn Driver, viewport: Viewport) -> bool {
    unsafe {
        let ty: u64 = msg0(ev, objc_sel(c"type"));
        let pos = || viewport.client_pos(msg0(ev, objc_sel(c"locationInWindow")));
        match ty {
            MOUSE_MOVED | LEFT_DRAGGED | RIGHT_DRAGGED => {
                let (x, y) = pos();
                driver.on_event(Ev::Move { x, y });
                false
            }
            RIGHT_DOWN | RIGHT_UP => {
                let (x, y) = pos();
                driver.on_event(Ev::Right { down: ty == RIGHT_DOWN, x, y });
                true
            }
            LEFT_DOWN | LEFT_UP => {
                let (x, y) = pos();
                if ty == LEFT_DOWN {
                    driver.on_event(Ev::Down { x, y });
                } else {
                    driver.on_event(Ev::Up { x, y });
                }
                true
            }
            KEY_DOWN | KEY_UP => dispatch_key(ev, driver, ty),
            SCROLL_WHEEL => {
                let delta = wheel_delta(ev);
                let (x, y) = pos();
                driver.on_event(Ev::Wheel { delta, x, y });
                true
            }
            _ => false,
        }
    }
}

fn dispatch_key(ev: *mut c_void, driver: &mut dyn Driver, ty: u64) -> bool {
    unsafe {
        let flags: u64 = msg0(ev, objc_sel(c"modifierFlags"));
        let repeat = ty == KEY_DOWN && msg0::<i8>(ev, objc_sel(c"isARepeat")) != 0;
        let code: u16 = msg0(ev, objc_sel(c"keyCode"));
        let mods = mods_of(flags);
        let vk = vk_of_kvk(code);
        if vk != 0 {
            let old = KEY_FLAGS.replace(flags);
            driver.on_event(Ev::Key {
                vk,
                up: ty == KEY_UP,
                repeat,
                mods,
            });
            KEY_FLAGS.set(old);
        }
        // A Command shortcut must not type its letter into a text field.
        if ty == KEY_UP || flags & (1 << 20) != 0 {
            return true;
        }
        // One Char per UTF-16 unit of `characters` (Win32 WM_CHAR parity);
        // empty for arrows/navigation keys, control codes for Ctrl combos.
        let chars: *mut c_void = msg0(ev, objc_sel(c"characters"));
        if !chars.is_null() {
            let len: u64 = msg0(chars, objc_sel(c"length"));
            if len > 0 {
                let mut buf = vec![0u16; len as usize];
                let _: () = msg2(
                    chars,
                    objc_sel(c"getCharacters:range:"),
                    buf.as_mut_ptr(),
                    NSRange {
                        location: 0,
                        length: len,
                    },
                );
                for &c in &buf {
                    driver.on_event(Ev::Char(c));
                }
            }
        }
        true
    }
}

/// NSEventModifierFlag bits: shift 1<<17, control 1<<18, option 1<<19,
/// command 1<<20. `Mods` has no meta field, so Command is folded into `ctrl`
/// (⌘Z/⌘C/⌘S/⌘U act like Ctrl, as in native apps).
fn mods_of(flags: u64) -> Mods {
    Mods {
        shift: flags & (1 << 17) != 0,
        ctrl: flags & (1 << 18) != 0 || flags & (1 << 20) != 0,
        alt: flags & (1 << 19) != 0,
    }
}

/// Hardware keycode (Events.h `kVK_*`) → Win32-style virtual key (the
/// shared numbering from `wind::key` / `key_vk`); 0 = unmapped.
pub(crate) fn vk_of_kvk(code: u16) -> u32 {
    match code {
        // Letters (irregular on purpose — this is the physical layout).
        0x00 => 0x41, // A
        0x01 => 0x53, // S
        0x02 => 0x44, // D
        0x03 => 0x46, // F
        0x04 => 0x48, // H
        0x05 => 0x47, // G
        0x06 => 0x5A, // Z
        0x07 => 0x58, // X
        0x08 => 0x43, // C
        0x09 => 0x56, // V
        0x0B => 0x42, // B
        0x0C => 0x51, // Q
        0x0D => 0x57, // W
        0x0E => 0x45, // E
        0x0F => 0x52, // R
        0x10 => 0x59, // Y
        0x11 => 0x54, // T
        0x1F => 0x4F, // O
        0x20 => 0x55, // U
        0x22 => 0x49, // I
        0x23 => 0x50, // P
        0x25 => 0x4C, // L
        0x26 => 0x4A, // J
        0x28 => 0x4B, // K
        0x2D => 0x4E, // N
        0x2E => 0x4D, // M
        // Digit row.
        0x1D => 0x30, // 0
        0x12 => 0x31, // 1
        0x13 => 0x32, // 2
        0x14 => 0x33, // 3
        0x15 => 0x34, // 4
        0x17 => 0x35, // 5
        0x16 => 0x36, // 6
        0x1A => 0x37, // 7
        0x1C => 0x38, // 8
        0x19 => 0x39, // 9
        // Punctuation row.
        0x18 => 0xBB, // =
        0x1B => 0xBD, // -
        0x1E => 0xDD, // ]
        0x21 => 0xDB, // [
        0x27 => 0xDE, // '
        0x29 => 0xBA, // ;
        0x2A => 0xDC, // backslash
        0x2B => 0xBC, // ,
        0x2C => 0xBF, // /
        0x2F => 0xBE, // .
        0x32 => 0xC0, // `
        // Editing/navigation.
        0x24 => key::RETURN,
        0x30 => key::TAB,
        0x31 => key::SPACE,
        0x33 => key::BACK,
        0x35 => key::ESCAPE,
        0x72 => key::INSERT, // Help
        0x73 => key::HOME,
        0x74 => key::PAGEUP,
        0x75 => key::DELETE, // forward delete
        0x77 => key::END,
        0x79 => key::PAGEDOWN,
        0x7B => key::LEFT,
        0x7C => key::RIGHT,
        0x7D => key::DOWN,
        0x7E => key::UP,
        0x69 => key::PRINTSCREEN, // F13 plays the PrtSc role on mac keyboards
        // Function row (deliberately not sequential).
        0x7A => 0x70, // F1
        0x78 => 0x71, // F2
        0x63 => 0x72, // F3
        0x76 => 0x73, // F4
        0x60 => 0x74, // F5
        0x61 => 0x75, // F6
        0x62 => 0x76, // F7
        0x64 => 0x77, // F8
        0x65 => 0x78, // F9
        0x6D => 0x79, // F10
        0x67 => 0x7A, // F11
        0x6F => 0x7B, // F12
        // Numeric keypad.
        0x52 => 0x60,
        0x53 => 0x61,
        0x54 => 0x62,
        0x55 => 0x63,
        0x56 => 0x64,
        0x57 => 0x65,
        0x58 => 0x66,
        0x59 => 0x67,
        0x5B => 0x68,
        0x5C => 0x69,
        0x41 => 0x6E, // .
        0x43 => 0x6A, // *
        0x45 => 0x6B, // +
        0x4E => 0x6D, // -
        0x4B => 0x6F, // /
        0x4C => key::RETURN, // keypad enter
        0x47 => 0x0C, // clear
        _ => 0,
    }
}

// --- presentation ---------------------------------------------------------

// Core Animation keeps the displayed image until it has finished with
// it. Only tiles touched by a change need new pixels. Keep the editor
// coordinates throughout, including on offset and mixed-density screens.
struct Tile {
    rect: PxRect,
    pixels: Arc<Vec<u8>>,
    layer: *mut c_void, // retained by the window's root layer until hide()
    dirty: bool,
}

fn tiles(bounds: PxRect) -> Vec<Tile> {
    const SIDE: usize = 256;
    let mut tiles = Vec::new();
    for y in (bounds.y0..bounds.y1).step_by(SIDE) {
        for x in (bounds.x0..bounds.x1).step_by(SIDE) {
            let rect = PxRect::new(x, y, x + SIDE as i32, y + SIDE as i32).intersect(&bounds);
            tiles.push(Tile { rect, pixels: Arc::default(), layer: core::ptr::null_mut(), dirty: false });
        }
    }
    tiles
}

/// Compose each damaged region once, even if an effect reads across tile
/// boundaries. A first frame (or a change in dimming) covers the whole
/// display, so draw straight into the tiles without a desktop-sized copy.
fn update_tiles(tiles: &mut [Tile], bounds: PxRect, damage: &[PxRect], draw: &impl Fn(PxRect, &mut [u8])) {
    let bytes = |r: PxRect| r.w() as usize * r.h() as usize * 4;
    if tiles.first().is_some_and(|t| t.pixels.is_empty()) || damage.iter().any(|r| r.contains(&bounds)) {
        for tile in tiles {
            let mut pixels = vec![0; bytes(tile.rect)];
            draw(tile.rect, &mut pixels);
            tile.pixels = Arc::new(pixels);
            tile.dirty = true;
        }
        return;
    }
    let mut scratch = Vec::new();
    for r in damage {
        let r = r.intersect(&bounds);
        if r.is_empty() {
            continue;
        }
        scratch.resize(bytes(r), 0);
        draw(r, &mut scratch);
        for tile in &mut *tiles {
            let t = tile.rect;
            let cut = r.intersect(&t);
            if cut.is_empty() {
                continue;
            }
            let dst = Arc::make_mut(&mut tile.pixels);
            let start = |a: PxRect| ((cut.y0 - a.y0) as usize * a.w() as usize + (cut.x0 - a.x0) as usize) * 4;
            let rows = scratch[start(r)..].chunks(r.w() as usize * 4);
            let out = dst[start(t)..].chunks_mut(t.w() as usize * 4);
            let n = cut.w() as usize * 4;
            for (s, d) in rows.zip(out).take(cut.h() as usize) {
                d[..n].copy_from_slice(&s[..n]);
            }
            tile.dirty = true;
        }
    }
}

pub(crate) fn paint_overlay(damage: &[PxRect], draw: impl Fn(PxRect, &mut [u8])) {
    if damage.is_empty() {
        return;
    }
    OVERLAYS.with_borrow_mut(|windows| transaction(|| {
        for o in windows {
            let v = o.viewport;
            update_tiles(&mut o.tiles, v.bounds(), damage, &draw);
            for t in o.tiles.iter_mut().filter(|t| t.dirty) {
                if t.layer.is_null() {
                    unsafe {
                        t.layer = msg0(objc_cls(c"CALayer"), objc_sel(c"layer"));
                        let _: () = msg1(t.layer, objc_sel(c"setFrame:"), v.tile_frame(t.rect));
                        let _: () = msg1(o.root, objc_sel(c"addSublayer:"), t.layer);
                    }
                }
                set_pixels(t.layer, v.scale, t.rect.w() as usize, RGBX, t.pixels.clone());
                t.dirty = false;
            }
        }
    }));
}

/// No AppKit display cycle runs here. Commit every affected layer together.
fn transaction(draw: impl FnOnce()) {
    unsafe {
        let tx = objc_cls(c"CATransaction");
        let _: () = msg0(tx, objc_sel(c"begin"));
        let _: () = msg1(tx, objc_sel(c"setDisableActions:"), 1i8);
        draw();
        let _: () = msg0(tx, objc_sel(c"commit"));
        let _: () = msg0(tx, objc_sel(c"flush"));
    }
}

fn set_pixels(layer: *mut c_void, scale: f64, width: usize, info: u32, pixels: Arc<Vec<u8>>) {
    let Some(image) = Image::new(width, info, false, pixels) else { return };
    unsafe {
        let _: () = msg1(layer, objc_sel(c"setContentsScale:"), scale);
        let _: () = msg1(layer, objc_sel(c"setContents:"), image.ptr());
    }
}

// --- cursor ---------------------------------------------------------------

std::thread_local! {
    /// `[NSCursor hide]` is in effect (from us): hide and unhide nest
    /// app-wide, so each hide is balanced by exactly one unhide.
    static POINTER_HIDDEN: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Cache `Cursor` → an `NSCursor` class selector; the cache lives one run.
/// `Cursor::Hidden` hides the pointer (once); any other shows it again.
fn set_cursor(c: Cursor) {
    unsafe {
        let cls = objc_cls(c"NSCursor");
        if cls.is_null() {
            return;
        }
        let hidden = POINTER_HIDDEN.with(|h| h.get());
        if c == Cursor::Hidden {
            if !hidden {
                let _: () = msg0(cls, objc_sel(c"hide"));
                POINTER_HIDDEN.with(|h| h.set(true));
            }
            return;
        }
        if hidden {
            let _: () = msg0(cls, objc_sel(c"unhide"));
            POINTER_HIDDEN.with(|h| h.set(false));
        }
        let (want, alt): (&CStr, &CStr) = match c {
            Cursor::Hidden => return,
            Cursor::Arrow => (c"arrowCursor", c"arrowCursor"),
            Cursor::Cross => (c"crosshairCursor", c"crosshairCursor"),
            Cursor::IBeam => (c"IBeamCursor", c"IBeamCursor"),
            Cursor::SizeNS => (c"resizeUpDownCursor", c"arrowCursor"),
            Cursor::SizeWE => (c"resizeLeftRightCursor", c"arrowCursor"),
            Cursor::SizeNWSE => (c"resizeNorthWestSouthEastCursor", c"resizeLeftRightCursor"),
            Cursor::SizeNESW => (c"resizeNorthEastSouthWestCursor", c"resizeLeftRightCursor"),
            Cursor::Move => (c"openHandCursor", c"arrowCursor"),
        };
        // The diagonal class methods only exist on newer SDKs; ask first.
        let want_sel = objc_sel(want);
        let responds: i8 = msg1(cls, objc_sel(c"respondsToSelector:"), want_sel);
        let sel = if responds != 0 { want_sel } else { objc_sel(alt) };
        let obj: *mut c_void = msg0(cls, sel);
        if !obj.is_null() {
            let _: () = msg0(obj, objc_sel(c"set"));
        }
    }
}

// --- auxiliary windows (recording border, bar, countdown; camera bubble) ---

use std::cell::RefCell;
use std::rc::Rc;

/// A pointer event on an auxiliary window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuxKind {
    Down,
    Drag,
    Up,
}

/// [`AuxKind`] at `local` (points from the window's top-left) and
/// `global` (Quartz points).
#[derive(Clone, Copy, Debug)]
pub struct AuxEv {
    pub kind: AuxKind,
    pub local: (f64, f64),
    pub global: (f64, f64),
}

/// Where a layer window is: x, y, w, h in Quartz points.
type Frame = Rc<Cell<(f64, f64, f64, f64)>>;
type AuxFn = Rc<RefCell<dyn FnMut(AuxEv)>>;

std::thread_local! {
    /// The auxiliary windows taking pointer events (pump thread only).
    static AUX: RefCell<Vec<(usize, Frame, AuxFn)>> = const { RefCell::new(Vec::new()) };
}

/// NSEventType values of pointer events: left/right down, up (1–4), moved
/// (5), left/right dragged (6, 7), entered/exited (8, 9), scroll wheel (22),
/// other button down/up/dragged (25–27).
fn is_mouse_event(ty: u64) -> bool {
    matches!(ty, 1..=9 | 22 | 25..=27)
}

/// Hand an event for an auxiliary window to its handler; true when it was
/// for one (the overlay's driver never sees those).
fn aux_event(ev: *mut c_void) -> bool {
    let target: *mut c_void = unsafe { msg0(ev, objc_sel(c"window")) };
    if target.is_null() {
        return false;
    }
    let hit = AUX.with(|a| a.borrow().iter().find(|e| e.0 == target as usize).map(|e| (e.1.clone(), e.2.clone())));
    let Some((frame, f)) = hit else { return false };
    let ty: u64 = unsafe { msg0(ev, objc_sel(c"type")) };
    let kind = match ty {
        LEFT_DOWN => AuxKind::Down,
        LEFT_DRAGGED => AuxKind::Drag,
        LEFT_UP => AuxKind::Up,
        // Other pointer events on it: taken (the overlay must not see a
        // click or a move meant for the bar or the bubble).
        t if is_mouse_event(t) => return true,
        // Everything else (window, app-defined, system events): AppKit's.
        _ => {
            unsafe {
                let app: *mut c_void = msg0(objc_cls(c"NSApplication"), objc_sel(c"sharedApplication"));
                let _: () = msg1(app, objc_sel(c"sendEvent:"), ev);
            }
            return true;
        }
    };
    let p: CGPoint = unsafe { msg0(ev, objc_sel(c"locationInWindow")) };
    let (x, y, _, h) = frame.get();
    let local = (p.x, h - p.y);
    let ev = AuxEv { kind, local, global: (x + local.0, y + local.1) };
    if let Ok(mut f) = f.try_borrow_mut() {
        f(ev);
    }
    true
}

/// A borderless, transparent, non-activating panel above other windows
/// (and above the overlay), on every Space: the recording's border, bar
/// and countdown, and the camera bubble. Main thread only.
pub struct Layer {
    win: *mut c_void,
    frame: Frame,
    shown: bool,
}

impl Layer {
    /// `click_through`: pointer events pass through it; `private`: kept
    /// out of screen capture by other apps (`NSWindowSharingNone`; our own
    /// recording filters our windows out anyway).
    pub fn new(click_through: bool, private: bool) -> anyhow::Result<Layer> {
        if !crate::macos_objc::is_main_thread() {
            anyhow::bail!("recording windows must be made on the main thread");
        }
        unsafe {
            let app: *mut c_void = msg0(objc_cls(c"NSApplication"), objc_sel(c"sharedApplication"));
            if app.is_null() {
                anyhow::bail!("AppKit is not available");
            }
            launch_app(app);
            let rect = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: 1.0, height: 1.0 } };
            let w: *mut c_void = msg0(objc_cls(c"NSPanel"), objc_sel(c"alloc"));
            let w: *mut c_void = msg4(
                w,
                objc_sel(c"initWithContentRect:styleMask:backing:defer:"),
                rect,
                1u64 << 7, // borderless | NSWindowStyleMaskNonactivatingPanel
                2u64,      // NSBackingStoreBuffered
                0i8,
            );
            if w.is_null() {
                anyhow::bail!("create a recording window");
            }
            let _: () = msg1(w, objc_sel(c"setReleasedWhenClosed:"), 0i8);
            let _: () = msg1(w, objc_sel(c"setOpaque:"), 0i8);
            let clear: *mut c_void = msg0(objc_cls(c"NSColor"), objc_sel(c"clearColor"));
            let _: () = msg1(w, objc_sel(c"setBackgroundColor:"), clear);
            let _: () = msg1(w, objc_sel(c"setHasShadow:"), 0i8);
            let _: () = msg1(w, objc_sel(c"setHidesOnDeactivate:"), 0i8);
            // Above the overlay (floating level).
            let _: () = msg1(w, objc_sel(c"setLevel:"), CGWindowLevelForKey(5) as i64 + 1);
            let _: () = msg1(w, objc_sel(c"setCollectionBehavior:"), COLLECT_OVERLAY);
            let _: () = msg1(w, objc_sel(c"setIgnoresMouseEvents:"), i8::from(click_through));
            if private {
                let _: () = msg1(w, objc_sel(c"setSharingType:"), 0u64); // NSWindowSharingNone
            }
            let view: *mut c_void = msg0(objc_cls(c"NSView"), objc_sel(c"alloc"));
            let view: *mut c_void = msg1(view, objc_sel(c"initWithFrame:"), rect);
            if !view.is_null() {
                // Layer-hosting (setLayer: before setWantsLayer:): AppKit
                // leaves our layer's contents alone (a layer-backed view's
                // layer is AppKit's to redraw).
                let layer: *mut c_void = msg0(objc_cls(c"CALayer"), objc_sel(c"layer"));
                if !layer.is_null() {
                    let _: () = msg1(view, objc_sel(c"setLayer:"), layer);
                }
                let _: () = msg1(view, objc_sel(c"setWantsLayer:"), 1i8);
                let _: () = msg1(w, objc_sel(c"setContentView:"), view);
                let _: () = msg0(view, objc_sel(c"release"));
            }
            Ok(Layer { win: w, frame: Rc::new(Cell::new((0.0, 0.0, 1.0, 1.0))), shown: false })
        }
    }

    /// The window's number (its `CGWindowID`, what ScreenCaptureKit lists).
    pub fn id(&self) -> u32 {
        let n: i64 = unsafe { msg0(self.win, objc_sel(c"windowNumber")) };
        n as u32
    }

    /// Pointer events on it go to `f` (until it is dropped).
    pub fn on_pointer(&self, f: impl FnMut(AuxEv) + 'static) {
        let f: AuxFn = Rc::new(RefCell::new(f));
        let me = self.win as usize;
        AUX.with(|a| {
            let mut a = a.borrow_mut();
            a.retain(|e| e.0 != me);
            a.push((me, self.frame.clone(), f));
        });
    }

    /// Moving an existing pin needs no new image or upload.
    pub fn move_to(&mut self, (x, y): (f64, f64)) {
        let (_, _, w, h) = self.frame.get();
        self.place(x, y, w, h);
    }

    fn place(&mut self, x: f64, y: f64, w: f64, h: f64) {
        if self.shown && self.frame.get() == (x, y, w, h) {
            return;
        }
        self.frame.set((x, y, w, h));
        let cocoa = CGRect {
            origin: CGPoint { x, y: crate::capture::main_display_height() - y - h },
            size: CGSize { width: w, height: h },
        };
        unsafe {
            let _: () = msg2(self.win, objc_sel(c"setFrame:display:"), cocoa, 0i8);
            if !self.shown {
                let _: () = msg0(self.win, objc_sel(c"orderFrontRegardless"));
                self.shown = true;
            }
        }
    }

    /// A solid color over (x, y, w, h) points.
    pub fn fill(&mut self, (x, y, w, h): (f64, f64, f64, f64), rgb: [u8; 3]) {
        unsafe {
            let c = |v: u8| f64::from(v) / 255.0;
            let col: *mut c_void =
                msg4(objc_cls(c"NSColor"), objc_sel(c"colorWithSRGBRed:green:blue:alpha:"), c(rgb[0]), c(rgb[1]), c(rgb[2]), 1.0f64);
            let _: () = msg1(self.win, objc_sel(c"setBackgroundColor:"), col);
            let _: () = msg1(self.win, objc_sel(c"setOpaque:"), 1i8);
        }
        self.place(x, y, w, h);
    }

    /// Show premultiplied BGRA pixels (`w`×`h`) with their top-left at
    /// (x, y) points, at `scale` pixels per point.
    pub fn put(&mut self, (x, y): (f64, f64), scale: f64, w: u32, h: u32, bgra: Vec<u8>) {
        let n = w as usize * h as usize * 4;
        if w == 0 || h == 0 || bgra.len() != n {
            self.hide();
            return;
        }
        let s = if scale > 0.0 { scale } else { 1.0 };
        self.place(x, y, f64::from(w) / s, f64::from(h) / s);
        unsafe {
            let view: *mut c_void = msg0(self.win, objc_sel(c"contentView"));
            let layer = msg0(view, objc_sel(c"layer"));
            // 32Little | premultipliedFirst: premultiplied BGRA.
            transaction(|| set_pixels(layer, s, w as usize, 0x2002, Arc::new(bgra)));
        }
    }

    /// Fade a static panel without re-rendering its pixels.
    pub fn set_alpha(&self, alpha: f32) {
        unsafe { msg1(self.win, objc_sel(c"setAlphaValue:"), f64::from(alpha)) }
    }

    pub fn hide(&mut self) {
        if self.shown {
            unsafe {
                let _: () = msg1(self.win, objc_sel(c"orderOut:"), core::ptr::null_mut::<c_void>());
            }
            self.shown = false;
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        let me = self.win as usize;
        AUX.with(|a| a.borrow_mut().retain(|e| e.0 != me));
        unsafe {
            let _: () = msg1(self.win, objc_sel(c"orderOut:"), core::ptr::null_mut::<c_void>());
            let _: () = msg0(self.win, objc_sel(c"close"));
            let _: () = msg0(self.win, objc_sel(c"release"));
        }
    }
}

/// Offscreen Core Animation layers for the editor benchmark. No screen access.
#[cfg(test)]
pub(crate) fn with_test_display(size: (u32, u32), test: impl FnOnce()) {
    let _pool = Pool::new();
    let viewport = Viewport { rect: (0, 0, size.0, size.1), scale: 1.0 };
    let root: *mut c_void = unsafe { msg0(objc_cls(c"CALayer"), objc_sel(c"layer")) };
    assert!(!root.is_null());
    OVERLAYS.set(vec![Overlay {
        window: core::ptr::null_mut(), root, viewport, tiles: tiles(viewport.bounds()),
    }]);
    test();
    OVERLAYS.take();
}

/// Check the retained pixels, including tiles skipped by this update.
#[cfg(test)]
pub(crate) fn assert_display_matches(full: &PixBuf) {
    OVERLAYS.with_borrow(|windows| {
        let [display] = windows.as_slice() else { panic!("expected one test display") };
        assert_eq!(display.viewport.bounds(), PxRect::image(full.dimensions()));
        for tile in &display.tiles {
            let r = tile.rect;
            assert!(!tile.layer.is_null());
            let expected = full.crop(r.x0 as u32, r.y0 as u32, r.w() as u32, r.h() as u32);
            assert_eq!(tile.pixels.len(), expected.as_raw().len());
            if let Some(i) = tile.pixels.iter().zip(expected.as_raw()).position(|(a, b)| a != b) {
                panic!("stale tile at ({}, {})", r.x0 + i as i32 / 4 % r.w(), r.y0 + i as i32 / 4 / r.w());
            }
        }
    });
}

#[cfg(test)]
mod overlay_tests {
    use super::*;

    fn bounds(v: Viewport, origin: (i32, i32), main_height: f64) -> (f64, f64, f64, f64) {
        let r = v.frame(origin, main_height);
        (r.origin.x, r.origin.y, r.size.width, r.size.height)
    }

    #[test]
    fn settings_records_command_separately_from_control() {
        for (flags, expected) in [(1 << 20, "Shift+Meta+X"), (1 << 18, "Ctrl+Shift+X"),
            ((1 << 18) | (1 << 20), "Ctrl+Shift+Meta+X")] {
            let flags = flags | (1 << 17);
            KEY_FLAGS.set(flags);
            let chord = |global| crate::keymap::Chord::recorded(0x58, mods_of(flags), global).display();
            assert_eq!(chord(true), expected);
            assert_eq!(chord(false), "Ctrl+Shift+X");
        }
        KEY_FLAGS.set(0);
    }

    #[test]
    fn main_display_below_an_offset_external_display() {
        // A 1x display above a 2x laptop. Both use the shot's 2x grid.
        let origin = (-442, -2160);
        let top = Viewport { rect: (0, 0, 3840, 2160), scale: 2.0 };
        let main = Viewport { rect: (442, 2160, 3024, 1964), scale: 2.0 };
        assert_eq!(bounds(top, origin, 982.0), (-221.0, 982.0, 1920.0, 1080.0));
        assert_eq!(bounds(main, origin, 982.0), (0.0, 0.0, 1512.0, 982.0));

        let center = main.client_pos(CGPoint { x: 756.0, y: 491.0 });
        assert_eq!(center, (1954, 3142), "the main screen's part of the image");
        assert_eq!((center.0 + origin.0, center.1 + origin.1), (1512, 982), "export location");
        assert_eq!(top.client_pos(CGPoint { x: 960.0, y: 540.0 }), (1920, 1080));
        // A drag crossing the seam can still be delivered to its starting window.
        assert_eq!(
            top.client_pos(CGPoint { x: 321.5, y: -20.0 }),
            main.client_pos(CGPoint { x: 100.5, y: 962.0 }),
        );
    }

    #[test]
    fn single_monitor_input_is_independent_of_desktop_origin() {
        let v = Viewport { rect: (0, 0, 1280, 720), scale: 1.0 };
        for origin in [(-1280, 90), (0, 0), (1920, -100)] {
            let (x, y, ..) = bounds(v, origin, 1080.0);
            assert_eq!((x, y), (f64::from(origin.0), 360.0 - f64::from(origin.1)));
            assert_eq!(v.client_pos(CGPoint { x: 45.0, y: 650.0 }), (45, 70));
        }
    }

    #[test]
    fn partial_updates_preserve_in_flight_pixels_and_skip_other_tiles() {
        let b = PxRect::new(17, 89, 770, 472);
        let mut tiles = tiles(b);
        let patch = PxRect::new(251, 331, 310, 367);
        // Even an incomplete initial invalidation must populate the full viewport.
        update_tiles(&mut tiles, b, &[patch], &|_, out| out.fill(1));
        let before: Vec<_> = tiles.iter_mut().map(|t| {
            t.dirty = false;
            t.pixels.clone()
        }).collect();
        update_tiles(&mut tiles, b, &[patch], &|_, out| out.fill(2));
        for (t, old) in tiles.iter().zip(before) {
            assert!(old.iter().all(|&v| v == 1));
            assert_eq!(t.dirty, t.rect.intersects(&patch));
            assert_eq!(Arc::ptr_eq(&t.pixels, &old), !t.dirty);
            for (i, p) in t.pixels.as_chunks::<4>().0.iter().enumerate() {
                let x = t.rect.x0 + i as i32 % t.rect.w();
                let y = t.rect.y0 + i as i32 / t.rect.w();
                assert_eq!(*p, [if patch.contains_px(x, y) { 2 } else { 1 }; 4]);
            }
        }
    }

    /// Ask Core Animation to draw the submitted layers, including a patch
    /// across four tiles and narrow edge tiles. No window or screen is used.
    #[test]
    fn native_layers_preserve_orientation_channels_and_seams() {
        use crate::capture::{CGBitmapContextCreate, CGContextRelease};
        const W: usize = 271;
        const H: usize = 282;
        with_test_display((W as u32, H as u32), || {
            let root = OVERLAYS.with_borrow(|o| o[0].root);
            let frame = CGRect {
                origin: CGPoint { x: 0., y: 0. },
                size: CGSize { width: W as f64, height: H as f64 },
            };
            unsafe { msg1::<_, ()>(root, objc_sel(c"setFrame:"), frame) };
            let patch = PxRect::new(252, 250, 262, 269);
            paint_overlay(&[PxRect::new(0, 0, W as i32, H as i32)], |r, out| {
                for (i, p) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let x = r.x0 + i as i32 % r.w();
                    let y = r.y0 + i as i32 / r.w();
                    p.copy_from_slice(&[x as u8, y as u8, 77, 0]);
                }
            });
            paint_overlay(&[patch], |_, out| out.fill(21));
            let mut pixels = vec![0u8; W * H * 4];
            unsafe {
                let space = CGColorSpaceCreateDeviceRGB();
                let ctx = CGBitmapContextCreate(pixels.as_mut_ptr().cast(), W, H, 8, W * 4,
                    space, crate::capture::RGBA8_BITMAP_INFO);
                assert!(!ctx.is_null());
                let _: () = msg1(root, objc_sel(c"renderInContext:"), ctx);
                CGContextRelease(ctx);
                CGColorSpaceRelease(space);
            }
            for (i, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (i % W, i / W);
                let expected = if patch.contains_px(x as i32, y as i32) {
                    [21, 21, 21, 255]
                } else {
                    [x as u8, y as u8, 77, 255]
                };
                assert_eq!(*p, expected, "at {x}, {y}");
            }
        });
    }

    #[test]
    fn each_window_draws_the_pixels_its_pointer_addresses() {
        let mut fb = PixBuf::new(8, 5);
        for (i, pixel) in fb.as_raw_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel.copy_from_slice(&[i as u8, 0, 0, 255]);
        }
        for rect in [(0, 1, 4, 4), (4, 0, 4, 4), (0, 0, 8, 5)] {
            let v = Viewport { rect, scale: 2.0 };
            let mut tiles = tiles(v.bounds());
            update_tiles(&mut tiles, v.bounds(), &[PxRect::image(fb.dimensions())], &|r, out| {
                out.copy_from_slice(fb.crop(r.x0 as u32, r.y0 as u32, r.w() as u32, r.h() as u32).as_raw());
            });
            let pixels = &tiles[0].pixels;
            assert_eq!(pixels.len(), (rect.2 * rect.3 * 4) as usize);
            for y in 0..rect.3 {
                for x in 0..rect.2 {
                    let p = CGPoint { x: f64::from(x) / 2.0, y: f64::from(rect.3 - y) / 2.0 };
                    let (ix, iy) = v.client_pos(p);
                    let start = ((y * rect.2 + x) * 4) as usize;
                    assert_eq!(pixels[start..start + 4], fb.get_pixel(ix as u32, iy as u32));
                }
            }
        }
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::wheel_units;

    #[test]
    fn wheel_lines_and_trackpad_points_become_notches() {
        assert_eq!(wheel_units(1.0, false, false), 120, "a wheel notch");
        assert_eq!(wheel_units(-3.0, false, false), -360);
        assert_eq!(wheel_units(10.0, true, false), 120, "ten trackpad points a line");
        assert_eq!(wheel_units(2.5, true, false), 30);
        assert_eq!(wheel_units(0.01, true, false), 1, "never zero for a scroll");
        assert_eq!(wheel_units(0.0, true, false), 0, "a horizontal-only scroll is none");
        assert_eq!(wheel_units(10.0, true, true), -120, "natural scrolling undone");
    }
}
