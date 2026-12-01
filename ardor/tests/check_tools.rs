//! Dispatch-level tests for the §2.13 check suite
//! (group 16): half validation (exact censuses on clean
//! fixtures, byte-identical twin runs), half adversarial
//! (the planted gap named with its coordinates, an
//! unpainted patch counted to the pixel, stray alpha of
//! both kinds, every unresolved style reference listed,
//! refusals as domain failures — never a pass, never a
//! panic).

use std::path::{Path, PathBuf};

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use image::{Rgba, RgbaImage};
use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-check-{name}-{}", std::process::id()));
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

/// A paint layer for the ring fixture: interior fully
/// painted, optionally with a 2x2 unpainted patch at
/// (10..12, 10..12).
fn paint_png(dir: &Path, name: &str, patch: bool) -> String {
    let mut img = RgbaImage::from_pixel(24, 24, Rgba([0, 0, 0, 0]));
    for y in 3..21u32 {
        for x in 3..21u32 {
            if patch && (10..12).contains(&x) && (10..12).contains(&y) {
                continue;
            }
            img.put_pixel(x, y, Rgba([200, 30, 30, 255]));
        }
    }
    let path = dir.join(name);
    img.save(&path).unwrap();
    path.to_string_lossy().into_owned()
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

// ---------- validation ----------

#[test]
fn closed_region_passes_in_both_modes_and_twins_identically() {
    let dir = scratch("closed");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let args = json!({"line": line, "points": [{"x": 12, "y": 12}]});
    let first = ok(call(&mut store, "paint_check_gaps", args.clone()));
    assert_eq!(first["verdict"], "pass");
    assert_eq!(first["mode"], "points");
    assert_eq!(first["unclosed_count"], 0);
    let point = &first["points"][0];
    assert_eq!(point["status"], "enclosed");
    assert_eq!(point["size_px"], 324, "the 18x18 interior");
    assert_eq!(
        point["bbox"],
        json!({"x": 3, "y": 3, "width": 18, "height": 18})
    );
    assert_eq!(point["escape_point_count"], 0);
    // Twin run: byte-identical verdict document.
    let second = ok(call(&mut store, "paint_check_gaps", args));
    assert_eq!(first, second);

    let survey = ok(call(&mut store, "paint_check_gaps", json!({"line": line})));
    assert_eq!(survey["verdict"], "pass");
    assert_eq!(survey["region_count"], 2);
    assert_eq!(survey["unclosed_count"], 1, "the exterior alone");
    assert_eq!(survey["pinched_unclosed_count"], 0);
}

#[test]
fn fully_painted_document_passes_the_unpainted_check() {
    let dir = scratch("painted");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let paint = paint_png(&dir, "paint.png", false);
    let result = ok(call(
        &mut store,
        "paint_check_unpainted",
        json!({"line": line, "paint": paint}),
    ));
    assert_eq!(result["verdict"], "pass");
    assert_eq!(result["enclosed_region_count"], 1);
    assert_eq!(result["unpainted_px"], 0);
    assert_eq!(result["regions"], json!([]));
}

#[test]
fn clean_alpha_passes() {
    let dir = scratch("alpha-clean");
    let mut store = store(&dir);
    let paint = paint_png(&dir, "paint.png", false);
    let result = ok(call(
        &mut store,
        "paint_check_alpha",
        json!({"image": paint}),
    ));
    assert_eq!(result["verdict"], "pass");
    assert_eq!(result["partial_alpha_count"], 0);
    assert_eq!(result["dirty_transparent_count"], 0);
}

#[test]
fn clean_level_passes_with_exact_reference_counts() {
    let dir = scratch("level-clean");
    let mut store = store(&dir);
    let level = write(
        &dir,
        "level.json",
        r#"{
            "format": "lumen-vector-level/1",
            "name": "clean",
            "canvas": {"width": 64, "height": 64},
            "palette": [
                {"id": "ink", "color": [0.0, 0.0, 0.0, 1.0]},
                {"id": "paper", "color": [1.0, 1.0, 1.0, 1.0]}
            ],
            "strokes": [
                {"style": "ink", "kind": "stroke", "closed": false,
                 "points": [[1.0, 1.0], [9.0, 9.0]], "controls": []},
                {"style": "ink", "kind": "stroke", "closed": false,
                 "points": [[2.0, 2.0], [8.0, 8.0]], "controls": []},
                {"style": "paper", "kind": "fill", "closed": true,
                 "points": [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]], "controls": []}
            ]
        }"#,
    );
    let result = ok(call(
        &mut store,
        "vector_check_styles",
        json!({"level": level}),
    ));
    assert_eq!(result["verdict"], "pass");
    assert_eq!(result["styles_defined"], 2);
    assert_eq!(result["strokes"], 3);
    assert_eq!(
        result["reference_counts"],
        json!([
            {"style": "ink", "references": 2},
            {"style": "paper", "references": 1}
        ])
    );
    assert_eq!(result["unresolved"], json!([]));
}

