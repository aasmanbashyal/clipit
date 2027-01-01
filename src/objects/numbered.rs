//! A step annotation is one outline and its attached number. Keep the
//! badge in image coordinates so a clipped repaint, an Edit zoom and a
//! full export all draw the number in exactly the same place.

use super::{Blend, C4, FRect, Mask, Obj, Pt, Surf, number_ink};

/// Clockwise around a frame. The side and the alignment are separate so
/// rotating a document can turn the attachment point but keep digits upright.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    Top,
    #[default]
    TopRight,
    RightTop,
    Right,
    RightBottom,
    BottomRight,
    Bottom,
    BottomLeft,
    LeftBottom,
    Left,
    LeftTop,
}

impl Anchor {
    pub const ALL: [Self; 12] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::RightTop,
        Self::Right,
        Self::RightBottom,
        Self::BottomRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::LeftBottom,
        Self::Left,
        Self::LeftTop,
    ];

    pub fn turned(self, rot: u8, flip: bool) -> Self {
        let i = self as usize;
        let i = if flip { 14 - i } else { i };
        Self::ALL[(i + rot as usize * 3) % 12]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub size: f32,
    pub radius: f32,
    /// Extra separation when the badge sits in a margin. Stored with
    /// the attachment so reopening a padded document is pixel-exact.
    pub gap: f32,
    /// None follows the frame color.
    pub color: Option<C4>,
    pub anchor: Anchor,
    pub pinned: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self { size: 32.0, radius: 4.0, gap: 0.0, color: None, anchor: Anchor::TopRight, pinned: false }
    }
}

pub fn overlap(a: FRect, b: FRect) -> f32 {
    (a.x1().min(b.x1()) - a.x.max(b.x)).max(0.0) * (a.y1().min(b.y1()) - a.y.max(b.y)).max(0.0)
}

impl Style {
    pub fn in_margin(mut self, r: FRect, content: FRect) -> Self {
        use Anchor::*;
        self.gap = match self.anchor {
            TopLeft | Top | TopRight => r.y - content.y,
            RightTop | Right | RightBottom => content.x1() - r.x1(),
            BottomLeft | Bottom | BottomRight => content.y1() - r.y1(),
            LeftTop | Left | LeftBottom => r.x - content.x,
        }
        .clamp(0.0, 24.0);
        self
    }

    /// The natural position and how far it was displaced to stay in the
    /// capture. Large step numbers use a pill rather than illegible digits.
    pub fn place(self, r: FRect, n: u32, area: FRect) -> (FRect, f32) {
        let margin = (area.w.min(area.h) / 4.0).clamp(0.0, 1.0);
        let h = self.size.min(area.w.min(area.h) - 2.0 * margin).max(0.0);
        let extra = n.max(1).ilog10();
        let w = (h * (1.0 + 0.48 * extra as f32)).min(area.w - 2.0 * margin).max(0.0);
        if overlap(r, area) <= 0.0 {
            // A cropped-out frame must never leave a floating number behind.
            return (FRect { x: r.x, y: r.y, w: 0.0, h: 0.0 }, 0.0);
        }
        let (l, t, right, bottom) = (r.x, r.y, r.x1(), r.y1());
        let (mx, my) = (l + (r.w - w) / 2.0, t + (r.h - h) / 2.0);
        use Anchor::*;
        let (x, y) = match self.anchor {
            TopLeft => (l, t - h),
            Top => (mx, t - h),
            TopRight => (right - w, t - h),
            RightTop => (right, t),
            Right => (right, my),
            RightBottom => (right, bottom - h),
            BottomRight => (right - w, bottom),
            Bottom => (mx, bottom),
            BottomLeft => (l, bottom),
            LeftBottom => (l - w, bottom - h),
            Left => (l - w, my),
            LeftTop => (l - w, t),
        };
        let (x, y) = match self.anchor {
            TopLeft | Top | TopRight => (x, y - self.gap),
            RightTop | Right | RightBottom => (x + self.gap, y),
            BottomLeft | Bottom | BottomRight => (x, y + self.gap),
            LeftTop | Left | LeftBottom => (x - self.gap, y),
        };
        let fit = |v: f32, a: f32, b: f32| v.clamp(a + margin, (b - margin).max(a + margin));
        let q = FRect { x: fit(x, area.x, area.x1() - w), y: fit(y, area.y, area.y1() - h), w, h };
        (q, (q.x - x).abs() + (q.y - y).abs())
    }

