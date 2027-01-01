//! Test the object mappings from Rustshot 0.2 and 0.3 using the same JSON
//! grammar and field readers they shared. An older editor must still draw
//! the opaque crop covers and either the blur or its pixelated fallback.
//! Keep these mappings independent of Clipit's document reader.

use super::*;

pub(crate) fn v020(s: &str) -> Result<Vec<Obj>> {
    decode::<1>(s)
}

pub(crate) fn v030(s: &str) -> Result<Vec<Obj>> {
    decode::<2>(s)
}

fn decode<const VERSION: u32>(s: &str) -> Result<Vec<Obj>> {
    let V::Obj(top) = parse(s)? else { bail!("annotations.json: not an object") };
    let get = |k: &str| top.iter().find(|(n, _)| n == k).map(|(_, v)| v);
    match get("version") {
        Some(V::Num(v)) if *v >= 1.0 && *v <= VERSION as f64 && v.fract() == 0.0 => {}
        Some(V::Num(v)) => bail!("annotations.json: version {v} is not supported (this build reads up to {VERSION})"),
        Some(_) => bail!("annotations.json: the version is not a number"),
        _ => bail!("annotations.json: no version"),
    }
    let Some(V::Arr(items)) = get("objects") else { bail!("annotations.json: no objects list") };
    if items.len() > MAX_OBJECTS {
        bail!("annotations.json: more than {MAX_OBJECTS} objects");
    }
    let mut out = Vec::with_capacity(items.len());
    for it in items {
        let V::Obj(fields) = it else { bail!("annotations.json: an object is not an object") };
        let ty = match fields.iter().find(|(n, _)| n == "type") {
            Some((_, V::Str(t))) => t.as_str(),
            _ => bail!("annotations.json: an object without a type"),
        };
        let f = F { ty, fields };
        let mut o = match ty {
            "pencil" => Obj::Path { pts: f.pts("pts")?, color: f.color("color")?, width: f.num("width")? },
            "line" => Obj::Line { a: f.pt("a")?, b: f.pt("b")?, color: f.color("color")?, width: f.num("width")? },
            "arrow" => Obj::Arrow { a: f.pt("a")?, b: f.pt("b")?, color: f.color("color")?, width: f.num("width")? },
            "rect" | "ellipse" => {
                let (r, color, width) = (f.rect("r")?, f.color("color")?, f.num("width")?);
                match (ty, f.bool_or("fill", false)?) {
                    ("rect", false) => Obj::Rect { r, color, width, radius: None },
                    ("rect", true) => Obj::RectFill { r, color, width, radius: None },
                    (_, false) => Obj::Ellipse { r, color, width },
                    (_, true) => Obj::EllipseFill { r, color, width },
                }
            }
            "marker" if f.get("pts").is_some() => Obj::MarkerPath { pts: f.pts("pts")?, color: f.color("color")?, width: f.num("width")? },
            "marker" => Obj::Marker { a: f.pt("a")?, b: f.pt("b")?, color: f.color("color")?, width: f.num("width")? },
            "text" => Obj::Text {
                pos: f.pt("pos")?,
                text: f.str("text")?.to_string(),
                color: f.color("color")?,
                size: f.num("size")?,
                fmt: if VERSION == 1 { TextFmt::default() } else { f.fmt(true)? },
            },
            // A blur's stand-in for older builds: the blur follows it.
            "pixelate" if VERSION >= 2 && matches!(f.get("stands_for"), Some(V::Str(s)) if s == "blur") => continue,
            "pixelate" => Obj::Pixelate { r: f.rect("r")?, cell: f.num("cell")? },
            "blur" if VERSION >= 2 => Obj::Blur { r: f.rect("r")?, sigma: f.num("sigma")? },
            "invert" => Obj::Invert { r: f.rect("r")? },
            "spotlight" => Obj::Spotlight { r: f.rect("r")? },
            "number" => Obj::Counter {
                c: f.pt("c")?,
                n: match f.need("n")? {
                    V::Num(n) if n.is_finite() => n.clamp(0.0, 1.0e6).round() as u32,
                    _ => bail!("annotations.json: number.n: not a finite number"),
                },
                color: f.color("color")?,
                d: f.num("d")?,
                tail: if f.get("tail").is_some() { Some(f.pt("tail")?) } else { None },
            },
            "callout" => Obj::Callout {
                r: f.rect("r")?,
                tail: f.pt("tail")?,
                text: f.str("text")?.to_string(),
                color: f.color("color")?,
                size: f.num("size")?,
                style: CalloutStyle::from_id(f.str("style")?).unwrap_or_default(),
                fill: f.bool_or("fill", true)?,
                fmt: if VERSION == 1 { TextFmt::default() } else { f.fmt(false)? },
            },
            "magnify" => Obj::Magnify {
                src: f.pt("src")?,
                dst: f.pt("dst")?,
                radius: f.num("radius")?,
                zoom: f.num("zoom")?,
                color: f.color("color")?,
                width: f.num("width")?,
            },
            _ => continue,
        };
        if VERSION >= 2 {
            crate::objects::edit::sanitize(&mut o);
        }
        out.push(o);
    }
    Ok(out)
}

// Written by the original v0.2.0 to_json on its every_kind fixture.
#[test]
fn round_trips_every_legacy_kind() {
    let fixture = include_str!("v020.json");
    let expected = super::tests::every_kind();
    assert_eq!(v020(fixture).unwrap(), expected);
    assert_eq!(from_json(fixture).unwrap(), expected);
    assert_eq!(to_json(&expected), fixture);
    assert!(v020(&to_json(&[])).unwrap().is_empty());
}

#[test]
fn reads_hand_written_json() {
    let s = r##" { "objects" : [ {"type":"arrow","width":4,"color":"#F04438","a":[10,20],"b":[2e2,8E1]},
        {"type":"sticker","x":1}, {"type":"text","pos":[0,0],"text":"\u00e9\ud83d\ude00\/","color":"#fff","size":12} ],
        "version": 1, "extra": {"nested": [null, true]} } "##;
    let v = v020(s).unwrap();
    assert_eq!(v.len(), 2, "the unknown sticker is skipped");
    assert_eq!(v[0], Obj::Arrow { a: Pt::new(10.0, 20.0), b: Pt::new(200.0, 80.0), color: C4::rgb(240, 68, 56), width: 4.0 });
    assert!(matches!(&v[1], Obj::Text { text, color, .. } if text == "é😀/" && *color == C4::rgb(255, 255, 255)));
}

#[test]
fn rejects_bad_documents() {
    for bad in [
        "",
        "[]",
        "{\"objects\":[]}",
        "{\"version\":2,\"objects\":[]}",
        "{\"version\":1}",
        "{\"version\":1,\"objects\":[{\"type\":\"line\",\"a\":[1,2]}]}",
        "{\"version\":1,\"objects\":[{\"type\":\"line\",\"a\":[1],\"b\":[1,2],\"color\":\"#000\",\"width\":1}]}",
        "{\"version\":1,\"objects\":[{\"type\":\"invert\",\"r\":[1,2,3,4]}]} trailing",
        "{\"version\":1,\"objects\":[{\"type\":\"text\",\"pos\":[0,0],\"text\":\"open,\"color\":\"#000\",\"size\":1}]}",
        "{\"version\":1,\"objects\":[{\"type\":\"rect\",\"r\":[0,0,1,1],\"color\":\"red\",\"width\":1}]}",
    ] {
        assert!(v020(bad).is_err(), "{bad:?}");
    }
    let deep = "[".repeat(200);
    assert!(v020(&deep).is_err());
}