// ---------- adversarial ----------

#[test]
fn planted_gap_fails_and_the_census_names_it() {
    let dir = scratch("gap");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", true);
    let seeded = ok(call(
        &mut store,
        "paint_check_gaps",
        json!({"line": line, "points": [{"x": 12, "y": 12}]}),
    ));
    assert_eq!(seeded["verdict"], "fail");
    let point = &seeded["points"][0];
    assert_eq!(point["status"], "unclosed");
    assert_eq!(
        point["gap_points"],
        json!([[21, 12]]),
        "the planted gap, named"
    );
    assert!(
        point["escape_point_count"].as_u64().unwrap() > 0,
        "the leak reaches the edge"
    );

    let survey = ok(call(&mut store, "paint_check_gaps", json!({"line": line})));
    assert_eq!(survey["verdict"], "fail");
    assert_eq!(survey["region_count"], 1, "the leak merges the regions");
    assert_eq!(survey["pinched_unclosed_count"], 1);
    assert_eq!(survey["regions"][0]["gap_points"], json!([[21, 12]]));
}

#[test]
fn seed_on_line_and_seed_outside_fail() {
    let dir = scratch("seeds");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let result = ok(call(
        &mut store,
        "paint_check_gaps",
        json!({"line": line, "points": [{"x": 2, "y": 2}, {"x": 30, "y": 30}]}),
    ));
    assert_eq!(result["verdict"], "fail");
    assert_eq!(result["points"][0]["status"], "seed_on_line");
    assert_eq!(result["points"][1]["status"], "seed_outside");
    assert_eq!(result["unclosed_count"], 2);
}

#[test]
fn unpainted_patch_fails_with_the_exact_pixels() {
    let dir = scratch("unpainted");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let paint = paint_png(&dir, "paint.png", true);
    let result = ok(call(
        &mut store,
        "paint_check_unpainted",
        json!({"line": line, "paint": paint}),
    ));
    assert_eq!(result["verdict"], "fail");
    assert_eq!(result["unpainted_px"], 4);
    let region = &result["regions"][0];
    assert_eq!(region["unpainted_px"], 4);
    assert_eq!(
        region["points"],
        json!([[10, 10], [11, 10], [10, 11], [11, 11]])
    );
}

#[test]
fn stray_alpha_of_both_kinds_is_censused() {
    let dir = scratch("alpha-stray");
    let mut store = store(&dir);
    let mut img = RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 255]));
    img.put_pixel(5, 5, Rgba([10, 20, 30, 200])); // partial alpha
    img.put_pixel(7, 7, Rgba([9, 9, 9, 0])); // dirty transparency
    let path = dir.join("stray.png");
    img.save(&path).unwrap();
    let result = ok(call(
        &mut store,
        "paint_check_alpha",
        json!({"image": path.to_string_lossy()}),
    ));
    assert_eq!(result["verdict"], "fail");
    assert_eq!(result["partial_alpha_count"], 1);
    assert_eq!(result["partial_alpha_points"], json!([[5, 5]]));
    assert_eq!(result["dirty_transparent_count"], 1);
    assert_eq!(result["dirty_transparent_points"], json!([[7, 7]]));
}

