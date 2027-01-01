//! Frosted capture controls. Sample the frozen desktop on a sparse grid
//! in panel coordinates so partial repaints have exactly the same tint.
use super::chrome::Ui;
use crate::objects::FRect;
use crate::pixbuf::PixBuf;
use crate::uifb::{C4, Fb};

pub(super) fn enabled() -> bool {
    #[cfg(target_os = "macos")]
    if crate::macos_objc::is_main_thread() {
        use crate::wind::{msg0, objc_cls, objc_sel};
        // Read once per capture. Both preferences request opaque controls.
        unsafe {
            let ws: *mut std::ffi::c_void = msg0(objc_cls(c"NSWorkspace"), objc_sel(c"sharedWorkspace"));
            let reduce: i8 = msg0(ws, objc_sel(c"accessibilityDisplayShouldReduceTransparency"));
            let contrast: i8 = msg0(ws, objc_sel(c"accessibilityDisplayShouldIncreaseContrast"));
            return reduce == 0 && contrast == 0;
        }
    }
    // Windows can keep its entire desktop in GDI bitmaps.
    !cfg!(windows)
}

type Rgb = [f32; 3];

fn sample(src: &PixBuf, x: f32, y: f32, step: f32, dark: bool) -> Rgb {
    let mut sum = [0.; 3];
    let offsets = [-0.9, -0.3, 0.3, 0.9];
    for dy in offsets {
        let py = ((y + dy * step) as u32).min(src.height() - 1);
        for dx in offsets {
            let px = ((x + dx * step) as u32).min(src.width() - 1);
            let p = src.get_pixel(px, py);
            for i in 0..3 {
                sum[i] += p[i] as f32 / 16.;
            }
        }
    }
    // Preserve chroma, limit luminance so icons stay readable on white
    // documents in dark mode and on dark wallpaper in light mode.
    let gray = (sum[0] + 2. * sum[1] + sum[2]) * 0.25;
    // Transmit more of the midtones while rolling off bright highlights.
    // All color correction happens on this small grid, not per pixel.
    let (base, light) = if dark {
        ([10., 12., 18.], gray * 0.36 / (1. + gray * 0.002))
    } else {
        ([164., 170., 181.], gray * 0.31)
    };
    std::array::from_fn(|i| base[i] + light + (sum[i] - gray) * 0.52)
}

#[inline]
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Only the material is cached, never the icons or a second desktop.
/// Each capture owns its cache and releases it as soon as it closes.
#[derive(Default)]
pub(crate) struct Cache(std::cell::RefCell<Vec<Panel>>);

struct Panel {
    key: (FRect, f32, f32, bool),
    pixels: Vec<[u8; 4]>,
}

pub(super) fn draw(f: &mut Fb, ui: &Ui, r: FRect, radius: f32, k: f32) {
    let Some((src, cache)) = f.backdrop else { return };
    let (l, t, b1, b2) = f.bounds();
    let (l, t) = (l.max(r.x as i32), t.max(r.y as i32));
    let (right, bottom) = (b1.min(r.x1() as i32), b2.min(r.y1() as i32));
    if l >= right || t >= bottom || k <= 0. {
        return;
    }
    let (x0, y0, w) = (r.x as i32, r.y as i32, r.w as usize);
    let n = w * r.h as usize;
    const LIMIT: usize = 256 * 1024; // 1 MiB of RGBA, at most
    if k < 1. || n > LIMIT / 2 {
        shade(src, ui, r, radius, (l, t, right, bottom), &mut |x, y, c| f.blend_px(x, y, c.fade(k)));
        return;
    }
    let key = (r, radius, ui.s, ui.th.dark);
    let mut cache = cache.0.borrow_mut();
    let idx = cache.iter().position(|p| p.key == key).unwrap_or_else(|| {
        while cache.len() >= 8 || cache.iter().map(|p| p.pixels.len()).sum::<usize>() + n > LIMIT {
            cache.remove(0);
        }
        let mut pixels = vec![[0; 4]; n];
        let full = (x0, y0, r.x1() as i32, r.y1() as i32);
        shade(src, ui, r, radius, full, &mut |x, y, c| {
            pixels[(y - y0) as usize * w + (x - x0) as usize] = [c.r, c.g, c.b, c.a];
        });
        cache.push(Panel { key, pixels });
        cache.len() - 1
    });
    let src = &cache[idx].pixels;
    for y in t..bottom {
        let offset = (y - y0) as usize * w + (l - x0) as usize;
        let row = &src[offset..offset + (right - l) as usize];
        // A rounded rectangle has one contiguous opaque span in each row.
        let mut opaque = 0..0;
        if f.order == crate::raster::Order::Rgba
            && let Some(a) = row.iter().position(|p| p[3] == 255)
        {
            let b = row.iter().rposition(|p| p[3] == 255).unwrap() + 1;
            let dst = ((y - f.oy) as usize * f.stride + (l - f.ox) as usize + a) * 4;
            f.d[dst..dst + (b - a) * 4].copy_from_slice(row[a..b].as_flattened());
            opaque = a..b;
        }
        for i in (0..opaque.start).chain(opaque.end..row.len()) {
            let [r, g, b, a] = row[i];
            if a != 0 {
                f.blend_px(l + i as i32, y, C4::new(r, g, b, a));
            }
        }
    }
}

