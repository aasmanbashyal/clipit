//! Real presses, keyboard events, rendering and History on a synthetic capture.
use super::*;
use crate::objects::numbered::{Anchor, Style, overlap};
use steps::Action as Step;

fn small(a: &mut App, sel: FRect) {
    let e = ed(a);
    e.sel = Some(sel);
    e.tool = None;
    e.cfg.start_tool = "numbered_rectangle".into();
    e.start_annotation();
    e.prepare(None, (0, 0), Instant::now());
    assert!(e.compact_drawing());
}

fn drag(a: &mut App, p: (i32, i32), q: (i32, i32)) {
    down(a, p.0, p.1);
    mv(a, q.0, q.1);
    up(a, q.0, q.1);
}

fn control(a: &mut App, step: Step) -> (i32, i32) {
    let e = ed(a);
    e.prepare(None, (0, 0), Instant::now());
    let m = e.obj.mini.as_ref().expect("step controls");
    let b = m.items.iter().find(|i| i.kind == toolbar::Kind::Btn(Act::Step(step))).expect("step button");
    mid(e.view().rect(b.r))
}

fn tap(a: &mut App, step: Step) {
    let (x, y) = control(a, step);
    mv(a, x, y);
    click(a, x, y);
}

fn set_number(a: &mut App, text: &str) {
    tap(a, Step::Number);
    for c in text.bytes() {
        key(a, c as u32);
    }
    key(a, wind::key::RETURN);
    assert!(ed(a).steps.input.is_none());
}

fn values(a: &mut App) -> Vec<u32> {
    ed(a)
        .objects
        .iter()
        .filter_map(|o| match o {
            Obj::Counter { n, .. } | Obj::NumberedRect { n, .. } => Some(*n),
            _ => None,
        })
        .collect()
}

#[test]
fn small_captures_leave_corners_and_centre_free_at_every_scale() {
    let _mods = hold(NONE);
    let mut a = app();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for (w, h) in [(16, 16), (32, 32), (64, 32), (120, 60), (150, 90), (260, 44)] {
            for x in [0, (1440 - w) / 2, 1440 - w] {
                for y in [0, (900 - h) / 2, 900 - h] {
                    ed(&mut a).shot.scale = scale;
                    let sr = r(x as f32, y as f32, w as f32, h as f32);
                    small(&mut a, sr);
                    let e = ed(&mut a);
                    let displayed = e.work_area().map_or(sr, |w| w.screen());
                    let tb = e.toolbar.as_ref().unwrap();
                    let mini = e.scene.as_ref().unwrap().mini.as_ref().unwrap();
                    for ui in std::iter::once(tb.bar).chain(tb.extra.iter().copied()).chain(e.label_at).chain([mini.r]) {
                        assert_eq!(overlap(ui, displayed), 0.0, "{scale} {sr:?} {displayed:?} {ui:?}");
                    }
                    assert_eq!(overlap(tb.bar, mini.r), 0.0);
                    let (l, t) = (displayed.x as i32, displayed.y as i32);
                    let (right, b) = (displayed.x1() as i32 - 1, displayed.y1() as i32 - 1);
                    for (px, py) in [(l, t), (right, b), (l, b), (right, t), mid(displayed)] {
                        let p = Pt::new(px as f32, py as f32);
                        assert_eq!(e.pointer_at(p, NONE, true), Cursor::Cross, "{scale} {sr:?} {p:?}");
                        e.pointer_down(p);
                        assert!(matches!(e.interact, Interact::Drawing { .. }), "blocked at {p:?}");
                        e.pointer_up();
                    }
                    assert!(e.objects.is_empty());
                    assert_eq!(e.sel, Some(sr));
                    e.apply_act(Act::Tool(Tool::Select), Pt::new(sr.x, sr.y));
                    assert!(e.sel_handle_at(Pt::new(sr.x, sr.y)).is_some());
                    assert!(e.work_area().is_none());
                }
            }
        }
    }
}

