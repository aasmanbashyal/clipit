//! macOS capture: Quartz display enumeration, ScreenCaptureKit
//! desktop snapshots and the global cursor position (replaces xcap/GDI).
//!
//! Units: Quartz works in points (origin at the top-left of the main
//! display, y down). Everything this module hands to the shared code —
//! [`monitors`], [`cursor_pos`], the rects [`gdi_capture`] takes — is in
//! pixels: points × [`backing`] (see [`super::pts`]), so a Retina screen
//! is captured and edited at its full density. `wind_macos`, the recorder
//! and the camera bubble convert back to points with [`to_points`] /
//! [`to_points_i`] / [`from_points`] where they call AppKit.

use super::*;

use core::ffi::c_void;
use std::sync::atomic::Ordering;

// --- CoreGraphics geometry ------------------------------------------------

/// Quartz point (window/server coordinates, y down).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

/// Quartz size (points).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct CGSize {
    pub width: f64,
    pub height: f64,
}

/// Quartz rectangle in points (origin + size).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

/// CGImage.h: kCGImageByteOrder32Big | kCGImageAlphaPremultipliedLast.
/// 3 << 12 is *16*-bit big endian and rejects RGBA8 bitmap contexts.
pub const RGBA8_BITMAP_INFO: u32 = (4 << 12) | 1;

// --- FFI ------------------------------------------------------------------

// `cargo check` compiles this per cross-target without linking; the symbols
// resolve on a real mac against the named system frameworks.
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(id: u32) -> CGRect;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayCopyDisplayMode(id: u32) -> *mut c_void;
    fn CGDisplayModeGetPixelWidth(mode: *mut c_void) -> usize;
    fn CGDisplayModeGetWidth(mode: *mut c_void) -> usize;
    fn CGDisplayModeRelease(mode: *mut c_void);
    // Compatibility only for systems without SCScreenshotManager's rect API.
    fn CGWindowListCreateImage(
        rect: CGRect,
        list_option: u32,
        window_id: u32,
        image_option: u32,
    ) -> *mut c_void;
    fn CGImageGetWidth(image: *mut c_void) -> usize;
    fn CGImageGetHeight(image: *mut c_void) -> usize;
    fn CGImageRelease(image: *mut c_void);
    static kCGColorSpaceSRGB: *const c_void;
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    pub(crate) fn CGBitmapContextCreate(
        data: *mut c_void, w: usize, h: usize, bits: usize, stride: usize,
        space: *const c_void, info: u32,
    ) -> *const c_void;
    fn CGContextDrawImage(ctx: *const c_void, rect: CGRect, image: *mut c_void);
    pub(crate) fn CGContextRelease(ctx: *const c_void);
    fn CGEventCreate(source: *mut c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *mut c_void) -> CGPoint;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

// --- public API -----------------------------------------------------------

/// No per-process DPI switch exists on macOS: Quartz reports points
/// everywhere; this module scales them to pixels itself.
pub fn enable_dpi_awareness() {}

/// Pixels per point of display `id` (`CGDisplayModeGetPixelWidth /
/// GetWidth`: 2 on Retina, also in scaled modes; 1 when unknown).
/// `CGDisplayPixelsWide` would not do: it reports points in HiDPI modes.
pub fn display_scale(id: u32) -> f64 {
    unsafe {
        let m = CGDisplayCopyDisplayMode(id);
        if m.is_null() {
            return 1.0;
        }
        let s = super::pts::mode_scale(CGDisplayModeGetPixelWidth(m), CGDisplayModeGetWidth(m));
        CGDisplayModeRelease(m);
        s
    }
}

/// The active displays and their bounds (points).
fn displays() -> Vec<(u32, CGRect)> {
    unsafe {
        let mut ids = [0u32; 32];
        let mut count = 0u32;
        if CGGetActiveDisplayList(32, ids.as_mut_ptr(), &mut count) != 0 {
            return Vec::new();
        }
        ids[..(count as usize).min(32)].iter().map(|&id| (id, CGDisplayBounds(id))).collect()
    }
}

/// Pixels per point of the shared code's coordinates: the largest scale
/// of the active displays (see [`super::pts`]).
pub fn backing() -> f64 {
    let scales: Vec<f64> = displays().iter().map(|d| display_scale(d.0)).collect();
    super::pts::factor(&scales)
}

/// A rect of the shared code (pixels) in global points.
pub fn to_points(r: IRect) -> (f64, f64, f64, f64) {
    super::pts::rect_pt(r, backing())
}

/// [`to_points`] in whole points.
pub fn to_points_i(r: IRect) -> IRect {
    super::pts::rect_pt_i(r, backing())
}

