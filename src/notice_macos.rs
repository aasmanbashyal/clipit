//! macOS: the notice in a transparent, non-activating panel
//! ([`crate::wind::Layer`]) above other windows and out of screen capture
//! (`NSWindowSharingNone`), bottom-centre of the screen's visible frame
//! (clear of the Dock and the menu bar). A plain note lets clicks
//! through; one with buttons takes them. AppKit windows live on the main
//! thread, where the daemon's driver calls [`show`] and, every tick,
//! [`tick`] (which fades the note and carries out its clicks).
//!
//! Geometry: callers pass the shared code's pixels (points × the backing
//! factor, see `capture::pts`); the panel is placed in points and drawn at
//! the screen's density, the UI size on top.
#![cfg_attr(test, allow(dead_code))] // tests record notes instead (`notice::take_shown`)

use super::{act_at, act_layout, opacity, place_note, render_note, work_area, ActLayout, Next, Note, NoteAct, FADE_IN};
use crate::capture::{CGRect, IRect};
use crate::objects::Pt;
use crate::theme::Theme;
use crate::wind::{msg0, objc_cls, objc_sel, AuxKind, Layer};
use core::ffi::c_void;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

/// Clicks on the panel (window px), for the next tick.
#[derive(Default)]
struct Input {
    /// Pixels per point it is drawn at.
    scale: f64,
    pressed: Option<Pt>,
    clicks: Vec<Pt>,
}

struct Up {
    note: Note,
    th: Theme,
    /// Pixels per point, and the UI scale (pixels per logical px).
    px: f32,
    work: IRect,
    since: Instant,
    k: f32,
    layout: Option<ActLayout>,
}

struct Win {
    layer: Layer,
    /// The layer lets clicks through (a plain note).
    through: bool,
    input: Rc<RefCell<Input>>,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
    static UP: RefCell<Option<Up>> = const { RefCell::new(None) };
}

/// A layer that lets clicks through or takes them (made again when that
/// changes: AppKit's flag is set once, at creation, in `Layer::new`).
fn layer_for(through: bool) -> Option<()> {
    WIN.with(|w| {
        let mut w = w.borrow_mut();
        if w.as_ref().is_some_and(|w| w.through == through) {
            return Some(());
        }
        *w = None;
        let layer = Layer::new(through, true).map_err(|e| eprintln!("rustshot: no notice window: {e:#}")).ok()?;
        let input = Rc::new(RefCell::new(Input { scale: 1.0, ..Default::default() }));
        let inp = input.clone();
        layer.on_pointer(move |ev| {
            let mut b = inp.borrow_mut();
            let p = Pt::new((ev.local.0 * b.scale) as f32, (ev.local.1 * b.scale) as f32);
            match ev.kind {
                AuxKind::Down => b.pressed = Some(p),
                AuxKind::Drag => {}
                AuxKind::Up => {
                    if b.pressed.take().is_some() {
                        b.clicks.push(p);
                    }
                }
            }
        });
        *w = Some(Win { layer, through, input });
        Some(())
    })
}

/// Screens' frames and visible frames (Quartz points, y down).
fn screens() -> Vec<(IRect, IRect)> {
    let flip = crate::capture::main_display_height();
    let q = |r: CGRect| -> IRect {
        let y = flip - (r.origin.y + r.size.height);
        (r.origin.x.round() as i32, y.round() as i32, r.size.width.max(0.0).round() as u32, r.size.height.max(0.0).round() as u32)
    };
    // SAFETY: AppKit on the main thread; NSScreen's array is autoreleased.
    unsafe {
        let arr: *mut c_void = msg0(objc_cls(c"NSScreen"), objc_sel(c"screens"));
        crate::macos_objc::items(arr)
            .into_iter()
            .map(|s| {
                let f: CGRect = crate::macos_objc::msg_big0(s, objc_sel(c"frame"));
                let v: CGRect = crate::macos_objc::msg_big0(s, objc_sel(c"visibleFrame"));
                (q(f), q(v))
            })
            .collect()
    }
}

/// The visible frame (points) of the screen at `at` (points).
fn work_at(at: (i32, i32)) -> IRect {
    let sc = screens();
    let mons: Vec<IRect> = sc.iter().map(|s| s.0).collect();
    let mon = work_area(&mons, None, at);
    let vis = sc.iter().find(|s| s.0 == mon).map(|s| s.1);
    work_area(&[mon], vis, at)
}

