//! Small captures get a temporary, pixel-aligned working view. The capture,
//! tools and undo stack all keep their original image coordinates. Only the
//! final display and the pointer cross this transform.
use super::{compose::PxRect, host::View, *};
use crate::objects::numbered::overlap;

const MARGIN: u32 = 24;
const IDENTITY: View = View { z: 1.0, ox: 0.0, oy: 0.0 };

#[derive(Default)]
pub(super) struct Compact {
    pub actual: bool,
    pub padding: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct WorkArea {
    pub view: View,
    pub source: FRect,
}

impl WorkArea {
    pub fn screen(self) -> FRect {
        self.view.rect(self.source)
    }
}

/// A native-resolution snapshot, shared across unchanged frames. Damage
/// bands sample it separately, including on the Windows GDI presenter.
#[derive(Clone, PartialEq)]
pub(super) struct Zoom {
    pub work: WorkArea,
    pub image: Arc<PixBuf>,
}

impl Zoom {
    pub fn paint(&self, r: PxRect, out: &mut [u8], order: Order) {
        let dest = PxRect::outer(self.work.screen());
        let clip = r.intersect(&dest);
        if clip.is_empty() {
            return;
        }
        let z = self.work.view.z as usize;
        let w = self.image.width() as usize;
        let raw = self.image.as_raw();
        for y in clip.y0..clip.y1 {
            let sy = (y - dest.y0) as usize / z;
            let offset = ((y - r.y0) * r.w() + clip.x0 - r.x0) as usize * 4;
            let row = &mut out[offset..][..clip.w() as usize * 4];
            for (i, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let sx = ((clip.x0 - dest.x0) as usize + i) / z;
                let j = 4 * (sy * w + sx);
                px.copy_from_slice(&raw[j..j + 4]);
                if order == Order::Bgra {
                    px.swap(0, 2);
                }
            }
        }
    }
}

impl Edit {
    pub(super) fn compact_selection(&self) -> bool {
        let s = self.cfg.ui_scale.apply(self.shot.scale);
        self.host.is_none()
            && !self.rec.open
            && self.snip.crop_mode.is_none()
            && self.snip.text.is_none()
            && self.sel.is_some_and(|r| !r.is_trivial() && (r.w < 160.0 * s || r.h < 96.0 * s))
            && !matches!(self.interact, Interact::NewSel { .. } | Interact::MoveSel { .. } | Interact::Resize { .. })
    }

    pub(super) fn compact_drawing(&self) -> bool {
        self.compact_selection() && self.tool.is_some_and(|t| t != Tool::Select)
    }

    pub(super) fn can_zoom(&self) -> bool {
        self.compact_drawing() && self.snip.mask.is_none() && self.tool != Some(Tool::Ruler)
    }

    pub(super) fn compact_source(&self, pad: u32) -> FRect {
        let (x0, y0, x1, y1) = self.spot_area();
        let p = pad as f32;
        FRect { x: x0 as f32 - p, y: y0 as f32 - p, w: (x1 - x0).max(1) as f32 + 2.0 * p, h: (y1 - y0).max(1) as f32 + 2.0 * p }
    }

    pub(super) fn available_zoom(&self, pad: u32) -> f32 {
        let Some(sel) = self.sel else { return 0.0 };
        let mon = self.control_area(pick_area(&self.shot.monitors, Some(sel), Pt::new(sel.x, sel.y)));
        let source = self.compact_source(pad);
        let s = self.ui_scale();
        ((mon.w - 16.0 * s) / source.w).min((mon.h - 195.0 * s) / source.h).floor().min(4.0)
    }

    pub(super) fn can_pad(&self) -> bool {
        self.compact_selection() && self.snip.mask.is_none() && self.available_zoom(MARGIN) >= 1.0
    }

    pub(super) fn padding(&self) -> u32 {
        // Padding is an export choice. Keep it when returning to Select.
        if self.compact.padding && self.can_pad() { MARGIN } else { 0 }
    }

    pub(super) fn work_area(&self) -> Option<WorkArea> {
        if !self.can_zoom() {
            return None;
        }
        let sel = self.sel?;
        let mon = self.control_area(pick_area(&self.shot.monitors, Some(sel), Pt::new(sel.x, sel.y)));
        let s = self.ui_scale();
        let pad = self.padding();
        let source = self.compact_source(pad);
        // Do not displace a long strip that cannot fit on this monitor.
        let max_z = self.available_zoom(pad);
        if max_z < 1.0 {
            return None;
        }
        let z = if self.compact.actual { 1.0 } else { max_z };
        if z == 1.0 && pad == 0 {
            return None;
        }
        let centre = |x: f32, w: f32, lo: f32, hi: f32| {
            let l = lo + 8.0 * s;
            let x0 = (x - w * (z - 1.0) * 0.5).clamp(l, (hi - w * z - 8.0 * s).max(l));
            x0.round() - z * x
        };
        let ox = centre(source.x, source.w, mon.x, mon.x1());
        let oy = centre(source.y, source.h, mon.y, mon.y1());
        Some(WorkArea { view: View { z, ox, oy }, source })
    }