/// A rect in global points as the shared code's pixels.
pub fn from_points(r: (f64, f64, f64, f64)) -> IRect {
    super::pts::rect_px(r, backing())
}

/// Active displays via `CGGetActiveDisplayList`, in pixels (points ×
/// [`backing`]; every monitor's `scale` is that factor, the density its
/// shot is drawn at), sorted by (x, y) so `screenN` numbering in the CLI
/// stays stable across calls.
pub fn monitors() -> Result<Vec<MonInfo>> {
    let ds = displays();
    if ds.is_empty() {
        return Err(anyhow!("no monitors found"));
    }
    let k = super::pts::factor(&ds.iter().map(|d| display_scale(d.0)).collect::<Vec<_>>());
    let primary = unsafe { CGMainDisplayID() };
    let mut out: Vec<MonInfo> = ds
        .iter()
        .map(|&(id, b)| {
            let (x, y, w, h) = super::pts::rect_px((b.origin.x, b.origin.y, b.size.width, b.size.height), k);
            MonInfo { x, y, w, h, scale: k as f32, primary: id == primary }
        })
        .collect();
    crate::sort::by_key(&mut out, |m| (m.x, m.y));
    Ok(out)
}

/// macOS 15.2+ can take a single snapshot across displays in screen points.
/// Probe the class method at runtime so macOS 11–15.1 can still start.
fn screenshot_manager() -> Option<*mut c_void> {
    use crate::wind::{msg1, objc_cls, objc_sel};
    if !crate::rec::macos::available() {
        return None;
    }
    let cls = objc_cls(c"SCScreenshotManager");
    let sel = objc_sel(c"captureImageInRect:completionHandler:");
    let supports: i8 = unsafe { msg1(cls, objc_sel(c"respondsToSelector:"), sel) };
    (supports != 0).then_some(cls)
}

/// Check permission before asking for pixels. Quartz can return a valid
/// wallpaper-only image when access is denied. Never open an editor over it.
pub fn gdi_capture(x: i32, y: i32, w: u32, h: u32) -> Result<PixBuf> {
    use crate::macos_objc as oc;
    use crate::wind::{msg2, objc_sel};
    if w == 0 || h == 0 {
        return Err(anyhow!("empty capture region"));
    }
    crate::rec::macos::screen_access()?;
    let _pool = oc::Pool::new();
    let (px, py, pw, ph) = to_points((x, y, w, h));
    let rect = CGRect { origin: CGPoint { x: px, y: py }, size: CGSize { width: pw, height: ph } };
    if let Some(manager) = screenshot_manager() {
        // The image is borrowed only for the duration of the callback.
        // Send owned pixels, so even a late reply after timeout is safe.
        let (block, rx) = oc::completion(2, move |args| unsafe {
            if args[0] == 0 {
                let reason = oc::error_text(args[1] as *mut c_void);
                Err(anyhow!("ScreenCaptureKit: {reason}"))
            } else {
                decode(args[0] as *mut c_void, w, h)
            }
        });
        unsafe {
            let _: () = msg2(manager, objc_sel(c"captureImageInRect:completionHandler:"), rect, block.as_ptr());
        }
        // A denial or timeout must never trigger a second capture API.
        return rx.recv_timeout(std::time::Duration::from_secs(5))
            .map_err(|_| anyhow!("ScreenCaptureKit did not answer"))?;
    }
    unsafe {
        let image = CGWindowListCreateImage(rect, 1, 0, 0);
        if image.is_null() {
            return Err(anyhow!("screen capture failed"));
        }
        let out = decode(image, w, h);
        CGImageRelease(image);
        out
    }
}

/// Global cursor position in pixels (`CGEventCreate` never fails in
/// practice; fall back to the main display origin if it somehow does).
pub fn cursor_pos() -> (i32, i32) {
    unsafe {
        let ev = CGEventCreate(core::ptr::null_mut());
        if ev.is_null() {
            return (0, 0);
        }
        let p = CGEventGetLocation(ev);
        CFRelease(ev);
        let k = backing();
        (super::pts::px(p.x, k), super::pts::px(p.y, k))
    }
}

/// Height of the main display in points — the flip factor Cocoa needs to
/// map Quartz top-down rects to `NSWindow` bottom-up frames (used by
/// `wind_macos`, which would otherwise have to re-declare CGDisplayBounds).
pub fn main_display_height() -> f64 {
    unsafe {
        let b = CGDisplayBounds(CGMainDisplayID());
        b.size.height
    }
}

