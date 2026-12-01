//! Dispatch-level tests for the §2.4 `paint_fill` tool:
//! half validation (exact census on a closed fixture,
//! palette resolution, byte-identical twin runs), half
//! adversarial (the planted gap the census must name, an
//! unresolved style, a seed on the line, params abuse —
//! census facts or params errors, never panics, never a
//! silent leak).

use std::path::{Path, PathBuf};

use ardor::pngcodec::decode_png_rgba;
use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use image::{Rgba, RgbaImage};
use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-fill-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn store(dir: &Path) -> Store {
    Store::open(dir).unwrap()
}

fn call(store: &mut Store, tool: &str, args: Value) -> Result<Value, ToolFailure> {
    dispatch(store, tool, &args)
}

/// ToolFailure has no Debug impl; unwrap by hand (the
/// colour_tools pattern).
fn ok(r: Result<Value, ToolFailure>) -> Value {
    match r {
        Ok(v) => v,
        Err(e) => panic!("tool failed [{}]: {}", e.code, e.message),
    }
}

/// 24x24 line art: a 1-px black wall ring at inset 2
/// (interior 18x18 = 324 px), optionally with the
/// planted gap at (21, 12).
fn line_png(dir: &Path, name: &str, gap: bool) -> String {
    let mut img = RgbaImage::from_pixel(24, 24, Rgba([0, 0, 0, 0]));
    let ink = Rgba([0, 0, 0, 255]);
    for x in 2..=21u32 {
        img.put_pixel(x, 2, ink);
        img.put_pixel(x, 21, ink);
    }
    for y in 3..=20u32 {
        img.put_pixel(2, y, ink);
        if !(gap && y == 12) {
            img.put_pixel(21, y, ink);
        }
    }
    let path = dir.join(name);
    img.save(&path).unwrap();
    path.to_string_lossy().into_owned()
}

fn pixel(png: &ardor::pngcodec::PngRgba, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * png.width + x) * 4) as usize;
    [
        png.rgba[i],
        png.rgba[i + 1],
        png.rgba[i + 2],
        png.rgba[i + 3],
    ]
}

// ---------- validation ----------

#[test]
fn closed_region_fills_with_an_exact_census() {
    let dir = scratch("closed");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let out = dir.join("out.png").to_string_lossy().into_owned();
    let result = ok(call(
        &mut store,
        "paint_fill",
        json!({
            "line": line,
            "out": out,
            "points": [{"x": 12, "y": 12, "color": [200, 30, 30]}],
        }),
    ));
    assert_eq!(result["filled_count"], 1);
    assert_eq!(result["unclosed_count"], 0);
    let fill = &result["fills"][0];
    assert_eq!(fill["status"], "filled");
    assert_eq!(fill["filled_px"], 324, "the 18x18 interior");
    assert_eq!(
        fill["bbox"],
        json!({"x": 3, "y": 3, "width": 18, "height": 18})
    );
    assert_eq!(fill["gap_points"], json!([]));
    assert_eq!(fill["escape_point_count"], 0);
    let png = decode_png_rgba(&std::fs::read(dir.join("out.png")).unwrap()).unwrap();
    assert_eq!(pixel(&png, 12, 12), [200, 30, 30, 255], "the fill landed");
    assert_eq!(pixel(&png, 2, 2), [0, 0, 0, 255], "the line stands");
    assert_eq!(pixel(&png, 0, 0), [0, 0, 0, 0], "outside untouched");
}

#[test]
fn twin_runs_are_byte_identical() {
    let dir = scratch("twin");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let mut run = |name: &str| {
        let out = dir.join(name).to_string_lossy().into_owned();
        ok(call(
            &mut store,
            "paint_fill",
            json!({
                "line": line,
                "out": out,
                "points": [{"x": 12, "y": 12, "color": [10, 20, 30, 200]}],
            }),
        ))
    };
    let a = run("a.png");
    let b = run("b.png");
    assert_eq!(a["out_sha256"], b["out_sha256"]);
    assert_eq!(
        std::fs::read(dir.join("a.png")).unwrap(),
        std::fs::read(dir.join("b.png")).unwrap(),
        "same inputs, same bytes"
    );
}

