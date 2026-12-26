//! Group-22 cel capability (SK-0702 law): half validation
//! (the law-abiding cel scene validates clean in both
//! shapes, the cel-stage scaffold opens through the tools,
//! the export carries the spec unchanged, the §9 census
//! passes its flat-banded planted control), half
//! adversarial (every named cel finding fires, a second key
//! light is refused, the gradient planted control fails
//! with the melt named, unreadable census inputs refuse).

use std::path::PathBuf;

use ardor::cel::{band_colours, cel_blocks, census_png};
use ardor::pngcodec;
use ardor::scenebuild::{runtime_export, validate};
use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};

fn call(store: &mut Store, tool: &str, args: Value) -> Result<Value, ToolFailure> {
    dispatch(store, tool, &args)
}

fn ok(r: Result<Value, ToolFailure>) -> Value {
    match r {
        Ok(v) => v,
        Err(e) => panic!("tool failed [{}]: {}", e.code, e.message),
    }
}

fn codes(findings: &[Value]) -> Vec<String> {
    findings
        .iter()
        .filter_map(|f| f["code"].as_str().map(str::to_string))
        .collect()
}

fn law_cel() -> Value {
    json!({
        "base": [0.8, 0.3, 0.2],
        "steps": 3,
        "thresholds": [0.12, 0.30],
        "gain": 3.7,
        "ratios": {"lit": 1.0, "shadow": 0.58, "deep": 0.36},
        "subject_height_m": 1.6,
        "outline": {"width_pct": 0.6, "color": [0.05, 0.04, 0.04]},
    })
}

fn authoring_doc(cel: Value) -> Value {
    json!({
        "format": "scene-3d/1", "id": "demo", "title": "Demo",
        "active_camera": "cam",
        "nodes": [
            {"id": "hero", "kind": "piece", "parent": null,
             "piece": {"asset": "hero.glb", "cel": cel}},
            {"id": "key", "kind": "light", "parent": null,
             "light": {"light_kind": "directional", "intensity": 30.0}},
            {"id": "cam", "kind": "camera", "parent": null,
             "camera": {"fov_deg": 50.0, "near_m": 0.1, "far_m": 10.0}},
        ],
    })
}

fn runtime_doc(cel: Value) -> Value {
    json!({
        "format": "scene-3d/1", "scene_id": "test.cel",
        "active_camera": "main",
        "nodes": [
            {"id": "hero", "kind": "piece", "shape": "sphere",
             "material": {"albedo": [0.8, 0.3, 0.2], "roughness": 0.9, "cel": cel}},
            {"id": "sun", "kind": "light", "light_type": "directional",
             "role": "sun", "to_light": [-0.55, 0.62, 0.45], "energy": 2.6},
            {"id": "main", "kind": "camera",
             "eye": [0.0, 1.5, 4.0], "target": [0.0, 1.0, 0.0]},
        ],
    })
}

// ---------- validation half ----------

#[test]
fn law_cel_validates_in_both_shapes() {
    assert!(
        validate(&authoring_doc(law_cel())).is_empty(),
        "{:?}",
        validate(&authoring_doc(law_cel()))
    );
    assert!(
        validate(&runtime_doc(law_cel())).is_empty(),
        "{:?}",
        validate(&runtime_doc(law_cel()))
    );
}

#[test]
fn runtime_export_carries_the_cel_spec_unchanged() {
    for doc in [authoring_doc(law_cel()), runtime_doc(law_cel())] {
        let out = runtime_export(&doc);
        let before = cel_blocks(&doc);
        let after = cel_blocks(&out);
        assert_eq!(before, after);
        assert_eq!(
            ardor::model::canonical(&after[0].1),
            ardor::model::canonical(&json!({
                "base": [0.8, 0.3, 0.2],
                "steps": 3,
                "thresholds": [0.12, 0.30],
                "gain": 3.7,
                "ratios": {"lit": 1.0, "shadow": 0.58, "deep": 0.36},
                "subject_height_m": 1.6,
                "outline": {"width_pct": 0.6, "color": [0.05, 0.04, 0.04]},
            }))
        );
    }
}