#[test]
fn compact_zoom_is_display_only_and_white_margins_are_explicit() {
    let _mods = hold(NONE);
    let mut a = app();
    let sel = r(0., 0., 64., 32.);
    small(&mut a, sel);
    let v = ed(&mut a).view();
    assert_eq!(v.z, 4.);
    let p = v.to_win(Pt::new(3., 4.));
    let q = v.to_win(Pt::new(44., 26.));
    drag(&mut a, (p.x as i32, p.y as i32), (q.x as i32, q.y as i32));
    let e = ed(&mut a);
    e.rebuild();
    assert!(matches!(e.objects[0],Obj::NumberedRect { n: 1, r: frame, .. } if frame == r(3.,4.,41.,22.)));
    let native = e.output_picture(sel);
    assert_eq!(native.dimensions(), (64, 32));
    tap(&mut a, Step::Zoom);
    assert!(ed(&mut a).work_area().is_none());
    tap(&mut a, Step::Zoom);
    assert_eq!(ed(&mut a).view().z, 4.);
    tap(&mut a, Step::Padding);
    let e = ed(&mut a);
    assert_eq!(e.padding(), 24);
    let img = e.output_picture(sel);
    assert_eq!(img.dimensions(), (112, 80));
    let (mut base, objs) = e.padded_history(sel);
    assert_eq!(base.crop(24, 24, 64, 32), e.export_plain(sel));
    assert!(base.crop(0, 0, 112, 24).as_raw().iter().all(|&b| b == 255));
    assert!(matches!(objs[0],Obj::NumberedRect {badge,..} if overlap(badge, r(24.,24.,64.,32.)) == 0.0));
    crate::objects::render_all(&mut base, &crate::objects::from_json(&crate::objects::to_json(&objs)).unwrap(), e.font.as_ref());
    assert!(base == img);
    tap(&mut a, Step::Padding);
    let e = ed(&mut a);
    e.rebuild();
    assert!(native == e.output_picture(sel));
    key(&mut a, b'V' as u32);
    assert!(ed(&mut a).work_area().is_none());
    assert_eq!(ed(&mut a).sel, Some(sel));
}

#[test]
fn padding_survives_select_and_keeps_repeat_at_the_original_region() {
    let _mods = hold(NONE);
    let mut a = app();
    a.history_root = Some(std::env::temp_dir().join("clipit-compact-history-unused"));
    small(&mut a, r(300., 200., 64., 32.));
    tap(&mut a, Step::Padding);
    let e = ed(&mut a);
    e.prepare(None, (0, 0), Instant::now());
    assert_eq!(e.sample(Pt::new(280., 184.)), C4::rgb(255, 255, 255));
    key(&mut a, b'V' as u32);
    assert!(ed(&mut a).work_area().is_none());
    assert_eq!(ed(&mut a).padding(), 24);
    // Stop before the platform action. Inspect exactly what Copy and
    // History would receive without touching the system clipboard.
    let State::Edit(mut edit) = std::mem::replace(&mut a.st, State::Hidden) else { unreachable!() };
    edit.tasks = vec![Task::Copy];
    a.finish(&mut edit, false);
    let State::Finish(job) = &a.st else { panic!("finish job") };
    assert_eq!(job.img.dimensions(), (112, 80));
    assert_eq!(job.sel_global, (276, 176));
    assert_eq!(job.hist.as_ref().unwrap().original.dimensions(), (112, 80));
    assert_eq!(a.last_region, Some((300, 200, 64, 32)));
}

#[test]
fn compact_controls_only_offer_views_that_fit() {
    let mut a = app();
    for sel in [r(0., 0., 1440., 24.), r(0., 0., 28., 900.)] {
        small(&mut a, sel);
        let e = ed(&mut a);
        assert!(e.work_area().is_none());
        assert!(e.step_controls().iter().all(|b| !matches!(b.action, Step::Zoom | Step::Padding)));
        let bar = e.toolbar.as_ref().unwrap().bar;
        let strip = e.scene.as_ref().unwrap().mini.as_ref().unwrap().r;
        assert_eq!(overlap(bar, strip) + overlap(bar, sel) + overlap(strip, sel), 0.);
    }
}

