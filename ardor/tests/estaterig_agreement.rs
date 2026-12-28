//! Agreement tests (group 30): ardor's estate-rig/1 rig
//! authoring against ITEM7-SPEC (VTuber grill item 7, iki
//! fold-in) — the six tools over the in-tree ardor-rig crate.
//!
//! The specimen is a PLANTED synthetic layer set with known
//! geometry, written as PNG files in a temp directory (the
//! tools read layers by path): canvas 200x200; face plate
//! x 40..160, y 30..170; eye_L x 105..135, y 75..95; eye_R
//! x 65..95, y 75..95; irises 10x10 centred in the eyes; mouth
//! x 88..112, y 125..140 with a dark interior x 94..106,
//! y 130..136; hair_front band; body below.
//!
//! Half validation (measure -> auto-rig -> validate ->
//! describe -> render poses -> probe, determinism through the
//! surface), half adversarial (refusals by name, no panic).

use ardor::estaterig::{
    estate_rig_auto_from_layers, estate_rig_describe, estate_rig_measure_layers,
    estate_rig_probe, estate_rig_render_poses, estate_rig_validate,
};
use ardor::pngcodec::{PngRgba, encode_png_rgba};
use ardor::store::Store;
use ardor::tools::dispatch;
use serde_json::{Value, json};
use std::path::PathBuf;

fn ok(r: Result<Value, ardor::tools::ToolFailure>) -> Value {
    r.unwrap_or_else(|e| panic!("expected Ok, got {}: {}", e.code, e.message))
}

fn code(r: &Result<Value, ardor::tools::ToolFailure>) -> String {
    match r {
        Ok(_) => panic!("expected a refusal, got Ok"),
        Err(e) => e.code.clone(),
    }
}

fn fill(img: &mut PngRgba, x0: u32, y0: u32, x1: u32, y1: u32, rgba: [u8; 4]) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = ((y * img.width + x) * 4) as usize;
            img.rgba[i..i + 4].copy_from_slice(&rgba);
        }
    }
}

fn blank() -> PngRgba {
    PngRgba {
        width: 200,
        height: 200,
        rgba: vec![0; 200 * 200 * 4],
    }
}

