// Bakes the UI font (Inter subset) into static tables, and embeds the app
// icon (resource ID 1) and version info into clipit.exe. The icon is
// Windows MSVC targets only and never fails the build (a missing rc.exe
// just means no icon). The font outlines are DEFLATE-compressed here with
// the crate's own compressor and inflated on first use. The data files the
// app downloads on demand (lang/<tag>.txt; src/fetch.rs) are listed with
// their sizes and SHA-256 in `$OUT_DIR/lang_manifest.rs`.
#[path = "src/deflate.rs"]
mod deflate;
#[path = "src/sha256.rs"]
#[allow(dead_code)]
mod sha256;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/deflate.rs");
    println!("cargo:rerun-if-changed=src/sha256.rs");
    println!("cargo:rerun-if-changed=packaging/icons/clipit.ico");
    println!("cargo:rerun-if-env-changed=RC");
    bake_font();
    pack_i18n();
    // Check the *target*, not the host: cross-target checks run build.rs on the host.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    if let Err(e) = embed() {
        println!("cargo:warning=clipit: not embedding icon/version info: {e}");
    }
}

fn embed() -> Result<(), String> {
    let rc = find_rc().ok_or("rc.exe not found (Windows SDK)")?;
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?);
    let out_dir = PathBuf::from(env::var("OUT_DIR").map_err(|e| e.to_string())?);
    let ico = manifest.join("packaging").join("icons").join("clipit.ico");
    if !ico.exists() {
        return Err(format!("{} missing", ico.display()));
    }
    let ico = ico.to_string_lossy().replace('\\', "\\\\");
    let ver = env::var("CARGO_PKG_VERSION").map_err(|e| e.to_string())?;
    let num = |k: &str| env::var(k).unwrap_or_else(|_| "0".into());
    let (maj, min, pat) = (
        num("CARGO_PKG_VERSION_MAJOR"),
        num("CARGO_PKG_VERSION_MINOR"),
        num("CARGO_PKG_VERSION_PATCH"),
    );
    let rc_src = format!(
        r#"#pragma code_page(65001)
1 ICON "{ico}"

1 VERSIONINFO
FILEVERSION {maj},{min},{pat},0
PRODUCTVERSION {maj},{min},{pat},0
FILEOS 0x4
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Clipit"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "clipit"
      VALUE "OriginalFilename", "clipit.exe"
      VALUE "ProductName", "Clipit"
      VALUE "CompanyName", "Aasman Bashyal"
      VALUE "LegalCopyright", "© 2027 Aasman Bashyal. Based on Rustshot © 2026 PowerNapps."
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let rc_path = out_dir.join("clipit.rc");
    let res_path = out_dir.join("clipit.res");
    fs::write(&rc_path, rc_src).map_err(|e| e.to_string())?;
    let out = Command::new(&rc)
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(&rc_path)
        .output()
        .map_err(|e| format!("running {}: {e}", rc.display()))?;
    if !out.status.success() {
        return Err(format!(
            "rc.exe failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
    Ok(())
}

fn find_rc() -> Option<PathBuf> {
    if let Some(p) = env::var_os("RC") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    let pf = env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
    let bin = pf.join("Windows Kits").join("10").join("bin");
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for e in fs::read_dir(&bin).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("10.") {
            continue;
        }
        let rc = e.path().join("x64").join("rc.exe");
        if !Path::new(&rc).exists() {
            continue;
        }
        let key: Vec<u32> = name.split('.').filter_map(|p| p.parse().ok()).collect();
        if best.as_ref().is_none_or(|(k, _)| key > *k) {
            best = Some((key, rc));
        }
    }
    best.map(|(_, p)| p)
}

/// Bake the embedded Inter subset into `$OUT_DIR/font_baked.rs`: metrics,
/// cmap, advances, bounding boxes, kerning pairs and outlines (lines and
/// quadratics in half font units, exactly the curves ab_glyph produces), so
/// the UI font needs no font parser at run time. `OPS` packs 2-bit segment
/// codes four per byte (0 move, 1 line, 2 quad); `PTS` holds the x, y
/// pairs they consume (1, 1 and 2 points).
fn bake_font() {
    use ab_glyph::{Font, FontRef, GlyphId, OutlineCurve, Point};
    use std::fmt::Write as _;
    const SRC: &str = "assets/fonts/Inter-Medium.subset.ttf";
    println!("cargo:rerun-if-changed={SRC}");
    let bytes = fs::read(SRC).expect("read the Inter subset");
    let font = FontRef::try_from_slice(&bytes).expect("parse the Inter subset");

    let mut cmap: Vec<(char, GlyphId)> = font
        .codepoint_ids()
        .filter(|(g, _)| g.0 != 0)
        .map(|(g, c)| (c, g))
        .collect();
    cmap.sort_by_key(|&(c, _)| c);
    cmap.dedup_by_key(|&mut (c, _)| c);
    // Slots: .notdef first (what unmapped characters draw), then each
    // mapped glyph once.
    let mut gids: Vec<GlyphId> = vec![GlyphId(0)];
    for &(c, g) in &cmap {
        assert_eq!(font.glyph_id(c), g, "cmap mismatch for {c:?}");
        if !gids.contains(&g) {
            gids.push(g);
        }
    }
    assert!(gids.len() <= 65536, "more than 65536 glyphs: widen the slot type");
    let slot = |g: GlyphId| gids.iter().position(|&x| x == g).unwrap();
    let int = |v: f32| -> i16 {
        assert!(v.fract() == 0.0 && v.abs() < 32767.0, "value {v} is not an i16");
        v as i16
    };
    // Half units: implied on-curve points are midpoints of integer points.
    let half = |p: Point, pts: &mut Vec<i16>| {
        pts.push(int(p.x * 2.0));
        pts.push(int(p.y * 2.0));
    };

    let mut glyphs = String::new();
    let mut ops: Vec<u8> = Vec::new();
    let mut pts: Vec<i16> = Vec::new();
    for &g in &gids {
        let adv = font.h_advance_unscaled(g);
        assert!(adv.fract() == 0.0 && (0.0..65535.0).contains(&adv), "advance {adv}");
        let (op0, pt0) = (ops.len(), pts.len());
        let bbox = match font.outline(g) {
            Some(o) => {
                let mut cur: Option<Point> = None;
                for c in &o.curves {
                    let (p0, end) = match *c {
                        OutlineCurve::Line(a, b) | OutlineCurve::Quad(a, _, b) => (a, b),
                        OutlineCurve::Cubic(..) => panic!("cubic curve in a TrueType font"),
                    };
                    if cur != Some(p0) {
                        ops.push(0);
                        half(p0, &mut pts);
                    }
                    match *c {
                        OutlineCurve::Line(_, b) => {
                            ops.push(1);
                            half(b, &mut pts);
                        }
                        OutlineCurve::Quad(_, ctl, b) => {
                            ops.push(2);
                            half(ctl, &mut pts);
                            half(b, &mut pts);
                        }
                        OutlineCurve::Cubic(..) => unreachable!(),
                    }
                    cur = Some(end);
                }
                // ab_glyph's bounds are (x_min, y_max)..(x_max, y_min).
                let b = o.bounds;
                [int(b.min.x), int(b.min.y), int(b.max.x), int(b.max.y)]
            }
            None => [0; 4],
        };
        writeln!(
            glyphs,
            "    G {{ adv: {adv}, bbox: {bbox:?}, op: {op0}, n_ops: {}, pt: {} }},",
            ops.len() - op0,
            pt0 / 2
        )
        .unwrap();
    }
    assert!(ops.len() < 65536 && pts.len() / 2 < 65536);

    let mut kern = Vec::new();
    for (i, &a) in gids.iter().enumerate() {
        for (j, &b) in gids.iter().enumerate() {
            let k = font.kern_unscaled(a, b);
            if k != 0.0 {
                kern.push((i, j, int(k)));
            }
        }
    }

    let mut out = String::new();
    let w = &mut out;
    writeln!(w, "// @generated by build.rs from {SRC}; do not edit.").unwrap();
    writeln!(w, "pub const UNITS_PER_EM: u16 = {};", font.units_per_em().unwrap() as u16).unwrap();
    writeln!(w, "pub const ASCENT: i16 = {};", int(font.ascent_unscaled())).unwrap();
    writeln!(w, "pub const DESCENT: i16 = {};", int(font.descent_unscaled())).unwrap();
    writeln!(w, "pub const LINE_GAP: i16 = {};", int(font.line_gap_unscaled())).unwrap();
    writeln!(w, "/// (codepoint, glyph slot), sorted by codepoint.").unwrap();
    writeln!(w, "pub static CMAP: [(char, u16); {}] = [", cmap.len()).unwrap();
    for &(c, g) in &cmap {
        writeln!(w, "    ({c:?}, {}),", slot(g)).unwrap();
    }
    writeln!(w, "];\npub static GLYPHS: [G; {}] = [\n{glyphs}];", gids.len()).unwrap();
    writeln!(w, "/// (left slot, right slot, adjustment), sorted.").unwrap();
    writeln!(w, "pub static KERN: [(u16, u16, i16); {}] = {kern:?};", kern.len()).unwrap();
    let packed: Vec<u8> = ops
        .chunks(4)
        .map(|c| c.iter().enumerate().fold(0u8, |acc, (i, &o)| acc | (o << (2 * i))))
        .collect();
    // OPS and PTS go in DEFLATE-compressed (fonts.rs inflates them once):
    // the packed ops, then the points as zigzag deltas from the previous
    // coordinate of the same axis, low bytes then high bytes.
    let mut blob = packed.clone();
    let (mut lo, mut hi) = (Vec::new(), Vec::new());
    let mut last = [0i16; 2];
    for (i, &v) in pts.iter().enumerate() {
        let d = v.wrapping_sub(last[i % 2]);
        last[i % 2] = v;
        let z = ((d << 1) ^ (d >> 15)) as u16;
        lo.push(z as u8);
        hi.push((z >> 8) as u8);
    }
    blob.extend(lo);
    blob.extend(hi);
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let z = deflate::deflate(&blob, deflate::Effort::BEST);
    fs::write(out_dir.join("font_outlines.z"), &z).expect("write font_outlines.z");
    writeln!(w, "pub const N_OPS_BYTES: usize = {};", packed.len()).unwrap();
    writeln!(w, "pub const N_PTS: usize = {};", pts.len()).unwrap();
    writeln!(w, "/// The packed ops, then the point coordinates (see build.rs).").unwrap();
    writeln!(w, r#"pub static OUTLINES_Z: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/font_outlines.z"));"#).unwrap();
    fs::write(out_dir.join("font_baked.rs"), out).expect("write font_baked.rs");
}

const PLURAL_FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// `\n`, `\t`, `\\` and `\s` (a space, for an edge the trim would eat).
fn unescape(v: &str, at: &str) -> String {
    let mut out = String::new();
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('s') => out.push(' '),
            Some('\\') => out.push('\\'),
            other => panic!("{at}: unknown escape \\{}", other.map(String::from).unwrap_or_default()),
        }
    }
    out
}

/// English entries, including any en.<part>.txt files.
fn read_english(path: &Path) -> Vec<(String, Option<usize>, String, usize)> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut entries = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let at = format!("{}:{}", path.display(), n + 1);
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (k, v) = line.split_once('=').unwrap_or_else(|| panic!("{at}: expected `key = value`"));
        let (k, v) = (k.trim(), unescape(v.trim(), &at));
        // NUL and 0x1F separate the packed table's values and plural forms.
        if let Some(c) = v.chars().find(|&c| c.is_control() && c != '\n' && c != '\t') {
            panic!("{at}: control character U+{:04X} in a value", c as u32);
        }
        if k.starts_with('@') {
            continue;
        }
        let (base, form) = match k.split_once('[') {
            Some((b, f)) => {
                let f = f.strip_suffix(']').unwrap_or_else(|| panic!("{at}: unclosed ["));
                let i = PLURAL_FORMS.iter().position(|&p| p == f).unwrap_or_else(|| panic!("{at}: unknown plural form {f}"));
                (b, Some(i))
            }
            None => (k, None),
        };
        assert!(
            !base.is_empty() && base.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b)),
            "{at}: bad key {base:?} (a-z 0-9 . _ -)"
        );
        entries.push((base.to_string(), form, v, n + 1));
    }
    entries
}