#[test]
fn compact_controls_clear_tall_strips_on_scaled_displays() {
    let mut a = app();
    for (w, h, scale) in [(1280, 720, 2.0), (1366, 768, 1.5), (1024, 768, 2.0), (1440, 900, 1.25)] {
        ed(&mut a).shot.monitors = vec![(0, 0, w, h)];
        ed(&mut a).shot.scale = scale;
        for sr in [r(w as f32 / 2. - 40., 0., 80., h as f32), r(w as f32 / 2. - 30., h as f32 / 2. - 16., 60., 32.)] {
            small(&mut a, sr);
            let e = ed(&mut a);
            for palette in [false, true] {
                e.palette_open = palette;
                e.prepare(None, (0, 0), Instant::now());
                let tb = e.toolbar.as_ref().unwrap();
                let canvas = e.work_area().map_or(sr, |w| w.screen());
                let strip = e.scene.as_ref().unwrap().mini.as_ref().unwrap().r;
                let mut occupied = vec![canvas];
                for ui in std::iter::once(tb.bar).chain(tb.mode).chain(tb.pop).chain([strip]) {
                    assert!(
                        ui.x >= -0.01 && ui.y >= -0.01 && ui.x1() <= w as f32 + 0.01 && ui.y1() <= h as f32 + 0.01,
                        "{w} {h} {scale} {ui:?}"
                    );
                    assert!(occupied.iter().all(|r| overlap(*r, ui) < 0.1), "{w} {h} {scale} {ui:?} {occupied:?}");
                    occupied.push(ui);
                }
            }
            e.palette_open = false;
        }
    }
}

#[test]
fn expanded_step_controls_clear_the_rail_and_close_button() {
    for (w, h, scale, crop) in [
        (1024, 768, 2., r(440., 100., 573., 538.)),
        (1280, 720, 1.5, r(0., 4., 640., 713.)),
    ] {
        let mut a = preview_app(theme::DARK, Some(crop));
        let e = ed(&mut a);
        e.shot.monitors = vec![(0, 0, w, h)];
        e.shot.scale = scale;
        e.tool = Some(Tool::NumberedRect);
        for open in [true, false] {
            tap_action(&mut a, Act::Style);
            let e = ed(&mut a);
            assert_eq!(e.steps.details, open);
            e.prepare(None, (0, 0), Instant::now());
            let tb = e.toolbar.as_ref().unwrap();
            let strip = e.scene.as_ref().unwrap().mini.as_ref().unwrap().r;
            assert!(tb.rail().is_some());
            assert!(tb.surfaces().all(|p| overlap(p, strip) < 0.1));
            assert!(e.label_at.is_none_or(|r| tb.surfaces().all(|p| overlap(p, r) < 0.1)));
        }
    }
}