    pub fn dragged(mut self, r: FRect, n: u32, area: FRect, p: Pt) -> Self {
        self.pinned = true;
        self.gap = 0.0;
        self.anchor = Anchor::ALL
            .into_iter()
            .min_by(|a, b| {
                let distance = |anchor| {
                    let (q, shift) = Self { anchor, ..self }.place(r, n, area);
                    (p.x - q.x - q.w / 2.0).hypot(p.y - q.y - q.h / 2.0) + shift * 0.01
                };
                distance(*a).total_cmp(&distance(*b))
            })
            .unwrap_or_default();
        self
    }
}

/// Leave the image visible through the fill. Tint dark colors towards
/// black and light colors towards white so the digit stays legible even
/// on the opposite background. The thin rim keeps the chosen hue.
fn badge_colors(color: C4) -> (C4, C4) {
    let dark = super::luminance(color) < 0.25;
    let tint = |v: u8| if dark { v.saturating_sub(66) } else { v.saturating_add(60) };
    let fill = C4::new(tint(color.r), tint(color.g), tint(color.b), color.a).fade(0.78);
    let ink = if dark { 255 } else { 0 };
    (fill, C4::new(ink, ink, ink, color.a))
}

pub fn round_badge(sf: &mut Surf, b: FRect, n: u32, color: C4) {
    if b.is_trivial() {
        return;
    }
    let c = Pt::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
    let pts = [Pt::new(b.x, b.y), Pt::new(b.x1(), b.y1())];
    let (fill, ink) = badge_colors(color);
    let mut m = Mask::around(sf, &pts, 1.);
    m.round_box(b, b.h * 0.5);
    m.blend(sf, fill, Blend::Normal);
    let rim = (b.h * 0.045).clamp(1., 3.);
    let edge = super::grown(b, -rim * 0.5);
    sf.stroke_round_rect(edge, edge.h * 0.5, rim, color, Blend::Normal);
    let mut m = Mask::around(sf, &pts, 1.);
    number_ink(&mut m, c, n, b.h * 0.9, b.w - b.h * 0.32);
    m.blend(sf, ink, Blend::Normal);
}

/// Prefer the top-right corner, above the box. At the top of a capture
/// move inside it, or below a short box so we don't obscure its contents.
pub fn badge_rect(r: FRect, n: u32, width: f32, area: FRect) -> FRect {
    let margin = (width / 2.0 + 1.0).min(area.w.min(area.h) / 4.0);
    let h = (24.0 + 2.0 * width).clamp(26.0, 54.0).min(area.h - 2.0 * margin);
    let digits = n.max(1).ilog10() + 1;
    let w = (h * (1.4 + 0.55 * digits.saturating_sub(2) as f32)).min(area.w - 2.0 * margin);
    let x = r.x1() - w;
    let y = if r.y - h >= area.y + margin {
        r.y - h
    } else if r.h < h && r.y1() + h <= area.y1() - margin {
        r.y1()
    } else {
        r.y
    };
    // Objects may be outside a crop. Don't move a distant label into it.
    if overlap(r, area) <= 0.0 {
        return FRect { x: r.x, y: r.y, w: 0.0, h: 0.0 };
    }
    let left = area.x + margin;
    let top = area.y + margin;
    FRect { x: x.clamp(left, (area.x1() - w - margin).max(left)), y: y.clamp(top, (area.y1() - h - margin).max(top)), w, h }
}

impl Obj {
    pub fn fit_badge(&mut self, area: FRect) {
        if let Obj::NumberedRect { r, n, width, badge, style, .. } = self {
            *badge = style.map_or_else(|| badge_rect(*r, *n, *width, area), |s| s.place(*r, *n, area).0);
        }
    }
}