#[test]
fn palette_styles_resolve_and_unresolved_styles_are_census_facts() {
    let dir = scratch("styles");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let out = dir.join("out.png").to_string_lossy().into_owned();
    let result = ok(call(
        &mut store,
        "paint_fill",
        json!({
            "line": line,
            "out": out,
            "palette": {"skin": [240, 200, 180]},
            "points": [
                {"x": 12, "y": 12, "style": "skin"},
                {"x": 5, "y": 5, "style": "hair"},
            ],
        }),
    ));
    assert_eq!(result["fills"][0]["status"], "filled");
    assert_eq!(result["fills"][0]["color"], json!([240, 200, 180, 255]));
    assert_eq!(result["fills"][1]["status"], "unresolved_style");
    assert_eq!(result["unresolved_count"], 1);
}

// ---------- adversarial ----------

#[test]
fn planted_gap_is_named_and_nothing_leaks() {
    let dir = scratch("gap");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", true);
    let out = dir.join("out.png").to_string_lossy().into_owned();
    let result = ok(call(
        &mut store,
        "paint_fill",
        json!({
            "line": line,
            "out": out,
            "points": [{"x": 12, "y": 12, "color": [200, 30, 30]}],
        }),
    ));
    assert_eq!(result["filled_count"], 0);
    assert_eq!(result["unclosed_count"], 1);
    let fill = &result["fills"][0];
    assert_eq!(fill["status"], "unclosed");
    assert!(
        fill["escape_point_count"].as_u64().unwrap() > 0,
        "the escape is counted: {fill}"
    );
    let gaps: Vec<(u32, u32)> = fill["gap_points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_u64().unwrap() as u32, p[1].as_u64().unwrap() as u32))
        .collect();
    assert!(
        gaps.contains(&(21, 12)),
        "the census names the planted gap at (21, 12): {gaps:?}"
    );
    let png = decode_png_rgba(&std::fs::read(dir.join("out.png")).unwrap()).unwrap();
    assert_eq!(
        pixel(&png, 12, 12),
        [0, 0, 0, 0],
        "an unclosed fill paints nothing — no silent leak"
    );
}

#[test]
fn seed_on_the_line_is_a_census_fact() {
    let dir = scratch("online");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let out = dir.join("out.png").to_string_lossy().into_owned();
    let result = ok(call(
        &mut store,
        "paint_fill",
        json!({
            "line": line,
            "out": out,
            "points": [{"x": 2, "y": 2, "color": [1, 2, 3]}],
        }),
    ));
    assert_eq!(result["fills"][0]["status"], "seed_on_line");
    assert_eq!(result["filled_count"], 0);
}

#[test]
fn params_abuse_is_refused_as_params() {
    let dir = scratch("params");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let out = dir.join("out.png").to_string_lossy().into_owned();
    // Both style and color on one point.
    let both = call(
        &mut store,
        "paint_fill",
        json!({
            "line": line, "out": out,
            "points": [{"x": 1, "y": 1, "style": "skin", "color": [1, 2, 3]}],
        }),
    );
    assert!(
        matches!(both, Err(e) if e.is_params),
        "both paints must refuse"
    );
    // Unknown top-level argument.
    let unknown = call(
        &mut store,
        "paint_fill",
        json!({
            "line": line, "out": out, "bogus": 1,
            "points": [{"x": 1, "y": 1, "color": [1, 2, 3]}],
        }),
    );
    assert!(matches!(unknown, Err(e) if e.is_params));
    // A missing line file is a domain refusal, not a panic.
    let missing = call(
        &mut store,
        "paint_fill",
        json!({
            "line": dir.join("nope.png").to_string_lossy(),
            "out": out,
            "points": [{"x": 1, "y": 1, "color": [1, 2, 3]}],
        }),
    );
    assert!(matches!(missing, Err(e) if !e.is_params && e.code == "fill_refused"));
}