/// These are image coordinates on a Retina desktop with a menu bar and a
/// bottom Dock. The display is left of the primary screen in global space.
#[test]
fn every_capture_control_stays_inside_the_work_area() {
    let shot = Shot {
        origin: (-3024, 0), size: (3024, 1964), scale: 2.,
        image: PixBuf::from_pixel(3024, 1964, [24, 25, 26, 255]),
        monitors: vec![(0, 0, 3024, 1964)],
    };
    let mut a = preview_app_with(theme::DARK, None, shot);
    let e = ed(&mut a);
    e.display_frames = vec![((-3024, 0, 3024, 1964), (-3024, 66, 3024, 1790))];
    let area = r(0., 66., 3024., 1790.);
    for crop in [
        r(903., 203., 1493., 1454.), r(1364., 424., 362., 314.),
        r(0., 0., 1632., 1064.), r(1440., 0., 1584., 1218.),
        r(501., 0., 2104., 1404.), r(0., 0., 3024., 1964.),
    ] {
        e.sel = Some(crop);
        e.tool = Some(Tool::NumberedRect);
        for view in ["default", "expanded", "more", "palette", "wheel", "size", "copy", "video", "return"] {
            e.set_video(view == "video");
            e.steps.details = view != "default";
            e.tool_menu = (view == "more").then_some(toolbar::ToolMenu::More);
            e.palette_open = view == "palette";
            e.pick = (view == "wheel").then(|| pick::Picker::new(pick::Target::Tool, e.color(), None));
            e.size_menu = view == "size";
            e.snip.copy_menu = view == "copy";
            e.prepare(None, (0, 0), Instant::now());
            let t = e.toolbar.as_ref().unwrap();
            let m = e.scene.as_ref().unwrap().mini.as_ref();
            if view == "expanded" || view == "default" { assert!(m.is_some()); }
            if matches!(view, "palette" | "wheel" | "size" | "copy") { assert!(t.pop.is_some()); }
            let mut seen = Vec::new();
            for p in t.surfaces().chain(e.label_at).chain(m.map(|m| m.r)) {
                assert!(p.x >= area.x && p.y >= area.y && p.x1() <= area.x1() && p.y1() <= area.y1(), "{view} {crop:?}: {p:?}");
                assert!(seen.iter().all(|q| overlap(p, *q) < 0.1), "{view} {crop:?}: {p:?} overlaps {seen:?}");
                seen.push(p);
            }
            assert_eq!(e.sel, Some(crop));
        }
    }
}

#[test]
fn mode_clicks_keep_the_icons_readout_and_tool_in_place() {
    if !rec_ui::supported() { return; }
    let mut a = app();
    let crop = r(682., 212., 181., 157.);
    let e = ed(&mut a);
    e.sel = Some(crop);
    e.tool = Some(Tool::NumberedRect);
    e.steps.details = true;
    let controls = |a: &mut App| {
        let e = ed(a);
        e.prepare(None, (0, 0), Instant::now());
        let t = e.toolbar.as_ref().unwrap();
        let buttons = [false, true].map(|video| {
            let b = t.items.iter().find(|i| matches!(i.kind, toolbar::Kind::Mode { video: v, .. } if v == video)).unwrap();
            assert_eq!(b.r.w, b.r.h);
            assert_eq!(b.kind, toolbar::Kind::Mode { video, on: video == e.rec.open });
            b.r
        });
        (buttons, t.mode.unwrap(), e.label_at.unwrap())
    };
    let before = controls(&mut a);
    for on in [true, false] {
        let (x, y) = mid(before.0[usize::from(on)]);
        click(&mut a, x, y);
        assert_eq!(controls(&mut a), before);
        let e = ed(&mut a);
        assert_eq!(e.rec.open, on);
        assert_eq!(e.sel, Some(crop));
        assert_eq!(e.obj.mini.is_none(), on);
        assert_eq!(e.tool, (!on).then_some(Tool::NumberedRect));
    }
    assert!(ed(&mut a).steps.details);
}

#[test]
fn badge_sizes_wrap_beside_copy_at_high_zoom() {
    let mut a = app();
    let e = ed(&mut a);
    e.shot.scale = 2.5;
    e.shot.monitors = vec![(0, 0, 1280, 1024)];
    e.display_frames = vec![((0, 0, 1280, 1024), (0, 82, 1280, 807))];
    e.sel = Some(r(0., 0., 128., 82.));
    e.tool = Some(Tool::NumberedRect);
    e.steps.details = true;
    e.snip.copy_menu = true;
    e.prepare(None, (0, 0), Instant::now());
    let m = e.scene.as_ref().unwrap().mini.as_ref().unwrap();
    assert!(m.r.y >= 82. && m.r.y1() <= 889.);
    assert!(e.toolbar.as_ref().unwrap().surfaces().all(|p| overlap(m.r, p) < 0.1));
    let sizes: Vec<_> = m.inp.controls.iter().filter_map(|c| matches!(c.action, Step::BadgeSize(_)).then_some(c.label.as_str())).collect();
    assert_eq!(sizes, ["S", "M", "L"]);
}

