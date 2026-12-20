//! The sprite-motion panel tools, exercised through ardor's
//! real dispatch (contract gate included). Expectations are
//! hand-derived from the core's semantics: the preset table
//! (pose::examples — Run is 24 fps, 14 frames), the between
//! sampler on a constant ramp (every Hermite slope equals the
//! per-frame delta, so a midpoint is exact), and the guide
//! evaluator on a two-key curve (both end slopes are zero, so
//! the midpoint is the smoothstep midpoint, exactly one half).
//! The stack-level equivalence gate — the real Run clip and
//! Ruby guide vectors against the independent Python reference —
//! runs over the live server in the lane's evidence pass; this
//! suite pins the panel wiring itself.

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-sprite-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ok(r: Result<Value, ToolFailure>) -> Value {
    match r {
        Ok(v) => v,
        Err(e) => panic!("tool failed [{}]: {}", e.code, e.message),
    }
}

fn ramp_clip() -> Value {
    json!({
        "name": "Ramp",
        "fps": 24,
        "frames": [[0.0, 0.0], [1.0, 2.0], [2.0, 4.0], [3.0, 6.0]],
    })
}

fn two_key_guide() -> Value {
    json!({
        "format": "OpenSprite/curves-1",
        "channels": {
            "2": {"keys": [[0.0, 0.0], [1.0, 1.0]], "allowance": 4}
        }
    })
}

#[test]
fn preset_dump_then_sample_round_trips_through_dispatch() {
    let mut store = Store::open(&scratch("roundtrip")).unwrap();
    let clips = ok(dispatch(
        &mut store,
        "sprite_preset_dump",
        &json!({"preset": "Run"}),
    ));
    let arr = clips.as_array().expect("clips document is an array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["name"], json!("Run"));
    // At progress 0 the sampler returns the frame itself,
    // whatever the clip's channel width (the built-in presets
    // are 23-channel; the recorded Run clip of the stack gate
    // is 24-channel and whole-frame at every progress).
    let sampled = ok(dispatch(
        &mut store,
        "sprite_clip_sample",
        &json!({"clips": clips, "frame": 3, "progress": 0.0}),
    ));
    assert_eq!(sampled["clip"], json!("Run"));
    // Compared as numbers, not serde representations: an
    // integral channel crosses the document boundary as `0`
    // on one side and `0.0` on the other.
    let pose: Vec<f64> = sampled["pose"]
        .as_array()
        .expect("pose")
        .iter()
        .map(|v| v.as_f64().expect("number"))
        .collect();
    let frame: Vec<f64> = arr[0]["frames"][3]
        .as_array()
        .expect("frame")
        .iter()
        .map(|v| v.as_f64().expect("number"))
        .collect();
    assert_eq!(pose, frame);
    // And a fractional sample is a genuine interpolation: its
    // pose has the frame's width and is not the frame itself.
    let mid = ok(dispatch(
        &mut store,
        "sprite_clip_sample",
        &json!({"clips": clips, "frame": 3, "progress": 0.5}),
    ));
    assert_eq!(
        mid["pose"].as_array().expect("pose").len(),
        arr[0]["frames"][3].as_array().expect("frame").len()
    );
    assert_ne!(mid["pose"], arr[0]["frames"][3]);
}

#[test]
fn sample_midpoint_on_a_ramp_is_exact() {
    let mut store = Store::open(&scratch("ramp")).unwrap();
    let out = ok(dispatch(
        &mut store,
        "sprite_clip_sample",
        &json!({"clips": ramp_clip(), "frame": 1, "progress": 0.5, "loop": false}),
    ));
    assert_eq!(out["pose"], json!([1.5, 3.0]));
}

#[test]
fn guide_eval_two_key_midpoint_is_one_half() {
    let mut store = Store::open(&scratch("guide")).unwrap();
    let out = ok(dispatch(
        &mut store,
        "sprite_guide_eval",
        &json!({"guide": two_key_guide(), "channel": 2, "t": 0.5}),
    ));
    assert_eq!(out["value"], json!(0.5));
}

#[test]
fn inspect_summarizes_the_document() {
    let mut store = Store::open(&scratch("inspect")).unwrap();
    let out = ok(dispatch(
        &mut store,
        "sprite_clip_inspect",
        &json!({"clips": [ramp_clip()]}),
    ));
    assert_eq!(out["count"], json!(1));
    assert_eq!(out["clips"][0]["frames"], json!(4));
    assert_eq!(out["clips"][0]["channels"], json!(2));
}

#[test]
fn panel_refusals_are_typed_domain_errors_not_panics() {
    let mut store = Store::open(&scratch("refusals")).unwrap();
    for (tool, args) in [
        ("sprite_preset_dump", json!({"preset": "Nope"})),
        (
            "sprite_clip_sample",
            json!({"clips": ramp_clip(), "frame": 0, "progress": 1.5}),
        ),
        (
            "sprite_clip_sample",
            json!({"clips": ramp_clip(), "frame": 99, "progress": 0.0}),
        ),
        (
            "sprite_guide_eval",
            json!({"guide": two_key_guide(), "channel": 7, "t": 0.5}),
        ),
        ("sprite_clip_inspect", json!({"clips": 42})),
    ] {
        let err = dispatch(&mut store, tool, &args).unwrap_err();
        assert_eq!(err.code, "document_invalid", "{tool}: {}", err.message);
        assert!(!err.is_params, "{tool}: refusal must be a domain failure");
    }
}

#[test]
fn the_contract_gate_refuses_undeclared_argument_keys() {
    let mut store = Store::open(&scratch("gate")).unwrap();
    let err = dispatch(
        &mut store,
        "sprite_clip_sample",
        &json!({"clips": ramp_clip(), "frame": 0, "progress": 0.0, "undeclared": true}),
    )
    .unwrap_err();
    assert!(
        err.is_params,
        "contract refusal is a params failure: [{}] {}",
        err.code, err.message
    );
}