fn shade(
    src: &PixBuf,
    ui: &Ui,
    r: FRect,
    radius: f32,
    (l, t, right, bottom): (i32, i32, i32, i32),
    put: &mut dyn FnMut(i32, i32, C4),
) {
    let step = ui.px(12.).max(1.);
    // Anchor the grid to the panel even when a small part of a large
    // uncached panel is dirty. Include the refracted samples at its edges.
    let rad = radius.min(r.h.min(r.w) / 2.);
    let span = |start: i32, end: i32, origin: f32, len: f32| {
        let first = ((start as f32 - origin - rad) / step) as usize;
        let last = ((end as f32 - origin + rad).min(len) / step).ceil() as usize;
        first..last + 1
    };
    let xs = span(l, right, r.x, r.w);
    let ys = span(t, bottom, r.y, r.h);
    let stride = xs.len();
    let mut grid = Vec::with_capacity(stride * ys.len());
    for y in ys.clone() {
        for x in xs.clone() {
            grid.push(sample(src, r.x + x as f32 * step, r.y + y as f32 * step, step, ui.th.dark));
        }
    }
    // The outer lip catches light from the top left. Refract a narrow
    // band of the blurred image inwards along the rounded edge.
    let half = (r.w / 2., r.h / 2.);
    let edge = |v: f32, h: f32| (v.abs() - h + rad).max(0.).copysign(v);
    for y in t..bottom {
        let py = y as f32 + 0.5 - r.y;
        let dy = edge(py - half.1, half.1);
        let sheen = 11. * (1. - py / r.h);
        for x in l..right {
            let px = x as f32 + 0.5 - r.x;
            let dx = edge(px - half.0, half.0);
            let dist = (dx * dx + dy * dy).sqrt();
            let d = rad - dist;
            if d <= -0.5 {
                continue;
            }
            let depth = d.max(0.) / ui.s;
            let bevel = (1. - depth / 6.).max(0.).powi(2);
            let bend = bevel * 0.68;
            let u = (px - dx * bend) / step;
            let v = (py - dy * bend) / step;
            let i = (v as usize - ys.start) * stride + (u as usize - xs.start);
            let row = |i: usize| mix(grid[i], grid[i + 1], u.fract());
            let rgb = mix(row(i), row(i + stride), v.fract());
            let light = (0.56 * dx + 0.83 * dy) / dist.max(1.);
            let rim = (1.35 - depth).clamp(0., 1.) * (0.16 + 0.54 * (-light).max(0.) + 0.32 * light.max(0.));
            let channel = |c: f32| {
                let body = c + sheen - bevel * (12. + 19. * light);
                (body + (255. - body) * rim) as u8
            };
            let a = (255. * (d + 0.5).min(1.)).round() as u8;
            put(x, y, C4::new(channel(rgb[0]), channel(rgb[1]), channel(rgb[2]), a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{raster::Order, theme};

    #[test]
    fn frosted_panel_tracks_the_backdrop_without_tile_seams() {
        let (w, h) = (119, 49);
        let mut src = PixBuf::from_pixel(w, h, [222, 75, 110, 255]);
        for row in src.as_raw_mut().chunks_exact_mut(w as usize * 4) {
            for p in row[60 * 4..].as_chunks_mut::<4>().0 {
                p.copy_from_slice(&[35, 99, 221, 255]);
            }
        }
        for th in [theme::LIGHT, theme::DARK] {
            let ui = Ui { th: &th, s: 1.25, font: None };
            let cache = Cache::default();
            let render = |ox, width, opacity| {
                let mut out = vec![0; width * h as usize * 4];
                let mut f = Fb::with_origin(&mut out, width, ox, 0, Order::Rgba);
                f.backdrop = Some((&src, &cache));
                draw(&mut f, &ui, FRect { x: 1., y: 2., w: 117., h: 45. }, 22.5, opacity);
                out
            };
            // A fading panel bypasses the cache like a large setup panel.
            for opacity in [0.75, 1.] {
                let full = render(0, w as usize, opacity);
                let part = render(54, 47, opacity);
                for (a, b) in full.chunks_exact(4 * w as usize).zip(part.as_chunks::<188>().0) {
                    assert_eq!(&a[54 * 4..101 * 4], b);
                }
            }
            let full = render(0, w as usize, 1.);
            let pixel = |x: usize| &full[(24 * w as usize + x) * 4..][..4];
            assert!(pixel(24)[0] > pixel(24)[2] && pixel(95)[0] < pixel(95)[2]);
            assert_eq!(full[3], 0);
            assert_eq!(pixel(24)[3], 255);
        }
    }
}