pub fn show(note: Note, at: (i32, i32), th: Theme) -> bool {
    if !crate::macos_objc::is_main_thread() {
        return false;
    }
    // The shared code's pixels to points.
    let k = crate::capture::backing().max(1.0);
    let at = ((f64::from(at.0) / k).round() as i32, (f64::from(at.1) / k).round() as i32);
    let work = work_at(at);
    let px = crate::rec::macos::backing_scale_at(f64::from(work.0 + work.2 as i32 / 2), f64::from(work.1 + work.3 as i32 / 2)) as f32;
    let px = px.clamp(1.0, 4.0);
    put_up(note, th, px, work, Instant::now())
}

fn put_up(note: Note, th: Theme, px: f32, work: IRect, since: Instant) -> bool {
    if layer_for(note.actions.is_empty()).is_none() {
        return false;
    }
    let s = crate::uisize::apply(px);
    let layout = (!note.actions.is_empty()).then(|| act_layout(&note, s));
    WIN.with(|w| {
        if let Some(w) = w.borrow().as_ref() {
            let mut i = w.input.borrow_mut();
            i.scale = f64::from(px);
            i.clicks.clear();
            i.pressed = None;
        }
    });
    // Render the card once. Only the panel opacity changes during a fade.
    let hover = note.thumb.as_ref().map(|_| NoteAct::Card);
    let (w, h, pixels) = render_note(&note, &th, s, 1.0, hover);
    let pts = ((w as f32 / px).round() as u32, (h as f32 / px).round() as u32);
    let (x, y) = place_note(work, &note, pts);
    let k = opacity(since.elapsed(), note.ttl).unwrap_or(0.0);
    WIN.with_borrow_mut(|win| {
        if let Some(win) = win {
            win.layer.set_alpha(k);
            win.layer.put((f64::from(x), f64::from(y)), f64::from(px), w, h, pixels);
        }
    });
    UP.set(Some(Up { note, th, px, work, since, k, layout }));
    true
}

pub fn replace(note: Note) -> bool {
    let Some((th, px, work)) = UP.with(|u| u.borrow().as_ref().map(|u| (u.th, u.px, u.work))) else { return false };
    let now = Instant::now();
    // On screen already: no second fade-in.
    put_up(note, th, px, work, now.checked_sub(FADE_IN).unwrap_or(now))
}

pub fn showing() -> bool {
    UP.with_borrow(Option::is_some)
}

pub fn hide() {
    UP.with(|u| *u.borrow_mut() = None);
    super::forget_picture();
    WIN.with(|w| {
        if let Some(w) = w.borrow_mut().as_mut() {
            w.layer.hide();
        }
    });
}

/// A click at `p` (window px) on a button: carry it out.
fn click(p: Pt) {
    let job = UP.with(|u| {
        let u = u.borrow();
        let up = u.as_ref()?;
        Some((act_at(up.layout.as_ref()?, p)?, up.note.clone(), up.th))
    });
    let Some((a, note, th)): Option<(NoteAct, Note, Theme)> = job else { return };
    match super::run_note_action(&note, a, th) {
        Next::Keep => {}
        Next::Show(n) => {
            replace(n);
        }
        Next::Hide => hide(),
    }
}

/// No timer while the card is steady. Clicks wake the pump independently.
pub(crate) fn deadline(last_tick: Instant) -> Option<Instant> {
    UP.with_borrow(|up| {
        let up = up.as_ref()?;
        let fade_out = up.since + up.note.ttl;
        Some(if up.k == 1.0 && last_tick < fade_out {
            fade_out
        } else {
            last_tick + std::time::Duration::from_millis(crate::wind::FAST_TICK_MS)
        })
    })
}

pub fn tick() {
    let clicks = WIN.with_borrow(|w| w.as_ref().map(|w| std::mem::take(&mut w.input.borrow_mut().clicks)).unwrap_or_default());
    for c in clicks {
        click(c);
    }
    let expired = UP.with_borrow_mut(|u| {
        let Some(up) = u else { return false };
        let Some(k) = opacity(up.since.elapsed(), up.note.ttl) else { return true };
        if up.k != k {
            up.k = k;
            WIN.with_borrow(|w| {
                if let Some(w) = w {
                    w.layer.set_alpha(k);
                }
            });
        }
        false
    });
    if expired {
        hide();
    }
}
