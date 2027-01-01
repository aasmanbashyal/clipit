//! One capture-frame C for native app icons, tray indicators and Settings.
//! The macOS menu-bar variant is an alpha mask tinted by AppKit.

const MINT: [u8; 3] = [99, 255, 207];
const RED: [u8; 3] = [255, 76, 83];

pub fn rgba(size: u32, recording: bool) -> Vec<u8> {
    render(size, recording, false)
}

fn render(size: u32, recording: bool, template: bool) -> Vec<u8> {
    let n = size as f32;
    let half = n * 0.5;
    // Snap the straight strokes to whole pixels even at 16, 20 and 24 px.
    let outer = (n * if template { 0.44 } else { 0.3125 }).round();
    let stroke = (outer / 3.0).round().max(2.0);
    let radius = outer * 0.5;
    let weight = stroke * 0.5;
    let dot = if recording { RED } else { MINT };
    let dot_r = outer * if recording { 0.45 } else { 0.29 };
    let coverage = |distance: f32| (0.5 - distance).clamp(0., 1.);
    let mut out = Vec::with_capacity(size as usize * size as usize * 4);
    for row in 0..size {
        let y = row as f32 + 0.5 - half;
        for col in 0..size {
            let x = col as f32 + 0.5 - half;
            let length = |x: f32, y: f32| (x * x + y * y).sqrt();
            let rounded = |straight: f32| {
                let (u, v) = (x.abs() - straight, y.abs() - straight);
                length(u.max(0.), v.max(0.)) + u.max(v).min(0.)
            };
            // On the open side measure from the nearest round end cap.
            let distance = if x > 0. && y.abs() < radius {
                length(x - outer + weight, y.abs() - radius)
            } else {
                (rounded(radius) - radius + weight).abs()
            };
            let frame = coverage(distance - weight);
            let centre = coverage(length(x, y) - dot_r);
            let px = if template {
                [0, 0, 0, (frame.max(centre) * 255.).round() as u8]
            } else {
                let t = 2. * y / n + 1.;
                let mix = |base: f32, c: u8| {
                    let v = base + frame * (255. - base);
                    (v + centre * (f32::from(c) - v)).round() as u8
                };
                let alpha = coverage(rounded(n * 0.27) - n * 0.23);
                [
                    mix(46. + 5. * t, dot[0]),
                    mix(104. - 37. * t, dot[1]),
                    mix(244. - 35. * t, dot[2]),
                    (alpha * 255.).round() as u8,
                ]
            };
            out.extend_from_slice(if px[3] == 0 { &[0; 4] } else { &px });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pngfile::{Color, encode};
    use std::fs;
    use std::path::Path;

    #[test]
    fn icon_stays_legible_at_tray_sizes() {
        for n in [16, 20, 22, 24, 32, 36, 48, 64] {
            let c = n / 2;
            for recording in [false, true] {
                let b = rgba(n, recording);
                let px = |x, y| &b[((y * n + x) * 4) as usize..][..4];
                assert_eq!(b.len(), (n * n * 4) as usize);
                assert_eq!(px(0, 0)[3], 0);
                assert_eq!(px(c, c)[..3], if recording { RED } else { MINT });
                assert_eq!(px(c, (n as f32 * 0.2).round() as u32), [255; 4]);
                assert!(px(n - 3, c)[0] < 100, "open right side at {n}");
            }
        }
    }

    /// ExtractIcon clients (including Task Manager) need bottom-up,
    /// 32-bit BGRA frames followed by a DWORD-aligned transparency mask.
    fn dib(size: u32) -> Vec<u8> {
        let n = size as usize;
        let mask_row = n.div_ceil(32) * 4;
        let mut bytes = Vec::new();
        for word in [40, size, 2 * size, 32 << 16 | 1, 0, 4 * size * size, 0, 0, 0, 0] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        let mut mask = vec![0; mask_row * n];
        for (y, row) in rgba(size, false).rchunks(n * 4).enumerate() {
            for (x, &[r, g, b, a]) in row.as_chunks::<4>().0.iter().enumerate() {
                bytes.extend_from_slice(&[b, g, r, a]);
                if a == 0 {
                    mask[y * mask_row + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        bytes.extend(mask);
        bytes
    }

    /// Regenerate with cargo test write_app_icons -- --ignored.
    #[test]
    #[ignore = "writes packaging/icons"]
    fn write_app_icons() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/icons");
        let png = |n| encode(n, n, Color::Rgba, &rgba(n, false)).unwrap();
        for n in [16, 32, 48, 64, 128, 256, 512, 1024] {
            fs::write(dir.join(format!("clipit-{n}.png")), png(n)).unwrap();
        }
        for (name, rec) in [("menu", false), ("recording", true)] {
            let data = encode(36, 36, Color::Rgba, &render(36, rec, !rec)).unwrap();
            fs::write(dir.join(format!("{name}.png")), data).unwrap();
        }
        let msix = dir.join("msix");
        for n in [16, 24, 32, 48, 256] {
            fs::write(msix.join(format!("Square44x44Logo.targetsize-{n}_altform-unplated.png")), png(n)).unwrap();
        }
        for (name, n) in [("Square44x44Logo", 44), ("Square150x150Logo", 150), ("StoreLogo", 50)] {
            fs::write(msix.join(format!("{name}.png")), png(n)).unwrap();
        }
        let mut wide = vec![0; 310 * 150 * 4];
        for (row, src) in wide.chunks_mut(310 * 4).zip(rgba(150, false).chunks(150 * 4)) {
            row[80 * 4..230 * 4].copy_from_slice(src);
        }
        fs::write(msix.join("Wide310x150Logo.png"), encode(310, 150, Color::Rgba, &wide).unwrap()).unwrap();

        // ICO directory dimensions are bytes, with zero representing 256.
        let sizes = [16u32, 20, 24, 32, 40, 48, 64, 256];
        let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
        let mut images = Vec::new();
        for size in sizes {
            let bytes = if size == 256 { png(size) } else { dib(size) };
            let offset = 6 + 16 * sizes.len() + images.len();
            ico.extend_from_slice(&[size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
            ico.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            ico.extend_from_slice(&(offset as u32).to_le_bytes());
            images.extend(bytes);
        }
        ico.extend(images);
        fs::write(dir.join("clipit.ico"), ico).unwrap();
    }
}