    pub(super) fn view(&self) -> View {
        self.work_area().map_or(IDENTITY, |w| w.view)
    }

    /// Distances such as snap and hit tolerance are in screen pixels.
    pub(super) fn canvas_scale(&self) -> f32 {
        self.ui_scale() / self.view().z
    }

    pub(super) fn canvas_point(&self, p: Pt) -> Pt {
        match self.work_area() {
            Some(w) if !self.pick.as_ref().is_some_and(|k| k.eyedrop) || hit(w.screen(), p) => w.view.to_img(p),
            _ => p,
        }
    }

    pub(super) fn drag_point(&self, p: Pt) -> Pt {
        let Some(w) = self.work_area() else { return p };
        let q = w.view.to_img(p);
        let r = w.source;
        Pt::new(q.x.clamp(r.x, r.x1()), q.y.clamp(r.y, r.y1()))
    }

    /// Add only synthetic pixels. Padding must never read adjacent desktop
    /// content, even when the capture is at a monitor boundary.
    pub(super) fn padded_history(&self, sel: FRect) -> (PixBuf, Vec<Obj>) {
        let (base, mut objects) = self.history_shot(sel);
        let pad = self.padding();
        if pad == 0 {
            return (base, objects);
        }
        let (w, h) = base.dimensions();
        let mut img = PixBuf::new(w + 2 * pad, h + 2 * pad);
        let stride = img.width() as usize * 4;
        let dst = img.as_raw_mut();
        dst.fill(255);
        for (i, row) in base.as_raw().chunks_exact(w as usize * 4).enumerate() {
            let off = (pad as usize + i) * stride + pad as usize * 4;
            dst[off..off + row.len()].copy_from_slice(row);
        }
        for obj in &mut objects {
            crate::objects::edit::translate(obj, pad as f32, pad as f32);
        }
        (img, objects)
    }

    pub(super) fn output_picture(&self, sel: FRect) -> PixBuf {
        if self.padding() == 0 {
            return self.cut_export(sel);
        }
        let (base, objects) = self.padded_history(sel);
        super::bake_objects(&base, &objects, self.font.as_ref())
    }

    pub(super) fn zoom_frame(&self, work: WorkArea, objects: &Arc<Vec<Obj>>) -> Zoom {
        if let Some(sc) = &self.scene
            && let Some(z) = &sc.zoom
            && z.work == work
            && sc.sel == self.sel
            && Arc::ptr_eq(&sc.objects, objects)
            && sc.draft == self.draft
        {
            return z.clone();
        }
        let mut image = self.output_picture(self.sel.expect("small selection"));
        let (w, h) = image.dimensions();
        let src = work.source;
        if let Some(d) = &self.draft {
            d.render_into(
                &mut crate::raster::Surf::with_origin(image.as_raw_mut(), w, h, src.x as i32, src.y as i32, Order::Rgba),
                self.font.as_ref(),
            );
        }
        Zoom { work, image: Arc::new(image) }
    }
}

/// Choose a free slot around the selection and any controls already there.
/// Each candidate keeps its full hit rectangle on the current monitor.
pub(super) fn clear_slot(r: FRect, area: FRect, avoid: &[FRect], gap: f32) -> Option<FRect> {
    free_slot(r, area, avoid, None, gap)
}

pub(super) fn free_slot(r: FRect, area: FRect, avoid: &[FRect], crop: Option<FRect>, gap: f32) -> Option<FRect> {
    if r.w > area.w || r.h > area.h {
        return None;
    }
    let blockers = avoid.iter().chain(crop.as_ref());
    let allowed = |q: &FRect| blockers.clone().all(|b| overlap(*b, *q) == 0.0);
    let fit = |x: f32, y: f32| FRect {
        x: x.clamp(area.x, (area.x1() - r.w).max(area.x)),
        y: y.clamp(area.y, (area.y1() - r.h).max(area.y)),
        ..r
    };
    let initial = fit(r.x, r.y);
    if allowed(&initial) {
        return Some(initial);
    }
    // Candidate edges are cheap to enumerate and need no scratch buffers.
    let xs = [initial.x, area.x, area.x1() - r.w].into_iter()
        .chain(blockers.clone().flat_map(|b| [b.x - gap - r.w, b.x1() + gap]));
    let ys = [initial.y, area.y, area.y1() - r.h].into_iter()
        .chain(blockers.clone().flat_map(|b| [b.y - gap - r.h, b.y1() + gap]));
    let distance = |q: &FRect| (q.x - r.x).powi(2) + (q.y - r.y).powi(2);
    ys.flat_map(|v| xs.clone().map(move |u| fit(u, v))).filter(allowed).min_by(|a, b| distance(a).total_cmp(&distance(b)))
}