#[test]
fn new_numbers_fit_the_display_and_respect_a_manual_size() {
    let mut a = app();
    act(&mut a, Act::Tool(Tool::NumberedRect));
    let e = ed(&mut a);
    for (scale, px) in [(1., 32.), (1.5, 48.), (2., 64.)] {
        e.shot.scale = scale;
        assert_eq!(e.new_step_style().size, px);
    }
    e.change_style(Step::BadgeSize(2), None);
    assert_eq!(e.new_step_style().size, 80.);
    e.shot.scale = 1.;
    assert_eq!(e.new_step_style().size, 80.);
    assert_eq!(steps::Steps::from_cfg(&e.cfg).style.size, 80.);
}

#[test]
fn saved_rectangle_style_includes_square_corners_and_independent_color() {
    let mut a = app();
    act(&mut a, Act::Tool(Tool::NumberedRect));
    let e = ed(&mut a);
    e.cfg.tool_sizes.insert("corner".into(), 0.);
    e.steps = steps::Steps::from_cfg(&e.cfg);
    e.change_style(Step::BadgeSize(0), None);
    e.change_style(Step::BadgeColor, None);
    let cfg = config::parse_config(&config::to_toml(&e.cfg)).unwrap();
    let st = steps::Steps::from_cfg(&cfg).style;
    assert_eq!((st.radius, st.size), (0.0, 24.0));
    assert!(st.color.is_some());
    assert_eq!(st, e.new_step_style());
    assert!(config::parse_config("tool_rect_size = 0").is_err());
}

#[test]
fn custom_numbers_insert_close_gaps_and_undo_without_spending_a_slip() {
    let _mods = hold(NONE);
    let mut a = app();
    act(&mut a, Act::Tool(Tool::NumberedRect));
    set_number(&mut a, "12");
    drag(&mut a, (350, 290), (351, 291));
    assert!(ed(&mut a).objects.is_empty());
    assert_eq!(ed(&mut a).next_counter(), 12);
    drag(&mut a, (350, 290), (460, 350));
    act(&mut a, Act::Tool(Tool::Counter));
    click(&mut a, 650, 300);
    assert_eq!(values(&mut a), [12, 13]);
    set_number(&mut a, "12");
    click(&mut a, 760, 450);
    assert_eq!(values(&mut a), [13, 14, 12]);
    act(&mut a, Act::Undo);
    assert_eq!(values(&mut a), [12, 13]);
    act(&mut a, Act::Redo);
    tap_action(&mut a, Act::Style);
    tap(&mut a, Step::Renumber);
    assert_eq!(values(&mut a), [2, 3, 1]);
    act(&mut a, Act::Undo);
    assert_eq!(values(&mut a), [13, 14, 12]);
    click(&mut a, 650, 300);
    set_number(&mut a, "7");
    assert_eq!(values(&mut a), [13, 7, 12]);
    tap(&mut a, Step::Number);
    key(&mut a, b'1' as u32);
    key(&mut a, wind::key::ESCAPE);
    assert_eq!(values(&mut a), [13, 7, 12]);
}