/// The `{name}` placeholders of `s`, sorted.
fn placeholders(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        rest = &rest[i + 1..];
        if let Some(j) = rest.find('}') {
            let name = &rest[..j];
            if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                v.push(name.to_string());
                rest = &rest[j + 1..];
            }
        }
    }
    v.sort();
    v.dedup();
    v
}

/// Build the language picker and download manifest together. Read every
/// optional pack once and hash its original bytes, including line endings.
fn translations(files: &[PathBuf], out_dir: &Path) -> Vec<(String, String, bool)> {
    use std::fmt::Write;
    let mut available = Vec::new();
    let mut manifest = String::from("pub static LANGS: &[DataFile] = &[\n");
    for path in files {
        let Some(tag) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        if tag == "en" || tag.is_empty() || tag.len() > 16 || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            continue;
        }
        let bytes = fs::read(path).expect("read a language file");
        let size = bytes.len();
        let hex = sha256::hex(&sha256::digest(&bytes));
        writeln!(manifest, r#"    DataFile {{ asset: "lang-{tag}.txt", rel: "lang/{tag}.txt", size: {size}, sha256: "{hex}", strict: false }},"#).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let meta = |m: &str| {
            text.lines().find_map(|l| {
                let (k, v) = l.trim_start_matches('\u{feff}').split_once('=')?;
                (k.trim() == m).then(|| v.trim().to_string())
            })
        };
        let name = meta("@name").filter(|n| !n.is_empty()).unwrap_or_else(|| tag.to_string());
        let rtl = meta("@dir").is_some_and(|d| d.eq_ignore_ascii_case("rtl"));
        available.push((tag.to_string(), name, rtl));
    }
    manifest.push_str("];\n");
    fs::write(out_dir.join("lang_manifest.rs"), manifest).expect("write lang_manifest.rs");
    available.sort_by_key(|a| a.0.to_ascii_lowercase());
    available
}