#[test]
fn cel_stage_scaffold_opens_and_checks_clean() {
    let dir = std::env::temp_dir().join(format!("ardor-cel-tools-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    let opened = ok(call(
        &mut s,
        "scene_build_open",
        json!({"scene": "cel-demo", "scaffold": "cel-stage", "title": "Cel Demo",
                "params": {"title": "Cel Demo", "body_asset": "body.glb",
                           "head_asset": "head.glb", "hair_asset": "hair.glb"}}),
    ));
    assert_eq!(opened["created"], true);
    assert_eq!(opened["valid"], true);
    let check = ok(call(
        &mut s,
        "scene_build_check",
        json!({"scene": "cel-demo"}),
    ));
    assert_eq!(check["valid"], true, "{check}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Paint one flat band block per declared band colour of
/// every cel material in `doc`, on a white field — the
/// planted PASS control for the §9 census.
fn flat_banded_png(doc: &Value) -> Vec<u8> {
    let blocks = cel_blocks(doc);
    let (w, h) = (120u32, 60u32);
    let mut rgba = vec![255u8; (w * h * 4) as usize];
    for (mi, (_, cel)) in blocks.iter().enumerate() {
        let bands = band_colours(cel);
        for (bi, (_, rgb)) in bands.iter().enumerate() {
            let x0 = 4 + (mi * 12 + bi * 3) as u32;
            // The last band of the last material is a sliver,
            // so the top-8 share clears the 0.95 gate the way
            // a real frame's outline colour does.
            let y_end = if mi + 1 == blocks.len() && bi + 1 == bands.len() {
                12
            } else {
                54
            };
            for y in 6..y_end {
                for x in x0..x0 + 3 {
                    let i = ((y * w + x) * 4) as usize;
                    rgba[i] = rgb[0];
                    rgba[i + 1] = rgb[1];
                    rgba[i + 2] = rgb[2];
                }
            }
        }
    }
    pngcodec::encode_png_rgba(w, h, &rgba)
}

fn gradient_png() -> Vec<u8> {
    let (w, h) = (64u32, 16u32);
    let mut rgba = vec![255u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let v = (x * 4) as u8;
            rgba[i] = v;
            rgba[i + 1] = v;
            rgba[i + 2] = v;
        }
    }
    pngcodec::encode_png_rgba(w, h, &rgba)
}

#[test]
fn census_tool_passes_flat_and_names_the_melt() {
    let dir = std::env::temp_dir().join(format!("ardor-cel-census-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Store::open(&dir.join("home")).unwrap();
    ok(call(
        &mut s,
        "scene_build_open",
        json!({"scene": "cel-demo", "scaffold": "cel-stage", "title": "Cel Demo",
                "params": {"title": "Cel Demo", "body_asset": "body.glb",
                           "head_asset": "head.glb", "hair_asset": "hair.glb"}}),
    ));
    let held = s.load_scene_doc("cel-demo").unwrap();
    let flat_path: PathBuf = dir.join("flat.png");
    std::fs::write(&flat_path, flat_banded_png(&held)).unwrap();
    let out = ok(call(
        &mut s,
        "scene_cel_census",
        json!({"path": flat_path.to_str().unwrap(), "scene": "cel-demo"}),
    ));
    assert_eq!(out["verdict"], "pass", "{out}");
    assert_eq!(out["distinct_values"], 9);
    assert_eq!(out["materials"].as_array().unwrap().len(), 3);

    let grad_path: PathBuf = dir.join("gradient.png");
    std::fs::write(&grad_path, gradient_png()).unwrap();
    let out = ok(call(
        &mut s,
        "scene_cel_census",
        json!({"path": grad_path.to_str().unwrap(), "scene": "cel-demo"}),
    ));
    assert_eq!(out["verdict"], "fail", "{out}");
    let found = codes(out["findings"].as_array().unwrap());
    assert!(found.contains(&"cel_census_melt".to_string()), "{found:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn declared_expectations_census_the_filmic_frame() {
    // The fold-in measured case at the public seam: one
    // cel-stage material (body) and the band values
    // torogao's filmic pipeline delivered for it, exactly
    // as the cel record measured them. On derived
    // expectations the census finds none of them; once the
    // block declares the renderer's expected bands, the
    // same frame passes — and the declaration validates
    // clean and rides the runtime export unchanged.
    let mut cel = json!({
        "base": [0.35, 0.45, 0.85],
        "steps": 3,
        "thresholds": [0.12, 0.30],
        "gain": 3.7,
        "ratios": {"lit": 1.0, "shadow": 0.58, "deep": 0.36},
        "subject_height_m": 1.6,
        "outline": {"width_pct": 0.6, "color": [0.07, 0.09, 0.17]},
    });
    let frame = {
        let (w, h) = (60u32, 40u32);
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        let bands: [[u8; 3]; 3] = [[200, 210, 228], [179, 190, 212], [157, 170, 195]];
        for (bi, rgb) in bands.iter().enumerate() {
            for y in 4..36u32 {
                for x in (2 + bi * 18) as u32..(18 + bi * 18) as u32 {
                    let i = ((y * w + x) * 4) as usize;
                    rgba[i] = rgb[0];
                    rgba[i + 1] = rgb[1];
                    rgba[i + 2] = rgb[2];
                }
            }
        }
        pngcodec::encode_png_rgba(w, h, &rgba)
    };
    // Derived expectations: the defect — band presence
    // fails alone.
    let doc = authoring_doc(cel.clone());
    let out = census_png(&frame, Some(&doc), None).unwrap();
    assert_eq!(out["verdict"], "fail", "{out}");
    assert_eq!(out["materials"][0]["expectation"], "derived");
    assert_eq!(out["materials"][0]["bands_present"], 0);
    // Declared expectations: validates clean, exports
    // unchanged, and the same frame passes.
    cel["expected_bands"] = json!({
        "lit": [200, 210, 228], "shadow": [179, 190, 212], "deep": [157, 170, 195],
    });
    let doc = authoring_doc(cel);
    assert!(validate(&doc).is_empty(), "{:?}", validate(&doc));
    let exported = runtime_export(&doc);
    assert_eq!(cel_blocks(&exported), cel_blocks(&doc));
    let out = census_png(&frame, Some(&doc), None).unwrap();
    assert_eq!(out["verdict"], "pass", "{out}");
    assert_eq!(out["materials"][0]["expectation"], "declared");
    assert_eq!(out["materials"][0]["bands_present"], 3);
}

// ---------- adversarial half ----------

#[test]
fn every_cel_finding_fires_through_validate() {
    let mut bad = law_cel();
    bad["steps"] = json!(7);
    assert!(codes(&validate(&authoring_doc(bad))).contains(&"cel_steps_invalid".to_string()));

    let mut bad = law_cel();
    bad["thresholds"] = json!([0.30, 0.12]);
    assert!(codes(&validate(&authoring_doc(bad))).contains(&"cel_thresholds_invalid".to_string()));

    let mut bad = law_cel();
    bad["gain"] = json!(-1.0);
    assert!(codes(&validate(&authoring_doc(bad))).contains(&"cel_gain_invalid".to_string()));

    let mut bad = law_cel();
    bad["ratios"]["deep"] = json!(0.5);
    assert!(codes(&validate(&authoring_doc(bad))).contains(&"cel_ratios_off_law".to_string()));

    // SSS riding in the containing runtime material object.
    let mut doc = runtime_doc(law_cel());
    doc["nodes"][0]["material"]["sss"] = json!(0.3);
    assert!(codes(&validate(&doc)).contains(&"cel_sss_forbidden".to_string()));

    let mut bad = law_cel();
    bad["gradient"] = json!({"stops": 12});
    assert!(codes(&validate(&authoring_doc(bad))).contains(&"cel_gradient_forbidden".to_string()));

    let mut bad = law_cel();
    bad["outline"]["width_pct"] = json!(0.2);
    assert!(
        codes(&validate(&authoring_doc(bad))).contains(&"cel_outline_out_of_range".to_string())
    );
}

#[test]
fn second_key_light_in_a_cel_scene_is_a_finding() {
    // Authoring shape: a second directional joins the key.
    let mut doc = authoring_doc(law_cel());
    doc["nodes"].as_array_mut().unwrap().push(json!({
        "id": "key-2", "kind": "light", "parent": null,
        "light": {"light_kind": "directional", "intensity": 10.0}}));
    assert!(
        codes(&validate(&doc)).contains(&"cel_multiple_key_lights".to_string()),
        "{:?}",
        validate(&doc)
    );
    // Runtime shape: a fill beside the sun is a second key.
    let mut doc = runtime_doc(law_cel());
    doc["nodes"].as_array_mut().unwrap().push(json!({
        "id": "fill", "kind": "light", "light_type": "directional",
        "role": "fill", "to_light": [0.5, 0.4, -0.3], "energy": 1.0}));
    assert!(
        codes(&validate(&doc)).contains(&"cel_multiple_key_lights".to_string()),
        "{:?}",
        validate(&doc)
    );
    // The same fill in a NON-cel scene stays legal.
    let mut doc = runtime_doc(law_cel());
    doc["nodes"][0]["material"]
        .as_object_mut()
        .unwrap()
        .remove("cel");
    doc["nodes"].as_array_mut().unwrap().push(json!({
        "id": "fill", "kind": "light", "light_type": "directional",
        "role": "fill", "to_light": [0.5, 0.4, -0.3], "energy": 1.0}));
    assert!(validate(&doc).is_empty(), "{:?}", validate(&doc));
}

#[test]
fn census_refuses_unreadable_inputs() {
    let mut s = Store::open(
        &std::env::temp_dir()
            .join(format!("ardor-cel-refuse-{}", std::process::id()))
            .join("home"),
    )
    .unwrap();
    let missing = call(
        &mut s,
        "scene_cel_census",
        json!({"path": "/nonexistent/cel-frame.png"}),
    );
    assert_eq!(missing.unwrap_err().code, "scene_cel_census_refused");
    let dir = std::env::temp_dir().join(format!("ardor-cel-refuse2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let not_png = dir.join("not.png");
    std::fs::write(&not_png, b"this is not a png").unwrap();
    let bad = call(
        &mut s,
        "scene_cel_census",
        json!({"path": not_png.to_str().unwrap()}),
    );
    assert_eq!(bad.unwrap_err().code, "scene_cel_census_refused");
    // The pure census agrees: a frame with no subject fails.
    let blank = pngcodec::encode_png_rgba(8, 8, &vec![255u8; 8 * 8 * 4]);
    let out = census_png(&blank, None, None).unwrap();
    assert_eq!(out["verdict"], "fail");
    let _ = std::fs::remove_dir_all(&dir);
}
