//! GDI can return the desktop *after* a full-screen temperature effect
//! (for example f.lux). Presenting those pixels applies the effect twice.
//! Undo one pass at the capture boundary, before drawing or exporting.
//! Never change the display, or process an image opened from disk.

use windows::Win32::UI::Magnification::{MAGCOLOREFFECT, MagGetFullscreenColorEffect, MagInitialize, MagUninitialize};

const UNIT: i32 = 1 << 16;

pub(crate) struct Correction {
    // Contributions to RGB for each observed R, G and B byte, in 16.16.
    table: [[[i32; 3]; 256]; 3],
    // Known grays can be recovered exactly despite 8-bit rounding.
    gray: [Option<[u8; 2]>; 256],
}

impl Correction {
    /// Query afresh for each capture. The display temperature can change
    /// throughout the day, including while the tray process is running.
    pub(crate) fn current() -> Option<Self> {
        static QUERY: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _lock = QUERY.lock().ok()?;
        let mut effect = MAGCOLOREFFECT::default();
        unsafe {
            if !MagInitialize().as_bool() {
                return None;
            }
            let ok = MagGetFullscreenColorEffect(&mut effect);
            let _ = MagUninitialize();
            if !ok.as_bool() {
                return None;
            }
        }
        Self::from_effect(effect.transform)
    }

    fn from_effect(m: [f32; 25]) -> Option<Self> {
        // Windows uses row vectors [R G B A 1] times a 5x5 matrix.
        // Handle a well-conditioned RGB temperature filter only. Ignore
        // inversion, grayscale, offsets and transformations of alpha.
        let [a, b, c, _, _, d, e, f, _, _, g, h, i, _, _, ..] = m;
        if m.iter().any(|v| !v.is_finite())
            || m[15..] != [0., 0., 0., 1., 0., 0., 0., 0., 0., 1.]
            || [3, 4, 8, 9, 13, 14].iter().any(|&j| m[j] != 0.)
            || [a, e, i].iter().any(|&v| !(0.15..=1.2).contains(&v))
            || [b, c, d, f, g, h].iter().any(|v| v.abs() > 0.25)
        {
            return None;
        }
        let white = [a + d + g, b + e + h, c + f + i];
        if white.iter().any(|&v| !(0.12..=1.05).contains(&v)) || white.iter().all(|v| (v - 1.).abs() < 0.002) {
            return None;
        }
        let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        if det < 0.05 {
            return None;
        }
        let adj = [
            [e * i - f * h, c * h - b * i, b * f - c * e],
            [f * g - d * i, a * i - c * g, c * d - a * f],
            [d * h - e * g, b * g - a * h, a * e - b * d],
        ];
        let table = adj.map(|row| std::array::from_fn(|v| row.map(|x| (x * v as f32 * UNIT as f32 / det).round() as i32)));
        let gray = std::array::from_fn(|v| {
            ((white[0] - 1.).abs() < 0.001).then(|| [(white[1] * v as f32).round() as u8, (white[2] * v as f32).round() as u8])
        });
        Some(Self { table, gray })
    }

    /// GDI's original BGRA bytes. Leave the alpha byte alone.
    pub(crate) fn apply(&self, bgra: &mut [u8]) {
        for px in bgra.as_chunks_mut::<4>().0 {
            let [b, g, r, _] = *px;
            if self.gray[r as usize] == Some([g, b]) {
                px[0] = r;
                px[1] = r;
                continue;
            }
            let x = self.table[0][r as usize];
            let y = self.table[1][g as usize];
            let z = self.table[2][b as usize];
            for (j, channel) in px[..3].iter_mut().rev().enumerate() {
                // A negative component may have been clipped to black.
                if *channel != 0 {
                    *channel = ((x[j] + y[j] + z[j] + UNIT / 2) >> 16).clamp(0, 255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A real full-screen temperature transform and GDI readings from a test chart.
    const WARM: [f32; 25] = [
        0.91138273,
        -0.008707055,
        -0.0013296986,
        0.,
        0.,
        0.071944125,
        0.7942143,
        -0.011292488,
        0.,
        0.,
        0.016673138,
        0.01508048,
        0.58679324,
        0.,
        0.,
        0.,
        0.,
        0.,
        1.,
        0.,
        0.,
        0.,
        0.,
        0.,
        1.,
    ];

    #[test]
    fn warm_display_is_removed_from_capture_once() {
        let filter = Correction::from_effect(WARM).unwrap();
        let mut pixels = [146, 204, 255, 255, 73, 102, 128, 1, 14, 19, 24, 0, 0, 0, 0, 128];
        filter.apply(&mut pixels);
        assert_eq!(pixels, [255, 255, 255, 255, 128, 128, 128, 1, 24, 24, 24, 0, 0, 0, 0, 128]);
        for (mut p, expected) in [
            ([0u8, 0, 232, 255], [0, 0, 255]),
            ([0, 203, 18, 255], [0, 255, 0]),
            ([150, 4, 4, 255], [255, 0, 0]),
        ] {
            filter.apply(&mut p);
            assert!(p.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1), "{p:?}");
        }
    }

    #[test]
    fn unchanged_or_unrelated_desktop_effects_are_ignored() {
        let id = std::array::from_fn(|i| if i % 6 == 0 { 1.0 } else { 0.0 });
        assert!(Correction::from_effect(id).is_none());
        for (j, value) in [(0, -1.), (6, 0.), (12, 0.01), (1, f32::NAN), (20, 0.1), (18, 0.)] {
            let mut m = WARM;
            m[j] = value;
            assert!(Correction::from_effect(m).is_none());
        }
    }
}