#[test]
fn badge_drag_and_style_survive_reopening_and_conversion() {
    let _mods = hold(NONE);
    let mut a = app();
    act(&mut a, Act::Tool(Tool::Rect));
    drag(&mut a, (380, 350), (610, 470));
    let Obj::Rect { radius: Some(original_radius), .. } = ed(&mut a).objects[0] else { panic!() };
    click(&mut a, 380, 400);
    tap(&mut a, Step::Convert);
    assert_eq!(values(&mut a), [1]);
    tap(&mut a, Step::BadgeSize(2));
    tap(&mut a, Step::BadgeColor);
    let Obj::NumberedRect { badge, .. } = ed(&mut a).objects[0] else { panic!() };
    drag(&mut a, mid(badge), (368, 410));
    let e = ed(&mut a);
    e.rebuild();
    let expected = e.objects[0].clone();
    let Obj::NumberedRect { r: frame, badge, style: Some(st), width, .. } = expected else { panic!() };
    assert!(st.pinned && st.color.is_some());
    assert_eq!((st.anchor, st.radius, st.size), (Anchor::Left, original_radius, 40.));
    assert_eq!(badge.x1(), frame.x);
    assert_eq!(frame, r(380., 350., 230., 120.));
    assert_eq!(width, e.mem.size(Tool::Rect));
    let objs = crate::objects::from_json(&crate::objects::to_json(&e.objects)).unwrap();
    assert_eq!(objs, e.objects);
    let mut resized = objs[0].clone();
    let larger = r(360., 300., 300., 180.);
    crate::objects::edit::map_box(&mut resized, frame, larger);
    resized.fit_badge(BIG);
    assert!(matches!(resized, Obj::NumberedRect {badge:b,..} if b.x1() == 360. && b.y+b.h/2. == 390.));
    let rot = crate::imgedit::Orient { rot: 1, flip: false };
    let turned = rot.map_obj(&expected, (1440, 900), None);
    assert!(matches!(turned, Obj::NumberedRect { style: Some(Style { anchor: Anchor::Top, .. }), .. }));
    let out = settled_frame(&mut a);
    let e = ed(&mut a);
    assert_eq!(overlap(e.obj.mini.as_ref().unwrap().r, badge), 0.);
    assert!(!out.as_raw().is_empty());
    tap(&mut a, Step::Auto);
    assert!(matches!(ed(&mut a).objects[0], Obj::NumberedRect { style: Some(Style { pinned: false, .. }), .. }));
    act(&mut a, Act::Undo);
    assert_eq!(ed(&mut a).objects[0], expected);
    ed(&mut a).obj.sel = vec![0];
    tap(&mut a, Step::Convert);
    assert!(matches!(ed(&mut a).objects[0], Obj::Rect { radius: Some(rad), .. } if rad == original_radius));
    act(&mut a, Act::Undo);
    assert_eq!(ed(&mut a).objects[0], expected);
}

#[test]
fn auto_badges_avoid_other_rows_and_cropped_out_frames() {
    let _mods = hold(NONE);
    let mut a = app();
    act(&mut a, Act::Tool(Tool::NumberedRect));
    drag(&mut a, (400, 300), (630, 332));
    drag(&mut a, (400, 340), (630, 372));
    let e = ed(&mut a);
    let Obj::NumberedRect { badge, .. } = e.objects[1] else { panic!() };
    assert_eq!(overlap(badge, r(400., 300., 230., 32.)), 0.);
    let sel = r(350., 190., 350., 106.);
    e.sel = Some(sel);
    e.rebuild();
    assert!(e.export(sel) == e.export_plain(sel));
}

#[test]
fn drawing_aligns_box_edges_and_alt_bypasses() {
    let _mods = hold(NONE);
    let mut a = app();
    act(&mut a, Act::Tool(Tool::Rect));
    drag(&mut a, (320, 240), (515, 300));
    down(&mut a, 323, 400);
    mv(&mut a, 512, 470);
    assert_eq!(ed(&mut a).obj.guides.len(), 2);
    up(&mut a, 512, 470);
    assert!(matches!(ed(&mut a).objects[1],Obj::Rect{r:q,..} if q == r(320.,400.,195.,70.)));
    let _alt = hold(Mods { alt: true, ..NONE });
    drag(&mut a, (323, 540), (512, 610));
    assert!(matches!(ed(&mut a).objects[2],Obj::Rect{r:q,..} if q == r(323.,540.,189.,70.)));
}
