//! Gates for the ardor authoring surface: half validation
//! (inspect + edit a construction-known report/spec fixture),
//! half adversarial (refusals by name on bad targets and
//! malformed specs).

use ardor_autorig::{
    Edit, apply_edit, fallbacks, get_anchor, list_slots, list_strands, validate_spec,
};
use serde_json::json;

fn report() -> serde_json::Value {
    json!({
        "format": "torogao-autorig-report/1",
        "canvas": [240, 280],
        "classification": [
            {"source_name": "face", "slot": "face", "variant": null, "group": "head",
             "depth": 1.0, "physics": null, "fade": null, "split": false, "unknown": false},
            {"source_name": "zxqw", "slot": null, "variant": null, "group": "body",
             "depth": 1.0, "physics": null, "fade": null, "split": false, "unknown": true}
        ],
        "parts": [],
        "anchors": {
            "face_box": [60.0, 40.0, 121.0, 141.0],
            "face_centroid": [120.0, 110.0],
            "face_scale": 0.363,
            "eye_l": null, "eye_r": null,
            "mouth_box": null, "mouth_centroid": null,
            "neck_pivot": [120.0, 209.0],
            "body_pivot": [120.0, 280.0],
            "fallbacks": ["closed_line_62pct_L"]
        },
        "strands": [
            {"part": "fronthair", "root": [70.0, 30.0], "tip": [77.0, 130.0],
             "path": [[70.0, 30.0], [77.0, 130.0]], "along": [0.0, 1.0]},
            {"part": "fronthair", "root": [115.0, 30.0], "tip": [122.0, 140.0],
             "path": [[115.0, 30.0], [122.0, 140.0]], "along": [0.0, 1.0]}
        ],
        "outlines": [],
        "mesh": {"vertices_total": 100, "cap": 65000, "painted_cells_dropped": 0},
        "warnings": ["UNKNOWN_LAYER: layer 'zxqw' matches no slot"]
    })
}

fn spec() -> serde_json::Value {
    json!({
        "name": "specimen",
        "canvas": {"pixels_per_unit": 280.0, "width": 240.0, "height": 280.0},
        "textures": ["autorig_atlas.png"],
        "parts": [{"id": "PartBody", "parent": -1}, {"id": "PartHead", "parent": 0}],
        "parameters": [{"id": "ParamAngleX", "min": -30.0, "max": 30.0, "default": 0.0}],
        "drawables": [{
            "id": "ArtMesh_face", "part": 1, "texture": 0, "flags": 0,
            "uvs": [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            "indices": [0, 1, 2, 1, 3, 2],
            "masks": [],
            "keyforms": [{"positions": [0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0], "opacity": 1.0, "draw_order": 600.0},
                          {"positions": [0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0], "opacity": 1.0, "draw_order": 600.0}]
        }],
        "bindings": [{"parameter": 0, "drawable": 0, "keys": [-30.0, 30.0]}],
        "draw_order_groups": [],
        "groups": {"eye_blink": [], "lip_sync": []},
        "physics": null, "motions": [], "expressions": [], "deformers": null
    })
}

// Validation half

#[test]
fn inspect_lists_slots_anchors_strands() {
    let r = report();
    let slots = list_slots(&r).unwrap();
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0].slot.as_deref(), Some("face"));
    assert!(slots[1].unknown);
    assert_eq!(
        get_anchor(&r, "neck_pivot").unwrap(),
        &json!([120.0, 209.0])
    );
    assert_eq!(list_strands(&r).unwrap().len(), 2);
    assert_eq!(fallbacks(&r), vec!["closed_line_62pct_L".to_string()]);
}

#[test]
fn edits_apply_and_are_recorded() {
    let r = report();
    let (edited, note) = apply_edit(
        &r,
        &Edit::SetDepth {
            source_name: "face".into(),
            depth: 0.95,
        },
    )
    .unwrap();
    assert!(note.contains("face"));
    assert_eq!(edited["classification"][0]["depth"], json!(0.95));
    let (edited, _) = apply_edit(
        &edited,
        &Edit::NudgeAnchor {
            name: "neck_pivot".into(),
            dx: 2.0,
            dy: -1.0,
        },
    )
    .unwrap();
    assert_eq!(edited["anchors"]["neck_pivot"], json!([122.0, 208.0]));
    let (edited, _) = apply_edit(
        &edited,
        &Edit::DropStrand {
            part: "fronthair".into(),
            index: 0,
        },
    )
    .unwrap();
    assert_eq!(edited["strands"].as_array().unwrap().len(), 1);
    let (edited, _) = apply_edit(
        &edited,
        &Edit::SetSlot {
            source_name: "zxqw".into(),
            slot: "ribbon".into(),
        },
    )
    .unwrap();
    assert_eq!(edited["classification"][1]["slot"], json!("ribbon"));
    assert_eq!(edited["classification"][1]["unknown"], json!(false));
}

#[test]
fn valid_spec_passes() {
    validate_spec(&spec()).expect("fixture spec validates");
}

// Adversarial half

#[test]
fn adversarial_edits_refuse_by_name() {
    let r = report();
    let e = apply_edit(
        &r,
        &Edit::SetDepth {
            source_name: "nope".into(),
            depth: 1.0,
        },
    )
    .unwrap_err();
    assert!(e.starts_with("EDIT_TARGET"), "{e}");
    let e = apply_edit(
        &r,
        &Edit::DropStrand {
            part: "fronthair".into(),
            index: 9,
        },
    )
    .unwrap_err();
    assert!(e.starts_with("EDIT_STRAND"), "{e}");
    let e = apply_edit(
        &r,
        &Edit::NudgeAnchor {
            name: "mouth_centroid".into(),
            dx: 1.0,
            dy: 1.0,
        },
    )
    .unwrap_err();
    assert!(e.starts_with("EDIT_ANCHOR"), "{e}");
    let e = apply_edit(
        &r,
        &Edit::SetDepth {
            source_name: "face".into(),
            depth: f64::NAN,
        },
    )
    .unwrap_err();
    assert!(e.starts_with("EDIT_DEPTH"), "{e}");
}

#[test]
fn adversarial_malformed_specs_refuse_by_name() {
    let mut bad = spec();
    bad["drawables"][0]["indices"] = json!([0, 1, 99]);
    assert!(validate_spec(&bad).unwrap_err().starts_with("SPEC_INDICES"));
    let mut bad = spec();
    bad["drawables"][0]["keyforms"][0]["positions"] = json!([0.0, 0.0, 0.0, 0.0]);
    assert!(
        validate_spec(&bad)
            .unwrap_err()
            .starts_with("SPEC_KEYFORMS")
    );
    let mut bad = spec();
    bad["bindings"][0]["parameter"] = json!(7);
    assert!(validate_spec(&bad).unwrap_err().starts_with("SPEC_BINDING"));
    let bad = json!({"name": "x"});
    assert!(validate_spec(&bad).unwrap_err().starts_with("SPEC_SHAPE"));
}
