//! Agreement tests: ardor's `scene_build_check` validator
//! against torogao's landed scene-3d/1 format of record
//! (`crates/torogao-render3d/src/scene3d.rs` on
//! `pax/scene3d-runtime-20261211` @ 86ab6ff7).
//!
//! The fixture is a byte-identical copy of torogao's
//! committed lounge fixture
//! (`crates/torogao-render3d/tests/fixtures/scene3d/lounge.scene3d.json`,
//! sha256 79b28ca5166568bd5ca3638ab1c335336cf82fb1c1dcc5500e3cf86f0775b172).
//! Every adversarial case below was ALSO run through
//! torogao's `scene3d-still` loader on primo (2026-12-11)
//! and refused there for the same reason class; the ardor
//! finding code asserted here is the class counterpart.
//! Half validation (the fixture and its held form pass),
//! half adversarial (one targeted delta per case).

use ardor::scenebuild::{runtime_export, validate};
use serde_json::{Value, json};

fn lounge() -> Value {
    serde_json::from_str(include_str!("fixtures/lounge.scene3d.json")).expect("fixture parses")
}

fn node_mut<'a>(doc: &'a mut Value, id: &str) -> &'a mut Value {
    doc["nodes"]
        .as_array_mut()
        .expect("nodes array")
        .iter_mut()
        .find(|n| n["id"] == id)
        .unwrap_or_else(|| panic!("node {id} in fixture"))
}

fn remove(doc: &mut Value, id: &str, field: &str) {
    node_mut(doc, id)
        .as_object_mut()
        .expect("node object")
        .remove(field);
}

fn codes(doc: &Value) -> Vec<String> {
    validate(doc)
        .into_iter()
        .filter_map(|f| f["code"].as_str().map(str::to_string))
        .collect()
}

fn refused(name: &str, doc: Value, code: &str) {
    let codes = codes(&doc);
    assert!(
        codes.iter().any(|c| c == code),
        "{name}: expected finding {code}, got {codes:?}"
    );
}

// ---------- validation half ----------

#[test]
fn torogao_lounge_fixture_validates_clean() {
    let doc = lounge();
    let findings = validate(&doc);
    assert!(findings.is_empty(), "lounge findings: {findings:?}");
}

#[test]
fn held_lounge_document_validates_and_exports_clean() {
    // A held document carries ardor bookkeeping (id, jobs);
    // it must still validate, and its runtime export must be
    // exactly the torogao document again.
    let mut held = lounge();
    held["id"] = json!("lounge");
    held["jobs"] = json!([]);
    assert!(validate(&held).is_empty(), "{:?}", validate(&held));
    assert_eq!(runtime_export(&held), lounge());
}

// ---------- adversarial half ----------