#[test]
fn every_unresolved_style_reference_is_listed() {
    let dir = scratch("level-unresolved");
    let mut store = store(&dir);
    let level = write(
        &dir,
        "level.json",
        r#"{
            "format": "lumen-vector-level/1",
            "canvas": {"width": 64, "height": 64},
            "palette": [
                {"id": "ink", "color": [0.0, 0.0, 0.0, 1.0]}
            ],
            "strokes": [
                {"style": "ink", "kind": "stroke", "closed": false,
                 "points": [[1.0, 1.0], [9.0, 9.0]], "controls": []},
                {"style": "ghost", "kind": "stroke", "closed": false,
                 "points": [[2.0, 2.0], [8.0, 8.0]], "controls": []},
                {"style": "ink", "kind": "fill", "closed": true,
                 "points": [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]], "controls": []},
                {"style": "phantom", "kind": "stroke", "closed": false,
                 "points": [[3.0, 3.0], [7.0, 7.0]], "controls": []}
            ]
        }"#,
    );
    let result = ok(call(
        &mut store,
        "vector_check_styles",
        json!({"level": level}),
    ));
    assert_eq!(result["verdict"], "fail");
    assert_eq!(result["unresolved_count"], 2);
    assert_eq!(
        result["unresolved"],
        json!([
            {"stroke": 1, "style": "ghost"},
            {"stroke": 3, "style": "phantom"}
        ]),
        "both unresolved references, with stroke indices — the LVL-201 rule as a census"
    );
}

#[test]
fn duplicate_style_ids_fail() {
    let dir = scratch("level-duplicate");
    let mut store = store(&dir);
    let level = write(
        &dir,
        "level.json",
        r#"{
            "format": "lumen-vector-level/1",
            "canvas": {"width": 64, "height": 64},
            "palette": [
                {"id": "ink", "color": [0.0, 0.0, 0.0, 1.0]},
                {"id": "ink", "color": [1.0, 0.0, 0.0, 1.0]}
            ],
            "strokes": []
        }"#,
    );
    let result = ok(call(
        &mut store,
        "vector_check_styles",
        json!({"level": level}),
    ));
    assert_eq!(result["verdict"], "fail");
    assert_eq!(
        result["duplicate_style_ids"],
        json!([{"id": "ink", "definitions": 2}])
    );
}

#[test]
fn unreadable_artefacts_are_refused_never_passed() {
    let dir = scratch("refusals");
    let mut store = store(&dir);
    // Missing line image: the check cannot run.
    let missing = dir.join("nope.png").to_string_lossy().into_owned();
    let err = call(&mut store, "paint_check_gaps", json!({"line": missing}))
        .expect_err("a missing artefact must not pass");
    assert!(!err.is_params);
    assert_eq!(err.code, "check_refused");
    // Malformed level text.
    let bad = write(&dir, "bad.json", "this is not json");
    let err = call(&mut store, "vector_check_styles", json!({"level": bad}))
        .expect_err("a malformed level must not pass");
    assert_eq!(err.code, "check_refused");
    // A different format stamp is not a vector level.
    let wrong = write(
        &dir,
        "wrong.json",
        r#"{"format": "lumen-composite/1", "palette": [], "strokes": []}"#,
    );
    let err = call(&mut store, "vector_check_styles", json!({"level": wrong}))
        .expect_err("a foreign document must not pass");
    assert_eq!(err.code, "check_refused");
    // Dimension mismatch between line and paint.
    let line = line_png(&dir, "line.png", false);
    let small = dir.join("small.png");
    RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 255]))
        .save(&small)
        .unwrap();
    let err = call(
        &mut store,
        "paint_check_unpainted",
        json!({"line": line, "paint": small.to_string_lossy()}),
    )
    .expect_err("mismatched layers must not pass");
    assert_eq!(err.code, "check_refused");
}

#[test]
fn unknown_arguments_are_params_errors() {
    let dir = scratch("params");
    let mut store = store(&dir);
    let line = line_png(&dir, "line.png", false);
    let err = call(
        &mut store,
        "paint_check_gaps",
        json!({"line": line, "bogus": 1}),
    )
    .expect_err("an unknown argument must be refused");
    assert!(err.is_params);
    let err = call(
        &mut store,
        "paint_check_gaps",
        json!({"line": line, "barrier_max_luminance": 300}),
    )
    .expect_err("an out-of-range barrier must be refused");
    assert!(err.is_params);
}