/// Full and usable frames in Quartz coordinates, including the menu bar,
/// Dock and the display cutout in the excluded area. Call on the main thread.
pub fn screen_frames(scale: f64) -> Vec<(IRect, IRect)> {
    use crate::macos_objc::{items, msg_big0};
    use crate::wind::{msg0, msg1, objc_cls, objc_sel};
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Insets { top: f64, left: f64, bottom: f64, right: f64 }

    let flip = main_display_height();
    let rect = |r: CGRect| (r.origin.x, flip - r.origin.y - r.size.height, r.size.width, r.size.height);
    // NSScreen uses a bottom-left origin. Convert the two edges before
    // rounding so all displays use the same pixel grid as the capture.
    unsafe {
        let arr: *mut c_void = msg0(objc_cls(c"NSScreen"), objc_sel(c"screens"));
        let safe = objc_sel(c"safeAreaInsets");
        items(arr).into_iter().map(|s| {
            let full = rect(msg_big0(s, objc_sel(c"frame")));
            let (x, y, w, h) = rect(msg_big0(s, objc_sel(c"visibleFrame")));
            let has_safe: i8 = msg1(s, objc_sel(c"respondsToSelector:"), safe);
            let i: Insets = if has_safe != 0 { msg_big0(s, safe) } else { Insets::default() };
            let (l, t) = (x.max(full.0 + i.left), y.max(full.1 + i.top));
            let (r, b) = ((x + w).min(full.0 + full.2 - i.right), (y + h).min(full.1 + full.3 - i.bottom));
            (pts::rect_px(full, scale), pts::rect_px((l, t, r - l, b - t), scale))
        }).collect()
    }
}

/// Activate the process and raise our overlay so it receives key events.
/// Only ever called from driver callbacks on the pump thread (inside the
/// loop's autorelease pool); a zero `MAIN_WINDOW` means `run` has exited.
pub fn focus_our_window() {
    use crate::wind::{msg0, msg1, objc_cls, objc_sel};

    unsafe {
        let window = crate::wind::MAIN_WINDOW.load(Ordering::SeqCst) as *mut c_void;
        if window.is_null() {
            return;
        }
        let cls = objc_cls(c"NSApplication");
        if cls.is_null() {
            return;
        }
        let app: *mut c_void = msg0(cls, objc_sel(c"sharedApplication"));
        if app.is_null() {
            return;
        }
        let _: () = msg1(app, objc_sel(c"activateIgnoringOtherApps:"), 1i64);
        let _: () = msg1(
            window,
            objc_sel(c"makeKeyAndOrderFront:"),
            core::ptr::null_mut::<c_void>(),
        );
    }
}

// --- image decode ---------------------------------------------------------

/// Render the borrowed image into an explicit sRGB RGBA buffer. CoreGraphics
/// handles row padding, wide-gamut displays and mixed-DPI resampling.
unsafe fn decode(image: *mut c_void, w: u32, h: u32) -> Result<PixBuf> {
    unsafe {
        if CGImageGetWidth(image) == 0 || CGImageGetHeight(image) == 0 {
            return Err(anyhow!("capture produced an empty image"));
        }
        let mut pixels = PixBuf::new(w, h);
        let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        if space.is_null() {
            return Err(anyhow!("sRGB color space unavailable"));
        }
        let ctx = CGBitmapContextCreate(
            pixels.as_raw_mut().as_mut_ptr().cast(), w as usize, h as usize,
            8, w as usize * 4, space, RGBA8_BITMAP_INFO, // 32Big | premultipliedLast
        );
        CGColorSpaceRelease(space);
        if ctx.is_null() {
            return Err(anyhow!("could not allocate screenshot context"));
        }
        let bounds = CGRect {
            origin: CGPoint::default(),
            size: CGSize { width: f64::from(w), height: f64::from(h) },
        };
        CGContextDrawImage(ctx, bounds, image);
        CGContextRelease(ctx);
        for pixel in pixels.as_raw_mut().as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_round_trip_preserves_orientation_and_channels() {
        unsafe extern "C" {
            fn CGBitmapContextCreateImage(ctx: *const c_void) -> *mut c_void;
        }
        let mut rgba: [u8; 8] = [255, 0, 0, 255, 0, 0, 255, 255];
        unsafe {
            let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            let ctx = CGBitmapContextCreate(rgba.as_mut_ptr().cast(), 1, 2, 8, 4, space, RGBA8_BITMAP_INFO);
            CGColorSpaceRelease(space);
            assert!(!ctx.is_null());
            let image = CGBitmapContextCreateImage(ctx);
            CGContextRelease(ctx);
            assert!(!image.is_null());
            let out = decode(image, 1, 2).unwrap();
            CGImageRelease(image);
            assert_eq!(out.as_raw().as_slice(), &rgba);
        }
    }
}
