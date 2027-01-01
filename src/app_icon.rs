//! Clipit's two capture corners and point. The macOS menu bar uses just
//! the silhouette, so AppKit can tint it on light and dark backgrounds.

const INK: [u8; 3] = [19, 20, 21];
const RED: [u8; 3] = [235, 49, 61];

pub fn rgba(size: u32, recording: bool) -> Vec<u8> {
    render(size, recording, false)
}

fn render(size: u32, recording: bool, template: bool) -> Vec<u8> {
    let n = size as f32;
    let half = n * 0.5;
    // The same 24-unit mark fills the menu item and has an 8-unit
    // margin on the app tile. Allow a little more ink at small sizes.
    let u = n / if template {
        24.
    } else if size <= 32 {
        34.
    } else {
        40.
    };
    let arm = 9. * u;
    let weight = (1.325 * u).max(0.85);
    let dot = (if recording { 4.5 } else { 3.3 } * u).max(1.5);
    let color = if recording { RED } else { INK };
    let coverage = |d: f32| (0.5 - d).clamp(0., 1.);
    let mut out = Vec::with_capacity(size as usize * size as usize * 4);
    for row in 0..size {
        for col in 0..size {
            let x = col as f32 + 0.5 - half;
            let y = row as f32 + 0.5 - half;
            // Fold both corners onto a single round-ended line segment.
            let (a, b) = if x + y <= 0. { (x.min(y), x.max(y)) } else { (-x.max(y), -x.min(y)) };
            let corner = coverage((a + arm).hypot(b - b.clamp(-arm, -2. * u)) - weight);
            let point = coverage(x.hypot(y) - dot);
            let px = if template {
                [0, 0, 0, (corner.max(point) * 255.).round() as u8]
            } else {
                let (dx, dy) = (x.abs() - n * 0.26, y.abs() - n * 0.26);
                let edge = dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - n * 0.23;
                let tile = 250. - 23. * coverage(-edge - (n * 0.007).max(0.5));
                let channel = |i: usize| {
                    (tile + corner * (f32::from(INK[i]) - tile) + point * (f32::from(color[i]) - tile))
                        .round() as u8
                };
                [channel(0), channel(1), channel(2), (255. * coverage(edge)).round() as u8]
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
                assert_eq!(px(c, c)[..3], if recording { RED } else { INK });
                let k = (n as f32 * if n <= 32 { 0.235 } else { 0.275 }) as u32;
                assert!(px(k, k)[0] < 100, "upper left at {n}");
                assert_eq!(px(k, k), px(n - 1 - k, n - 1 - k));
                assert!(px(n - 1 - k, k)[0] > 230, "open upper right at {n}");
            }
        }
    }

    #[test]
    fn menu_template_has_no_tile() {
        let mask = render(36, false, true);
        let alpha = |x: usize, y: usize| mask[4 * (36 * y + x) + 3];
        assert_eq!(alpha(4, 4), 255);
        assert_eq!(alpha(31, 31), 255);
        assert_eq!(alpha(18, 18), 255);
        assert_eq!(alpha(4, 31), 0);
        assert_eq!(alpha(31, 4), 0);
        assert!(mask.as_chunks::<4>().0.iter().all(|p| p[..3] == [0; 3]));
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
            fs::write(msix.join(format!("Square44x44Logo.targetsize-{n}_altform-unplated.png")), png(n))
                .unwrap();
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
