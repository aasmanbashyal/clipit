//! Capture controls keep the image clear. The rail prefers the right edge,
//! then the left. The horizontal strip handles captures with no free side.
use super::*;
use crate::editor::compact::clear_slot;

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

fn tools(inp: &Input, area: FRect, active: Option<Tool>, items: &mut Vec<Item>) -> Option<FRect> {
    let (s, sel) = (inp.s, inp.sel);
    let w = (CELL + 2. * PAD) * s;
    let h = w + (DRAW.len() as f32 + 1. + u8::from(inp.can_redo) as f32) * CELL * s;
    let gap = 16. * s;
    if h > area.h {
        return None;
    }
    let x = if sel.x1() + gap + w <= area.x1() {
        sel.x1() + gap
    } else if sel.x - gap - w >= area.x {
        sel.x - gap - w
    } else {
        return None;
    };
    let y = (sel.y + (sel.h - h) / 2.).clamp(area.y, (area.y1() - h).max(area.y));
    let r = FRect { x, y, w, h };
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

fn output(inp: &Input, area: FRect, rail: FRect, items: &mut Vec<Item>) -> Option<FRect> {
    let (s, sel) = (inp.s, inp.sel);
    let copy = (crate::uifb::text_width(crate::fonts::ui_font(), 14., tr!("tip.copy")) + 54.)
        .ceil()
        .clamp(86., 160.);
    let w = (3. * CELL + copy + 2. * PAD) * s;
    let h = (CELL + 2. * PAD) * s;
    let gap = 16. * s;
    let want = FRect { x: sel.x1() - w, y: sel.y1() + gap, w, h };
    let r = clear_slot(want, area, &[sel, rail], gap)?;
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

fn modes(inp: &Input, area: FRect, bar: FRect, rail: FRect, items: &mut Vec<Item>) -> Option<FRect> {
    if !inp.top {
        return None;
    }
    let (s, sel) = (inp.s, inp.sel);
    let mut cells = Vec::with_capacity(3);
    if inp.record {
        cells.push(Kind::Mode { video: false, on: true });
        cells.push(Kind::Mode { video: true, on: false });
    }
    if let Some(on) = inp.freeform {
        cells.push(Kind::Toggle { act: Act::Freeform, icon: "lasso", on });
    }
    if cells.is_empty() {
        return None;
    }
    let h = 42. * s;
    let w = (cells.len() as f32 * 36. + 6.) * s;
    let gap = 10. * s;
    let want = FRect { x: sel.x, y: sel.y - h - gap, w, h };
    let r = clear_slot(want, area, &[sel, bar, rail], gap)?;
    items.push(Item { kind: Kind::ModeTrack, r, disabled: false });
    for (i, kind) in cells.into_iter().enumerate() {
        let x = r.x + (4. + 36. * i as f32) * s;
        let q = FRect { x, y: r.y + 4. * s, w: 34. * s, h: 34. * s };
        items.push(Item { kind, r: q, disabled: false });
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
    let (a, m) = (inp.area, 8. * inp.s);
    let area = FRect { x: a.x + m, y: a.y + m, w: a.w - m * 2., h: a.h - m * 2. };
    let mut items = Vec::with_capacity(if expanded { 34 } else { 20 });
    let rail = tools(inp, area, active, &mut items)?;
    let bar = output(inp, area, rail, &mut items)?;
    let mode = modes(inp, area, bar, rail, &mut items);
    let above = bar.y1() <= inp.sel.y;
    let mut extra = vec![rail];
    extra.extend(mode);
    let start = items.len();
    let (mut pop, texts) = if expanded {
        (Some(more(inp, area, rail, &mut items)), Vec::new())
    } else {
        capture_popover(inp, bar, above, &mut items)
    };
    if let Some(p) = pop {
        let mut avoid = vec![rail, bar];
        avoid.extend(mode);
        let mut want = p;
        if inp.palette.is_some() || inp.pick.is_some() {
            // The swatch is in the tool controls, above the right edge.
            want.x = inp.sel.x1() - p.w;
            want.y = mode.map_or(inp.sel.y - 52. * inp.s, |r| r.y) - m - p.h;
        }
        // More opens next to the rail, even over the capture.
        if !expanded {
            avoid.push(inp.sel);
        }
        let pos = clear_slot(want, area, &avoid, m).or_else(|| {
            if expanded {
                return None;
            }
            avoid.pop();
            clear_slot(want, area, &avoid, m)
        });
        if let Some(q) = pos {
            relocate(&mut items[start..], p, q);
            pop = Some(q);
        }
    }
    Some(Toolbar { bar, pop, items, wrapped: false, above, texts, extra, mode, video: false, docked: false })
}
