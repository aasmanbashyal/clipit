//! macOS: each pin a borderless, non-activating panel at the floating
//! level (`wind::Layer`, above other windows, on every Space) on the main
//! thread. Drag to move, click × or double-click to dismiss.
//! The daemon handles pointer events on its next tick.
//!
//! Geometry: the shared code's pixels are points × the backing factor
//! (`capture::backing`); the panel is placed in points and drawn at that
//! factor, so a pin at 100 % shows the capture pixel for pixel.
#![cfg_attr(test, allow(dead_code))] // tests record pins instead (`pin::take_opened`)

use super::{dragged, is_double, is_drag, render, Frame};
use crate::pixbuf::PixBuf;
use crate::theme::Theme;
use crate::raster::Order;
use crate::uifb::{C4, Fb};
use crate::wind::{AuxEv, AuxKind, Layer};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

type Events = Rc<RefCell<Vec<AuxEv>>>;

/// The control belongs to the panel, never to the captured image.
struct CloseButton {
    center: f32,
    scale: f32,
}

impl CloseButton {
    fn new(scale: f32) -> Self {
        Self { center: Frame::at(scale).inset() as f32 + 2. * scale, scale }
    }

    fn draw(&self, fb: &mut Fb) {
        let (c, s) = (self.center, self.scale);
        let white = C4::rgb(255, 255, 255);
        fb.fill_circle(c, c, 11.5 * s, white);
        fb.fill_circle(c, c, 10.25 * s, C4::rgb(33, 35, 39));
        crate::icon_path::draw_icon(fb, "x", c - 8. * s, c - 8. * s, 16. * s, white);
    }

    fn hit(&self, local: (f64, f64), backing: f64) -> bool {
        let x = (local.0 * backing) as f32 - self.center;
        let y = (local.1 * backing) as f32 - self.center;
        x * x + y * y <= (14. * self.scale).powi(2)
    }
}

enum Press {
    Close,
    Move { start: (i32, i32), origin: (i32, i32), moved: bool },
}

struct Pin {
    layer: Layer,
    /// Pixels per point.
    k: f64,
    s: f32,
    /// The image's top-left (pixels).
    origin: (i32, i32),
    /// Pointer events since the last tick.
    events: Events,
    close: CloseButton,
    press: Option<Press>,
    /// The last click (time, pixels), for a double-click.
    last: Option<(Instant, (i32, i32))>,
}

impl Pin {
    fn position(&self) -> (f64, f64) {
        let (x, y) = Frame::at(self.s).window_pos(self.origin);
        (f64::from(x) / self.k, f64::from(y) / self.k)
    }
}

thread_local! {
    static PINS: RefCell<Vec<Pin>> = const { RefCell::new(Vec::new()) };
}

fn report() {
    super::set_count(PINS.with(|p| p.borrow().len()));
}

pub fn open(img: Arc<PixBuf>, at: (i32, i32), th: Theme) -> bool {
    if !crate::macos_objc::is_main_thread() {
        return false;
    }
    let layer = match Layer::new(false, false) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("clipit: no pin window: {e:#}");
            return false;
        }
    };
    let events: Events = Rc::new(RefCell::new(Vec::new()));
    let ev = events.clone();
    layer.on_pointer(move |e| ev.borrow_mut().push(e));
    let k = crate::capture::backing().max(1.0);
    let s = crate::uisize::apply(k as f32);
    let (w, h, mut px) = render(&img, &th, s);
    if px.is_empty() {
        return false;
    }
    let close = CloseButton::new(s);
    close.draw(&mut Fb::with_origin(&mut px, w as usize, 0, 0, Order::Bgra));
    let mut pin = Pin { layer, k, s, origin: at, events, close, press: None, last: None };
    pin.layer.put(pin.position(), k, w, h, px);
    PINS.with(|p| p.borrow_mut().push(pin));
    report();
    true
}

pub fn close_all() {
    let pins = PINS.with(|p| std::mem::take(&mut *p.borrow_mut()));
    drop(pins);
    report();
}

/// Defer dismissal until the panel's pointer callback has returned.
pub fn tick() {
    let mut closed = Vec::new();
    PINS.with(|p| {
        let Ok(mut pins) = p.try_borrow_mut() else { return };
        for (i, pin) in pins.iter_mut().enumerate() {
            let evs = std::mem::take(&mut *pin.events.borrow_mut());
            for AuxEv { kind, local, global: g } in evs {
                let at = ((g.0 * pin.k).round() as i32, (g.1 * pin.k).round() as i32);
                match kind {
                    AuxKind::Down => {
                        pin.press = Some(if pin.close.hit(local, pin.k) {
                            Press::Close
                        } else {
                            Press::Move { start: at, origin: pin.origin, moved: false }
                        });
                    }
                    AuxKind::Drag => {
                        if let Some(Press::Move { start, origin, moved }) = &mut pin.press
                            && (*moved || is_drag(*start, at))
                        {
                            *moved = true;
                            pin.last = None;
                            pin.origin = dragged(*origin, *start, at);
                            pin.layer.move_to(pin.position());
                        }
                    }
                    AuxKind::Up => {
                        match pin.press.take() {
                            Some(Press::Close) if pin.close.hit(local, pin.k) => {
                                closed.push(i);
                                break;
                            }
                            Some(Press::Move { moved: false, .. }) => {}
                            _ => continue,
                        }
                        let now = Instant::now();
                        if let Some((t, p)) = pin.last
                            && is_double(now.duration_since(t).as_millis(), (at.0 - p.0, at.1 - p.1))
                        {
                            closed.push(i);
                            break;
                        }
                        pin.last = Some((now, at));
                    }
                }
            }
        }
        // Dropped here, out of the panels' own event handling.
        for i in closed.iter().rev() {
            pins.remove(*i);
        }
    });
    if !closed.is_empty() {
        report();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_close_button_and_hit_target_scale_together() {
        for (k, s) in [(1., 1.), (2., 2.), (2., 1.5), (1., 1.25)] {
            let b = CloseButton::new(s);
            let p = f64::from(b.center) / k;
            assert!(b.hit((p, p), k));
            assert!(b.hit((p + f64::from(13. * s) / k, p), k));
            assert!(!b.hit((p, p + f64::from(15. * s) / k), k));
            let mut pixels = vec![0; 128 * 128 * 4];
            b.draw(&mut Fb::with_origin(&mut pixels, 128, 0, 0, Order::Bgra));
            let c = b.center as usize;
            let at = |x| pixels[(c * 128 + x) * 4];
            assert!(at(c) > 190, "white cross at {s}");
            assert!(at(c + (7. * s) as usize) < 55, "dark field at {s}");
            assert_eq!(at(c + (14. * s) as usize), 0);
        }
    }
}