#[test]
fn rig_bounds_refuse() {
    let mut d = lounge();
    d["nodes"].as_array_mut().unwrap().push(json!({
        "id": "prima2", "kind": "character", "glb": "x.glb",
        "pose": {"kind": "rest"}}));
    refused("second_character", d, "second_character");

    let mut d = lounge();
    d["nodes"] = json!(
        d["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["id"] != "sun")
            .cloned()
            .collect::<Vec<_>>()
    );
    refused("no_sun", d, "missing_sun");

    let mut d = lounge();
    let mut sun2 = node_mut(&mut d.clone(), "sun").clone();
    sun2["id"] = json!("sun2");
    d["nodes"].as_array_mut().unwrap().push(sun2);
    refused("duplicate_sun", d, "duplicate_sun");

    let mut d = lounge();
    node_mut(&mut d, "sun")["role"] = json!("fill");
    refused("duplicate_fill", d, "duplicate_fill");

    let mut d = lounge();
    for i in 0..15 {
        d["nodes"].as_array_mut().unwrap().push(json!({
            "id": format!("extra{i}"), "kind": "light",
            "light_type": "point", "position": [0.0, 2.0, 0.0],
            "energy": 1.0, "range": 3.0}));
    }
    refused("seventeen_locals", d, "too_many_local_lights");

    let mut d = lounge();
    d["lighting_group"] = json!("ghost");
    refused("unknown_lighting_group", d, "unknown_lighting_group");

    let mut d = lounge();
    d["nodes"] = json!([]);
    refused("empty_nodes", d, "empty_scene");

    let mut d = lounge();
    d["nodes"] = json!(
        d["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["kind"] != "piece" && n["kind"] != "character")
            .cloned()
            .collect::<Vec<_>>()
    );
    refused("stages_nothing", d, "stages_nothing");
}

#[test]
fn piece_and_character_violations_refuse() {
    let mut d = lounge();
    remove(&mut d, "floor", "shape");
    refused("piece_no_shape_no_glb", d, "missing_asset");

    let mut d = lounge();
    node_mut(&mut d, "floor")["glb"] = json!("x.glb");
    refused("piece_both_shape_glb", d, "bad_kind_block");

    let mut d = lounge();
    node_mut(&mut d, "floor")["shape"] = json!("prism");
    refused("piece_unknown_shape", d, "unknown_shape");

    let mut d = lounge();
    remove(&mut d, "floor", "material");
    refused("piece_no_material", d, "missing_asset");

    let mut d = lounge();
    node_mut(&mut d, "floor")["material"]["albedo"] = json!([2.0, 0.0, 0.0]);
    refused("material_albedo_over", d, "material_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "floor")["toon"]["material_id"] = json!(1);
    refused("toon_character_only_id", d, "toon_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "floor")["tube_ratio"] = json!(0.2);
    refused("tube_ratio_on_box", d, "bad_kind_block");

    let mut d = lounge();
    remove(&mut d, "prima", "glb");
    refused("character_no_glb", d, "missing_asset");

    let mut d = lounge();
    node_mut(&mut d, "prima")["pose"]["kind"] = json!("dance");
    refused("character_bad_pose", d, "bad_kind_block");

    let mut d = lounge();
    node_mut(&mut d, "prima")["pose"]["clip"] = json!("x.clip");
    refused("character_rest_with_clip", d, "bad_kind_block");

    let mut d = lounge();
    node_mut(&mut d, "floor")["scale"] = json!([2.6, 0.0, 2.3]);
    refused("scale_zero", d, "transform_out_of_range");
}

#[test]
fn light_violations_refuse() {
    let mut d = lounge();
    remove(&mut d, "sun", "role");
    refused("directional_no_role", d, "light_kind_unknown");

    let mut d = lounge();
    remove(&mut d, "sun", "to_light");
    refused("directional_no_to_light", d, "bad_kind_block");

    let mut d = lounge();
    d["nodes"].as_array_mut().unwrap().push(json!({
        "id": "amb", "kind": "light", "light_type": "ambient", "energy": 0.5}));
    refused("runtime_ambient_light", d, "light_kind_unknown");

    let mut d = lounge();
    node_mut(&mut d, "lamp_light")["energy"] = json!(-1.0);
    refused("light_negative_energy", d, "light_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "lamp_light")["color"] = json!([17.0, 0.0, 0.0]);
    refused("light_color_over", d, "light_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "lamp_light")["group"] = json!(16);
    refused("light_group_16", d, "light_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "lamp_light")["range"] = json!(0);
    refused("point_range_zero", d, "light_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "lamp_light")["inner_deg"] = json!(10.0);
    refused("point_with_cone", d, "light_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "key_spot")["inner_deg"] = json!(30.0);
    node_mut(&mut d, "key_spot")["outer_deg"] = json!(16.0);
    refused("spot_inner_ge_outer", d, "light_out_of_range");

    let mut d = lounge();
    remove(&mut d, "key_spot", "range");
    refused("spot_no_range", d, "light_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "key_spot")["look_at"] = json!("ghost");
    refused("spot_look_at_ghost", d, "unknown_look_at");
}

#[test]
fn camera_and_document_violations_refuse() {
    let mut d = lounge();
    node_mut(&mut d, "main")["target"] = json!([0.0, 1.6, 4.4]);
    refused("camera_eye_eq_target", d, "camera_degenerate");

    let mut d = lounge();
    remove(&mut d, "main", "target");
    refused("camera_eye_only", d, "camera_out_of_range");

    let mut d = lounge();
    node_mut(&mut d, "main")["up"] = json!([0.1, -0.6, -5.0]);
    refused("camera_up_parallel", d, "camera_degenerate");

    let mut d = lounge();
    d["active_camera"] = json!("ghost");
    refused("active_camera_ghost", d, "missing_active_camera");

    let mut d = lounge();
    node_mut(&mut d, "fill")["id"] = json!("sun");
    refused("duplicate_id", d, "duplicate_id");

    let mut d = lounge();
    d["render"]["width"] = json!(0);
    refused("render_width_zero", d, "render_out_of_range");

    let mut d = lounge();
    d["warm_cool"] = json!(1.5);
    refused("warm_cool_over", d, "bad_document");

    let mut d = lounge();
    d["world"] = json!([2.0, 0.04, 0.038]);
    refused("world_component_over", d, "bad_document");

    let mut d = lounge();
    d["bogus"] = json!(1);
    refused("unknown_top_field", d, "unknown_field");

    let mut d = lounge();
    node_mut(&mut d, "floor")["bogus"] = json!(1);
    refused("unknown_node_field", d, "unknown_field");
}
