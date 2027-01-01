//! Editing step numbers and rectangle styles, shared by the overlay and Edit.
use super::{C4, Edit, Interact, Obj, Pt, Tool, config, palette_colors, tools};
use crate::objects::{
    edit as oe,
    numbered::{Anchor, Style, overlap},
};
use crate::wind::{Mods, key};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Steps {
    pub style: Style,
    pub details: bool,
    pub next: Option<u32>,
    pub input: Option<String>,
}

impl Steps {
    pub fn from_cfg(cfg: &config::Config) -> Self {
        let mut st = Style::default();
        if let Some(d) = cfg.tool_sizes.get("badge") {
            st.size = d.clamp(10., 120.);
        }
        if let Some(r) = cfg.tool_sizes.get("corner") {
            st.radius = r.clamp(0., 120.);
        }
        st.color = cfg.tool_colors.get("badge").and_then(|s| tools::parse(s));
        Self { style: st, ..Self::default() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Zoom,
    Padding,
    Number,
    Renumber,
    Convert,
    Radius,
    BadgeSize,
    BadgeColor,
    Auto,
}

impl Action {
    pub fn tip(self) -> &'static str {
        use Action::*;
        match self {
            Zoom => tr!("tip.compact_zoom"),
            Padding => tr!("tip.compact_padding"),
            Number => tr!("tip.step_number"),
            Renumber => tr!("tip.step_renumber"),
            Convert => tr!("tip.step_convert"),
            Radius => tr!("tip.step_radius"),
            BadgeSize => tr!("tip.step_size"),
            BadgeColor => tr!("tip.step_color"),
            Auto => tr!("tip.step_auto"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Control {
    pub action: Action,
    pub label: String,
    pub active: bool,
    pub color: Option<C4>,
}

fn number(o: &Obj) -> Option<u32> {
    match o {
        Obj::Counter { n, .. } | Obj::NumberedRect { n, .. } => Some(*n),
        _ => None,
    }
}

fn set_number(o: &mut Obj, value: u32) {
    if let Obj::Counter { n, .. } | Obj::NumberedRect { n, .. } = o {
        *n = value;
    }
}

fn style_of(o: &Obj) -> Option<Style> {
    match o {
        Obj::NumberedRect { style, .. } => Some(style.unwrap_or_default()),
        Obj::Rect { radius, width, .. } | Obj::RectFill { radius, width, .. } => {
            Some(Style { radius: radius.unwrap_or(*width), ..Style::default() })
        }
        _ => None,
    }
}

impl Edit {
    pub(super) fn new_step_style(&self) -> Style {
        let mut st = self.steps.style;
        if !self.cfg.tool_sizes.contains_key("badge") {
            let area = self.annotation_area();
            // Defaults are in display points. Saved sizes are already in image pixels.
            let limit = (area.w.min(area.h) * 0.36).round().clamp(12., 120.);
            st.size = (st.size * self.shot.scale.max(1.)).round().min(limit);
        }
        st
    }

    fn one_index(&self) -> Option<usize> {
        match self.obj.sel[..] {
            [i] if i < self.objects.len() => Some(i),
            _ => None,
        }
    }

    pub(super) fn step_controls(&self) -> Vec<Control> {
        use Action::*;
        let mut out = Vec::new();
        if self.rec.open
            || self.rec.mode
            || self.snip.crop_mode.is_some()
            || self.snip.text.is_some()
            || self.text.is_some()
            || self.obj.cedit.is_some()
            || self.pick.is_some()
            || (self.host.is_none() && self.sel.is_none())
        {
            return out;
        }
        let mut push = |action, label: String, active| out.push(Control { action, label, active, color: None });
        if self.can_zoom() && self.available_zoom(self.padding()) > 1.0 {
            let src = self.annotation_area();
            push(Zoom, format!("{} × {}   {}×", src.w as u32, src.h as u32, self.view().z as u32), self.view().z > 1.0);
        }
        if (self.can_zoom() || self.compact.padding) && self.can_pad() {
            push(Padding, tr!("edit.img.padding").into(), self.compact.padding);
        }
        if self.obj.sel.len() > 1 {
            return out;
        }
        let obj = self.one_index().map(|i| &self.objects[i]);
        let rect = obj.map_or(matches!(self.tool, Some(Tool::Rect | Tool::NumberedRect)), |o| style_of(o).is_some());
        let has_n = obj.map_or(matches!(self.tool, Some(Tool::Counter | Tool::NumberedRect)), |o| number(o).is_some());
        let style = obj.and_then(style_of).unwrap_or_else(|| self.new_step_style());
        if has_n {
            let val = obj.and_then(number).unwrap_or_else(|| self.next_counter());
            let label = match &self.steps.input {
                Some(digits) => format!("#{digits}|"),
                None if obj.is_some() => format!("#{val}"),
                None if self.steps.next.is_some() && self.objects.iter().any(|o| number(o) == Some(val)) => {
                    tr!("editor.step_insert", n = val)
                }
                None => tr!("editor.step_next", n = val),
            };
            push(Number, label, self.steps.input.is_some() || (obj.is_none() && self.steps.next.is_some()));
            if self.objects.iter().any(|o| number(o).is_some()) {
                push(Renumber, tr!("editor.step_renumber").into(), false);
            }
        }
        if rect {
            if let Some(Obj::Rect { .. } | Obj::NumberedRect { .. }) = obj {
                push(Convert, if has_n { tr!("editor.step_remove") } else { tr!("editor.step_add") }.into(), false);
            }
            push(Radius, tr!("editor.step_radius", n = style.radius as i32), false);
            if has_n {
                push(BadgeSize, tr!("editor.step_size", n = style.size as i32), false);
                if style.pinned {
                    push(Auto, tr!("editor.step_auto").into(), false);
                }
                let frame = obj.and_then(oe::color).unwrap_or_else(|| self.color());
                out.push(Control {
                    action: BadgeColor,
                    label: String::new(),
                    active: style.color.is_some(),
                    color: Some(style.color.unwrap_or(frame)),
                });
            }
        }
        out
    }

    /// Inserting at an occupied number shifts just the contiguous run up
    /// to the first gap. Unrelated references keep their original numbers.
    fn insert_at(&mut self, n: u32, except: Option<usize>) {
        let mut steps: Vec<_> = self
            .objects
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != except)
            .filter_map(|(i, o)| number(o).filter(|v| *v >= n).map(|v| (v, i)))
            .collect();
        steps.sort_unstable();
        let mut next = n;
        for (v, i) in steps {
            if v > next {
                break;
            }
            next = next.saturating_add(1);
            set_number(&mut self.objects[i], next);
        }
    }

    /// Consume a custom number only once a real object is committed.
    pub(super) fn reserve_number(&mut self, o: &Obj) {
        if let Some(n) = number(o)
            && self.steps.next.take().is_some()
        {
            self.insert_at(n, None);
        }
    }

    pub(super) fn step_key(&mut self, vk: u32, mods: Mods) -> bool {
        let Some(digits) = self.steps.input.as_mut() else { return false };
        match vk {
            key::ESCAPE => self.steps.input = None,
            key::RETURN | key::TAB => self.finish_number(),
            key::BACK => {
                digits.pop();
            }
            key::DELETE => digits.clear(),
            0x30..=0x39 | 0x60..=0x69 if !mods.ctrl && !mods.alt && digits.len() < 6 => {
                digits.push(char::from(b'0' + (vk & 15) as u8));
            }
            _ => {}
        }
        true
    }

    pub(super) fn finish_number(&mut self) {
        let Some(s) = self.steps.input.take() else { return };
        let value = s.parse::<u32>().ok().filter(|n| *n > 0);
        if let Some(i) = self.one_index() {
            if let Some(n) = value
                && let Some(old) = number(&self.objects[i])
                && n != old
            {
                self.insert_at(n, Some(i));
                set_number(&mut self.objects[i], n);
                self.commit_edits();
                self.dirty = true;
            }
        } else if self.obj.sel.is_empty() {
            self.steps.next = value;
        }
    }

    pub(super) fn step_action(&mut self, action: Action) {
        use Action::*;
        match action {
            Number => {
                self.steps.input = Some(String::new());
                return;
            }
            Zoom => {
                self.compact.actual = !self.compact.actual;
                return;
            }
            Padding => {
                self.compact.padding = !self.compact.padding;
                self.refit_steps();
                return;
            }
            Renumber => {
                let mut steps: Vec<_> = self.objects.iter().enumerate().filter_map(|(i, o)| number(o).map(|n| (n, i))).collect();
                steps.sort_unstable();
                for (k, (_, i)) in steps.into_iter().enumerate() {
                    set_number(&mut self.objects[i], k as u32 + 1);
                }
                self.steps.next = None;
            }
            Convert => {
                let Some(i) = self.one_index() else { return };
                let o = match self.objects[i] {
                    Obj::Rect { r, color, width, radius } => {
                        let style = Style { radius: radius.unwrap_or(width), ..self.new_step_style() };
                        let n = self.next_counter();
                        let badge = style.place(r, n, self.annotation_area()).0;
                        let o = Obj::NumberedRect { r, n, color, width, badge, style: Some(style) };
                        self.reserve_number(&o);
                        o
                    }
                    Obj::NumberedRect { r, color, width, style, .. } => {
                        Obj::Rect { r, color, width, radius: style.map(|s| s.radius) }
                    }
                    _ => return,
                };
                self.objects[i] = o;
                self.place_step(i);
            }
            Radius | BadgeSize | BadgeColor | Auto => {
                self.change_style(action, None);
                return;
            }
        }
        self.commit_edits();
        self.dirty = true;
    }

    pub(super) fn change_style(&mut self, action: Action, delta: Option<i32>) {
        let index = self.one_index();
        let mut st = index.and_then(|i| style_of(&self.objects[i])).unwrap_or_else(|| self.new_step_style());
        let advance = |v: f32, choices: &[f32], min: f32| match delta {
            Some(d) => (v + d as f32).clamp(min, 120.0),
            None => choices.iter().copied().find(|&n| n > v).unwrap_or(choices[0]),
        };
        use Action::*;
        match action {
            Radius => st.radius = advance(st.radius, &[0., 2., 4., 8., 12., 20.], 0.),
            BadgeSize => st.size = advance(st.size, &[12., 16., 22., 26., 32., 40., 48., 56., 64., 72., 84., 96., 120.], 10.),
            BadgeColor => {
                let mut colors = palette_colors(&self.cfg);
                if colors.is_empty() {
                    colors.extend([C4::rgb(139, 92, 246), C4::rgb(240, 68, 56), C4::rgb(35, 130, 210)]);
                }
                let i = colors.iter().position(|c| Some(*c) == st.color).map_or(0, |i| i + 1);
                st.color = colors.get(i).copied();
            }
            Auto => st.pinned = false,
            _ => return,
        }
        if let Some(i) = index {
            match &mut self.objects[i] {
                Obj::NumberedRect { style, .. } => *style = Some(st),
                Obj::Rect { radius, .. } | Obj::RectFill { radius, .. } => *radius = Some(st.radius),
                _ => return,
            }
            self.place_step(i);
            if delta.is_some() {
                self.commit_coalesced(if action == Radius { "radius" } else { "badge" });
            } else {
                self.commit_edits();
            }
            self.dirty = true;
        } else if self.obj.sel.is_empty() {
            match action {
                BadgeColor => self.steps.style.color = st.color,
                BadgeSize => self.steps.style.size = st.size,
                Radius => self.steps.style.radius = st.radius,
                _ => {}
            }
            let now = Instant::now();
            if action == BadgeColor {
                let color = st.color.map(tools::hex);
                if let Some(c) = &color {
                    self.cfg.tool_colors.insert("badge".into(), c.clone());
                } else {
                    self.cfg.tool_colors.remove("badge");
                }
                self.pending.set("tool_badge_color".into(), color.as_deref().map(config::toml_str), now);
            } else if matches!(action, Radius | BadgeSize) {
                let (id, v) = if action == Radius { ("corner", st.radius) } else { ("badge", st.size) };
                self.cfg.tool_sizes.insert(id.into(), v);
                self.pending.set(format!("tool_{id}_size"), Some(config::toml_num(v)), now);
            }
        }
    }

    pub(super) fn badge_press(&mut self, p: Pt) -> bool {
        let Some(i) = self.obj_at(p) else { return false };
        if let Obj::NumberedRect { badge, .. } = self.objects[i]
            && super::hit(badge, p)
        {
            self.obj.sel = vec![i];
            self.interact =
                Interact::ObjPoint { idx: i, which: oe::Point::Badge, orig: self.objects[i].clone(), n: self.objects.len() };
            return true;
        }
        false
    }

    pub(super) fn refit_steps(&mut self) {
        self.fit_badges();
        for i in 0..self.objects.len() {
            self.place_step(i);
        }
        self.dirty = true;
    }

    /// Resolve once on commit, not every paint. Geometry takes priority,
    /// then prefer quiet pixels to text and icons. Read only candidate
    /// patches on GDI, never a second desktop-sized bitmap.
    pub(super) fn place_step(&mut self, idx: usize) {
        let Some(&Obj::NumberedRect { r, n, style: Some(st), .. }) = self.objects.get(idx) else { return };
        let area = self.annotation_area();
        if overlap(area, r) == 0.0 {
            return;
        }
        let margin = self.sel.filter(|_| self.padding() > 0);
        if st.pinned {
            if let Obj::NumberedRect { style, .. } = &mut self.objects[idx] {
                let base = if self.host.is_some() { st } else { Style { gap: 0.0, ..st } };
                *style = Some(margin.map_or(base, |sel| st.in_margin(r, sel)));
            }
            self.objects[idx].fit_badge(area);
            return;
        }
        let mut occupied = vec![r];
        for (i, o) in self.objects.iter().enumerate() {
            if i == idx {
                continue;
            }
            if let Some(b) = oe::sel_box(o, self.font.as_ref()) {
                occupied.push(b);
            }
            if let Obj::NumberedRect { badge, .. } = o {
                occupied.push(*badge);
            }
        }
        let mut best = (f32::INFINITY, st);
        use Anchor::*;
        let choices =
            [TopRight, TopLeft, RightTop, LeftTop, BottomRight, BottomLeft, RightBottom, LeftBottom, Top, Right, Bottom, Left];
        for (rank, anchor) in choices.into_iter().enumerate() {
            let mut proposed = Style { anchor, gap: 0.0, ..st };
            if let Some(sel) = margin {
                proposed = proposed.in_margin(r, sel);
            }
            let (q, shift) = proposed.place(r, n, area);
            let cover = occupied.iter().map(|b| overlap(*b, q)).sum::<f32>();
            // Keep the first corner consistent across quiet backgrounds.
            // A label over text or another step can still move out of its way.
            let mut cost = rank as f32 * 32. + shift * 8. + 6.0 * cover + proposed.gap;
            if cost >= best.0 {
                continue;
            }
            if let Some(sel) = margin {
                cost += 0.5 * overlap(sel, q);
            }
            if cost >= best.0 {
                continue;
            }
            if q.x >= 0.0
                && q.y >= 0.0
                && q.x1() <= self.shot.size.0 as f32
                && q.y1() <= self.shot.size.1 as f32
                && margin.is_none_or(|s| overlap(s, q) >= q.w * q.h)
            {
                let patch = self.export_plain(q);
                let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
                for px in patch.as_raw().as_chunks::<4>().0 {
                    for k in 0..3 {
                        lo[k] = lo[k].min(px[k]);
                        hi[k] = hi[k].max(px[k]);
                    }
                }
                cost += (0..3).map(|k| hi[k].saturating_sub(lo[k])).max().unwrap_or(0) as f32 * 0.6;
            }
            if cost < best.0 {
                best = (cost, proposed);
            }
        }
        if let Obj::NumberedRect { style, .. } = &mut self.objects[idx] {
            *style = Some(best.1);
            self.objects[idx].fit_badge(area);
        }
    }
}