/// Also used by the toolbar as a preview of the next step.
pub fn draw_badge(sf: &mut Surf, badge: FRect, n: u32, color: C4, width: f32) {
    if badge.is_trivial() {
        return;
    }
    let stroke = width.min(badge.h * 0.12).min(badge.w * 0.12).max(0.5);
    let radius = (badge.h * 0.11).max(stroke);
    let pts = [Pt::new(badge.x, badge.y), Pt::new(badge.x1(), badge.y1())];
    let mut fill = Mask::around(sf, &pts, 1.0);
    fill.round_box(badge, radius);
    // Preserve the annotation color for the border and digits while
    // making the number legible on both light and dark screenshots.
    let background = if super::luminance(color) >= 0.18 { C4::rgb(14, 14, 16) } else { C4::rgb(255, 255, 255) };
    fill.blend(sf, background.with_alpha(color.a).fade(0.94), Blend::Normal);
    sf.stroke_round_rect(badge, radius, stroke, color, Blend::Normal);
    let mut ink = Mask::around(sf, &pts, 1.0);
    let centre = Pt::new(badge.x + badge.w / 2.0, badge.y + badge.h / 2.0);
    number_ink(&mut ink, centre, n, badge.h * 0.86, badge.w * 0.78);
    ink.blend(sf, color, Blend::Normal);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::edit::{map_box, translate};

    const AREA: FRect = FRect { x: 100.0, y: 70.0, w: 500.0, h: 280.0 };
    const BOX: FRect = FRect { x: 200.0, y: 150.0, w: 160.0, h: 90.0 };

    #[test]
    fn translucent_badge_fill_keeps_solid_digits_readable_on_light_and_dark() {
        for hex in crate::config::Config::default().user_colors {
            let (r, g, b, _) = crate::config::parse_color(&hex).unwrap();
            let (fill, ink) = badge_colors(C4::rgb(r, g, b));
            assert!((1..255).contains(&fill.a));
            assert_eq!(ink.a, 255);
            for bg in [0u32, 255] {
                let blend = |c: u8| ((c as u32 * fill.a as u32 + bg * (255 - fill.a as u32) + 127) / 255) as u8;
                let color = C4::rgb(blend(fill.r), blend(fill.g), blend(fill.b));
                let a = super::super::luminance(color) + 0.05;
                let b = super::super::luminance(ink) + 0.05;
                assert!(a.max(b) / a.min(b) >= 4.5, "{hex} against {bg}");
            }
        }
    }

    #[test]
    fn step_numbers_grow_wider_from_the_second_digit() {
        let st = Style::default();
        let mut width = 0.;
        for n in [1, 12, 123, 1234, u32::MAX] {
            let badge = st.place(BOX, n, AREA).0;
            assert_eq!(badge.h, st.size);
            assert!(badge.w > width);
            assert!(badge.x >= AREA.x && badge.x1() <= AREA.x1());
            width = badge.w;
        }
    }

    #[test]
    fn top_edge_badge_uses_the_inside_or_the_space_below() {
        let tall = FRect { y: AREA.y + 4.0, ..BOX };
        let short = FRect { h: 10.0, ..tall };
        assert_eq!(badge_rect(tall, 2, 3.0, AREA).y, tall.y);
        assert_eq!(badge_rect(short, 2, 3.0, AREA).y, short.y1());
        let n = badge_rect(tall, 100, 3.0, AREA);
        assert!(n.w > badge_rect(tall, 99, 3.0, AREA).w);
        assert_eq!(n.x1(), tall.x1());
    }

    #[test]
    fn wide_badges_stay_within_even_a_small_or_offset_selection() {
        for area in [AREA, FRect { w: 27.0, h: 15.0, ..AREA }] {
            for (x, y) in [(area.x, area.y), (area.x1() - 6.0, area.y1() - 6.0)] {
                let frame = FRect { x, y, w: 5.0, h: 5.0 };
                let b = badge_rect(frame, 123456, 24.0, area);
                assert!(b.x >= area.x && b.x1() <= area.x1());
                assert!(b.y >= area.y && b.y1() <= area.y1());
                assert!(b.w > 0.0 && b.h > 0.0);
            }
        }
        let outside = FRect { x: AREA.x1() + 120.0, ..BOX };
        assert!(badge_rect(outside, 3, 3.0, AREA).x > AREA.x1());
    }

    #[test]
    fn moving_and_resizing_preserve_the_tag_and_its_anchor() {
        let badge = badge_rect(BOX, 12, 3.0, AREA);
        let mut obj = Obj::NumberedRect { style: None, r: BOX, n: 12, badge, color: C4::rgb(220, 20, 20), width: 3.0 };
        translate(&mut obj, 32.0, 15.0);
        let Obj::NumberedRect { r: moved, badge: tag, .. } = obj else { unreachable!() };
        assert_eq!((tag.x1(), tag.y1()), (moved.x1(), moved.y));
        let larger = FRect { x: 178.0, y: 128.0, w: 330.0, h: 120.0 };
        map_box(&mut obj, moved, larger);
        let Obj::NumberedRect { r, badge: resized, n, .. } = obj else { unreachable!() };
        assert_eq!((r, n), (larger, 12));
        assert_eq!((resized.x1(), resized.y1()), (larger.x1(), larger.y));
        assert_eq!((resized.w, resized.h), (badge.w, badge.h));
    }
}
