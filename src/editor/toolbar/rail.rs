//! Capture controls keep the image clear. The rail prefers the right edge,
//! then the left. The horizontal strip handles captures with no free side.
use super::*;

const DRAW: [Tool; 6] = [Tool::Select, Tool::NumberedRect, Tool::Arrow, Tool::Path, Tool::Text, Tool::Blur];
const CELL: f32 = 40.;
const PAD: f32 = 6.;

fn button(items: &mut Vec<Item>, r: FRect, act: Act, disabled: bool) {
    items.push(Item { kind: Kind::Btn(act), r, disabled });
}

fn cell(panel: FRect, row: usize, col: usize, s: f32) -> FRect {
    let offset = |i: usize| (PAD + 1. + i as f32 * CELL) * s;
    let side = (CELL - 2.) * s;
    FRect { x: panel.x + offset(col), y: panel.y + offset(row), w: side, h: side }
}

fn tools(inp: &Input, area: FRect, mode: Option<FRect>, active: Option<Tool>, items: &mut Vec<Item>) -> Option<FRect> {
    let (s, sel) = (inp.s, inp.sel);
    let w = (CELL + 2. * PAD) * s;
    let h = w + (DRAW.len() as f32 + 1. + u8::from(inp.can_redo) as f32) * CELL * s;
    let gap = 16. * s;
    if h > area.h {
        return None;
    }
    let y = sel.y + (sel.h - h) / 2.;
    let r = [sel.x1() + gap, sel.x - gap - w].into_iter().find_map(|x| {
        if x < area.x || x + w > area.x1() { return None; }
        // Keep the rail on its chosen side when a top corner is crowded.
        clear_slot(FRect { x, y, w, h }, FRect { x, w, ..area }, mode.as_slice(), gap)
    })?;
    items.push(Item { kind: Kind::Rail, r, disabled: false });
    // Keep the secondary tool visible after More closes. Invert already
    // shares the Blur slot via slot_act.
    let secondary = active.filter(|t| !DRAW.contains(t) && *t != Tool::Invert);
    for (i, t) in DRAW.into_iter().enumerate() {
        let t = if t == Tool::Blur { secondary.unwrap_or(t) } else { t };
        button(items, cell(r, i, 0, s), Act::Tool(t), false);
    }
    button(items, cell(r, DRAW.len(), 0, s), Act::More, false);
    button(items, cell(r, DRAW.len() + 1, 0, s), Act::Undo, !inp.can_undo);
    if inp.can_redo {
        button(items, cell(r, DRAW.len() + 2, 0, s), Act::Redo, false);
    }
    Some(r)
}

fn output(inp: &Input, area: FRect, avoid: &[FRect], items: &mut Vec<Item>) -> Option<FRect> {
    let (s, sel) = (inp.s, inp.sel);
    let copy = (crate::uifb::text_width(crate::fonts::ui_font(), 14., tr!("tip.copy")) + 54.)
        .ceil()
        .clamp(86., 160.);
    let w = (3. * CELL + copy + 2. * PAD) * s;
    let h = (CELL + 2. * PAD) * s;
    let gap = 16. * s;
    let want = FRect { x: sel.x1() - w, y: sel.y1() + gap, w, h };
    let r = clear_slot(want, area, avoid, gap)?;
    let start = items.len();
    for (i, a) in [Act::Pin, Act::Save, Act::Copy, Act::Exit].into_iter().enumerate() {
        let mut q = cell(r, 0, i, s);
        if a == Act::Copy {
            q.w = (copy - 2.) * s;
        }
        if a == Act::Exit {
            q.x += (copy - CELL) * s;
        }
        button(items, q, a, false);
    }
    if crate::i18n::is_rtl() {
        for i in &mut items[start..] {
            i.r.x = r.x + r.x1() - i.r.x1();
        }
    }
    Some(r)
}

fn more(inp: &Input, area: FRect, rail: FRect, items: &mut Vec<Item>) -> FRect {
    let mut actions = Vec::with_capacity(16);
    for t in TOOL_ORDER.into_iter().chain([Tool::Invert, Tool::Ruler]) {
        if !items.iter().any(|it| it.kind == Kind::Btn(Act::Tool(t))) {
            actions.push(Act::Tool(t));
        }
    }
    actions.push(Act::CopyText);
    if !cfg!(target_os = "macos") {
        actions.push(Act::Settings);
    }
    let s = inp.s;
    let span = |n: usize| (n as f32 * CELL + 2. * PAD) * s;
    let (w, h) = (span(3), span(actions.len().div_ceil(3)));
    let anchor = cell(rail, DRAW.len(), 0, s);
    let x = if rail.x1() + w + 6. * s <= area.x1() { rail.x1() + 6. * s } else { rail.x - w - 6. * s };
    let y = (anchor.y + (anchor.h - h) / 2.).clamp(area.y, (area.y1() - h).max(area.y));
    let r = FRect { x, y, w, h };
    for (i, action) in actions.into_iter().enumerate() {
        button(items, cell(r, i / 3, i % 3, s), action, false);
    }
    r
}

pub(super) fn layout(inp: &Input, active: Option<Tool>, expanded: bool) -> Option<Toolbar> {
    let m = 8. * inp.s;
    let area = inset(inp.area, m);
    let mut items = Vec::with_capacity(if expanded { 34 } else { 20 });
    let mode = mode_switch(inp, &mut items);
    let rail = tools(inp, area, mode, active, &mut items)?;
    let mut extra = Vec::with_capacity(3);
    extra.push(rail);
    extra.extend(mode);
    extra.push(inp.sel);
    let actions = items.len();
    let mut bar = output(inp, area, &extra, &mut items)?;
    extra.pop();
    let above = bar.y1() <= inp.sel.y;
    let start = items.len();
    let (mut pop, texts) = if expanded {
        (Some(more(inp, area, rail, &mut items)), Vec::new())
    } else {
        capture_popover(inp, bar, above, &mut items)
    };
    if let Some(p) = pop {
        let mut avoid = extra.clone();
        avoid.push(bar);
        let mut want = p;
        let anchored = inp.pick.is_some_and(|pv| pv.at.is_some());
        if !anchored && (inp.palette.is_some() || inp.pick.is_some()) {
            // The swatch is in the tool controls, above the right edge.
            want.x = inp.sel.x1() - p.w;
            want.y = mode.map_or(inp.sel.y - 52. * inp.s, |r| r.y) - m - p.h;
        }
        // More opens next to the rail, even over the capture.
        let pos = if expanded || anchored {
            clear_slot(want, area, &avoid, m)
        } else {
            place_clear(want, area, &avoid, inp.sel, m)
        };
        if let Some(q) = pos {
            relocate(&mut items[start..], p, q);
            pop = Some(q);
        } else if let Some((b, q)) = fit_pair(bar, want, area, &extra, m) {
            relocate(&mut items[actions..start], bar, b);
            relocate(&mut items[start..], p, q);
            bar = b;
            pop = Some(q);
        }
    }
    Some(Toolbar { bar, pop, items, wrapped: false, above, texts, extra, mode, video: false, docked: false })
}
