//! A step annotation is one outline and its attached number. Keep the
//! badge in image coordinates so a clipped repaint, an Edit zoom and a
//! full export all draw the number in exactly the same place.

use super::{Blend, C4, FRect, Mask, Obj, Pt, Surf, number_ink};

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
    if r.x1() < area.x || r.y1() < area.y || r.x > area.x1() || r.y > area.y1() {
        return FRect { x, y: r.y - h, w, h };
    }
    let left = area.x + margin;
    let top = area.y + margin;
    FRect {
        x: x.clamp(left, (area.x1() - w - margin).max(left)),
        y: y.clamp(top, (area.y1() - h - margin).max(top)),
        w,
        h,
    }
}

impl Obj {
    pub fn fit_badge(&mut self, area: FRect) {
        if let Obj::NumberedRect { r, n, width, badge, .. } = self {
            *badge = badge_rect(*r, *n, *width, area);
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
    let background = if super::luminance(color) >= 0.18 {
        C4::rgb(14, 14, 16)
    } else {
        C4::rgb(255, 255, 255)
    };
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

    const AREA: FRect = FRect {
        x: 100.0,
        y: 70.0,
        w: 500.0,
        h: 280.0,
    };
    const BOX: FRect = FRect {
        x: 200.0,
        y: 150.0,
        w: 160.0,
        h: 90.0,
    };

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
        for area in [
            AREA,
            FRect {
                w: 27.0,
                h: 15.0,
                ..AREA
            },
        ] {
            for (x, y) in [(area.x, area.y), (area.x1() - 6.0, area.y1() - 6.0)] {
                let frame = FRect { x, y, w: 5.0, h: 5.0 };
                let b = badge_rect(frame, 123456, 24.0, area);
                assert!(b.x >= area.x && b.x1() <= area.x1());
                assert!(b.y >= area.y && b.y1() <= area.y1());
                assert!(b.w > 0.0 && b.h > 0.0);
            }
        }
        let outside = FRect {
            x: AREA.x1() + 120.0,
            ..BOX
        };
        assert!(badge_rect(outside, 3, 3.0, AREA).x > AREA.x1());
    }

    #[test]
    fn moving_and_resizing_preserve_the_tag_and_its_anchor() {
        let badge = badge_rect(BOX, 12, 3.0, AREA);
        let mut obj = Obj::NumberedRect {
            r: BOX,
            n: 12,
            badge,
            color: C4::rgb(220, 20, 20),
            width: 3.0,
        };
        translate(&mut obj, 32.0, 15.0);
        let Obj::NumberedRect {
            r: moved, badge: tag, ..
        } = obj
        else {
            unreachable!()
        };
        assert_eq!((tag.x1(), tag.y1()), (moved.x1(), moved.y));
        let larger = FRect {
            x: 178.0,
            y: 128.0,
            w: 330.0,
            h: 120.0,
        };
        map_box(&mut obj, moved, larger);
        let Obj::NumberedRect {
            r, badge: resized, n, ..
        } = obj
        else {
            unreachable!()
        };
        assert_eq!((r, n), (larger, 12));
        assert_eq!((resized.x1(), resized.y1()), (larger.x1(), larger.y));
        assert_eq!((resized.w, resized.h), (badge.w, badge.h));
    }
}