/// Pack the English catalog (`assets/lang/en.txt`, and `en.<part>.txt` beside it)
/// into `$OUT_DIR/i18n_table.rs` (the sorted keys, their placeholders,
/// which are plural; the other languages' tags and names) and
/// `$OUT_DIR/i18n.bin` (the values in key order, NUL-terminated, a plural
/// entry's six CLDR forms joined by 0x1F, DEFLATE-compressed). Other
/// languages are not embedded: their files are release assets the app
/// downloads when one is picked (`src/i18n/files.rs`).
fn pack_i18n() {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    println!("cargo:rerun-if-changed=assets/lang");
    let mut files: Vec<_> = fs::read_dir("assets/lang").expect("read assets/lang/")
        .map(|e| e.expect("language file").path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let others = translations(&files, &out_dir);
    // A plain key uses slot 5. Plurals store all six forms.
    let mut keys: BTreeMap<String, [Option<String>; 6]> = BTreeMap::new();
    let mut plural: BTreeMap<String, bool> = BTreeMap::new();
    for path in files.iter().filter(|p| p.file_name().is_some_and(|s| s.as_encoded_bytes().starts_with(b"en."))) {
        for (k, form, v, line) in read_english(path) {
            let at = || format!("{}:{line}", path.display());
            if let Some(p) = plural.insert(k.clone(), form.is_some()) {
                assert_eq!(p, form.is_some(), "{}: {k} is both plain and plural", at());
            }
            assert!(!v.is_empty(), "{}: empty value for {k}", at());
            let slot = &mut keys.entry(k.clone()).or_default()[form.unwrap_or(5)];
            assert!(slot.replace(v).is_none(), "{}: duplicate key {k}", at());
        }
    }
    assert!(!keys.is_empty(), "missing assets/lang/en.txt");
    for (k, f) in &keys {
        if plural[k] {
            assert!(f[1].is_some() && f[5].is_some(), "lang/en.txt: plural {k} needs [one] and [other]");
        }
    }
    let names: Vec<&String> = keys.keys().collect();
    assert!(names.len() < 65536, "too many i18n keys");
    let ph: Vec<Vec<String>> = keys
        .values()
        .map(|f| {
            let mut all: Vec<String> = f.iter().flatten().flat_map(|v| placeholders(v)).collect();
            all.sort();
            all.dedup();
            all
        })
        .collect();

    let mut raw = Vec::new();
    for (k, forms) in &keys {
        if plural[k] {
            for (i, form) in forms.iter().enumerate() {
                if i != 0 {
                    raw.push(0x1f);
                }
                raw.extend(form.as_deref().unwrap_or_default().bytes());
            }
        } else {
            raw.extend(forms[5].as_ref().unwrap().bytes());
        }
        raw.push(0);
    }
    // Store key names compressed too. Imported catalogs look them up by name.
    for k in keys.keys() {
        raw.extend(k.bytes());
        raw.push(0);
    }
    fs::write(out_dir.join("i18n.bin"), deflate::deflate(&raw, deflate::Effort::BEST)).expect("write i18n.bin");
    let mut w = String::new();
    writeln!(w, "// @generated by build.rs from assets/lang/*.txt; do not edit.").unwrap();
    writeln!(w, "/// The other languages of assets/lang/: (tag, name in itself, right to left).").unwrap();
    writeln!(w, "pub static AVAILABLE: [(&str, &str, bool); {}] = {others:?};", others.len()).unwrap();
    writeln!(w, "pub const N: usize = {};", names.len()).unwrap();
    writeln!(w, "/// The English keys, sorted (byte order).").unwrap();
    writeln!(w, "pub const KEYS: [&str; N] = {names:?};").unwrap();
    writeln!(w, "/// Each key's `{{placeholders}}` (compile-time checks only).").unwrap();
    let ph: Vec<String> = ph.iter().map(|p| format!("&{p:?}")).collect();
    writeln!(w, "pub const PH: [&[&str]; N] = [{}];", ph.join(", ")).unwrap();
    let pl: Vec<bool> = keys.keys().map(|k| plural[k]).collect();
    writeln!(w, "/// Whether each key is a plural entry.").unwrap();
    writeln!(w, "pub const PLURAL: [bool; N] = {pl:?};").unwrap();
    writeln!(w, "pub const EN_RAW_LEN: usize = {};", raw.len()).unwrap();
    writeln!(w, "/// English, DEFLATE-compressed: each key's value in key order, NUL-terminated (plural forms joined by 0x1F).").unwrap();
    writeln!(w, r#"pub static EN_Z: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/i18n.bin"));"#).unwrap();
    fs::write(out_dir.join("i18n_table.rs"), w).expect("write i18n_table.rs");
}