/// Write the planted specimen layers; return (dir, layers arg).
fn specimen() -> (PathBuf, Value) {
    let dir = std::env::temp_dir().join(format!("ardor-estaterig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut face = blank();
    fill(&mut face, 40, 30, 160, 170, [240, 210, 180, 255]);
    let mut eye_l = blank();
    fill(&mut eye_l, 105, 75, 135, 95, [255, 255, 255, 255]);
    let mut eye_r = blank();
    fill(&mut eye_r, 65, 75, 95, 95, [255, 255, 255, 255]);
    let mut iris_l = blank();
    fill(&mut iris_l, 115, 80, 125, 90, [40, 80, 200, 255]);
    let mut iris_r = blank();
    fill(&mut iris_r, 75, 80, 85, 90, [40, 80, 200, 255]);
    let mut mouth = blank();
    fill(&mut mouth, 88, 125, 112, 140, [200, 90, 90, 255]);
    fill(&mut mouth, 94, 130, 106, 136, [30, 10, 10, 255]);
    let mut hair = blank();
    fill(&mut hair, 40, 20, 160, 45, [90, 60, 140, 255]);
    let mut body = blank();
    fill(&mut body, 60, 165, 140, 199, [70, 110, 180, 255]);
    let layers = [
        ("face", face),
        ("eye_L", eye_l),
        ("eye_R", eye_r),
        ("iris_L", iris_l),
        ("iris_R", iris_r),
        ("mouth", mouth),
        ("hair_front", hair),
        ("body", body),
    ];
    let mut entries = Vec::new();
    for (role, img) in layers {
        let path = dir.join(format!("{role}.png"));
        std::fs::write(&path, encode_png_rgba(img.width, img.height, &img.rgba)).unwrap();
        entries.push(json!({"role": role, "path": path.to_string_lossy()}));
    }
    (dir, json!(entries))
}

fn rigged_model() -> Value {
    let (_dir, layers) = specimen();
    let out = ok(estate_rig_auto_from_layers(
        &json!({"layers": layers, "name": "specimen"}),
    ));
    out["model"].clone()
}

// ---------- validation half ----------

#[test]
fn measure_reports_the_planted_geometry() {
    let (_dir, layers) = specimen();
    let report = ok(estate_rig_measure_layers(&json!({"layers": layers})));
    assert_eq!(report["width"], 200);
    let face = report["layers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "face")
        .unwrap();
    assert_eq!(face["bbox"]["width"], 121);
    assert_eq!(face["bbox"]["height"], 141);
    assert_eq!(report["head"]["half_width_at_eye_row"], 60.5);
    assert_eq!(report["mouth"]["dark_run_width"], 13);
    assert_eq!(report["mouth"]["dark_run_height"], 7);
}

#[test]
fn auto_rig_validates_describes_and_is_deterministic() {
    let (_dir, layers) = specimen();
    let args = json!({"layers": layers, "name": "specimen"});
    let a = ok(estate_rig_auto_from_layers(&args));
    let b = ok(estate_rig_auto_from_layers(&args));
    assert_eq!(a["model_sha256"], b["model_sha256"], "double-run determinism");
    assert_eq!(a["summary"]["expressions"], 11);
    assert_eq!(a["summary"]["motion_groups"], 10);
    assert_eq!(a["summary"]["loop_groups"], 3);

    let v = ok(estate_rig_validate(&json!({"model": a["model"]})));
    assert_eq!(v["valid"], true);
    assert_eq!(v["format"], "estate-rig/1");

    let d = ok(estate_rig_describe(&json!({"model": a["model"]})));
    let face = d["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "face")
        .unwrap();
    assert_eq!(face["rest_box"]["width"], 121.0);
    let iris = d["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "iris_L")
        .unwrap();
    assert_eq!(iris["clip_masks"], json!(["eye_L"]));
    assert_eq!(d["generator"]["tool"], a["model"]["generator"]["tool"]);
}

#[test]
fn render_poses_differ_where_they_must_and_probe_reports() {
    let model = rigged_model();
    let out = ok(estate_rig_render_poses(&json!({
        "model": model,
        "poses": [
            {"name": "rest"},
            {"name": "blink", "parameters": {"ParamEyeLOpen": 0.0, "ParamEyeROpen": 0.0}},
            {"name": "open", "parameters": {"ParamMouthOpenY": 1.0}},
            {"name": "turn", "parameters": {"ParamAngleX": 30.0}},
            {"name": "smile", "expression": "smile"},
        ],
    })));
    let frames = out["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 5);
    let hashes: Vec<&str> = frames.iter().map(|f| f["png_sha256"].as_str().unwrap()).collect();
    for i in 1..hashes.len() {
        assert_ne!(hashes[0], hashes[i], "pose {} must differ from rest", frames[i]["name"]);
    }
    assert!(frames[0]["drawn_pixels"].as_u64().unwrap() > 10_000);
    // Re-render: byte-stable hashes.
    let again = ok(estate_rig_render_poses(&json!({
        "model": rigged_model(),
        "poses": [{"name": "rest"}],
    })));
    assert_eq!(again["frames"][0]["png_sha256"], hashes[0]);

    let probe = ok(estate_rig_probe(&json!({"model": rigged_model()})));
    assert_eq!(probe["rest_draws"], true);
    assert!(probe["poses_rendered"].as_u64().unwrap() > 20);
}

#[test]
fn dispatch_routes_the_group() {
    let dir = std::env::temp_dir().join(format!("ardor-estaterig-store-{}", std::process::id()));
    let mut store = Store::open(&dir).expect("store opens");
    let (_dir, layers) = specimen();
    let out = dispatch(
        &mut store,
        "estate_rig_measure_layers",
        &json!({"layers": layers}),
    );
    assert!(out.is_ok(), "{:?}", out.err().map(|e| e.message));
    let bad = dispatch(&mut store, "estate_rig_validate", &json!({"bogus": 1}));
    assert!(bad.is_err(), "contract gate refuses unknown keys");
}

// ---------- adversarial half ----------

#[test]
fn adversarial_calls_refuse_by_name() {
    // Corrupt PNG bytes behind a layer path.
    let dir = std::env::temp_dir().join(format!("ardor-estaterig-bad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("face.png");
    std::fs::write(&bad, b"this is not a png").unwrap();
    let r = estate_rig_measure_layers(&json!({
        "layers": [{"role": "face", "path": bad.to_string_lossy()}],
    }));
    assert_eq!(code(&r), "rig_layer_unreadable");

    // Missing required role.
    let (_dir, layers) = specimen();
    let mut entries = layers.as_array().unwrap().clone();
    entries.retain(|e| e["role"] != "face");
    let r = estate_rig_auto_from_layers(&json!({"layers": entries}));
    assert_eq!(code(&r), "rig_invalid");
    assert!(r.unwrap_err().message.contains("missing required role 'face'"));

    // Empty layer set.
    let r = estate_rig_measure_layers(&json!({"layers": []}));
    assert_eq!(code(&r), "rig_invalid");

    // Malformed model + wrong format marker.
    let r = estate_rig_validate(&json!({"model": {"format": "iki/1"}}));
    assert_eq!(code(&r), "rig_invalid");
    let r = estate_rig_validate(&json!({"model": {"format": "estate-rig/1", "version": 1}}));
    assert_eq!(code(&r), "rig_invalid");

    // Pose naming an undeclared parameter / out-of-range value.
    let model = rigged_model();
    let r = estate_rig_render_poses(&json!({
        "model": model,
        "poses": [{"name": "x", "parameters": {"ParamNope": 0.5}}],
    }));
    assert_eq!(code(&r), "rig_pose_invalid");
    let r = estate_rig_render_poses(&json!({
        "model": model,
        "poses": [{"name": "x", "parameters": {"ParamAngleX": 99.0}}],
    }));
    assert_eq!(code(&r), "rig_pose_invalid");
    let r = estate_rig_render_poses(&json!({
        "model": model,
        "poses": [{"name": "x", "expression": "nope"}],
    }));
    assert_eq!(code(&r), "rig_pose_invalid");
}
