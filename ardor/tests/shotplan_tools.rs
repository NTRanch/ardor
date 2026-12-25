//! Group 23: shot planning (the anime production workflow
//! spine). Half validation (the happy path lands through the
//! real dispatch path and approves at review round 3), half
//! adversarial (planted refusals return the named domain code:
//! malformed identity, hold-sum mismatch with its arithmetic,
//! a foreign route refused by name, a gate step without its
//! artefact, review approval before round 3 and with a NotRun
//! item). All fixture strings are invented and synthetic.

use ardor::store::Store;
use ardor::tools::dispatch;
use serde_json::{Value, json};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-shotplan-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn call(store: &mut Store, tool: &str, args: Value) -> Value {
    dispatch(store, tool, &args).unwrap_or_else(|e| panic!("{tool}: [{}] {}", e.code, e.message))
}

fn refused(store: &mut Store, tool: &str, args: Value, code: &str) -> ardor::tools::ToolFailure {
    let err = dispatch(store, tool, &args).expect_err("planted payload must be refused");
    assert_eq!(err.code, code, "{tool}: {}", err.message);
    err
}

fn identity() -> Value {
    json!([{
        "lines": ["adult, tall build", "black bob", "amber eyes", "red coat", "grey dress", "brass key on a cord"],
        "palette": ["#101418", "#C8372D", "#D9D3C3", "#7A4A21", "#2D5DA1"],
        "sheet_ref": "sheet/hero-1",
    }])
}

fn create(store: &mut Store) -> Value {
    call(
        store,
        "shotplan_create",
        json!({"production": "night-courier", "title": "Night Courier", "identity": identity()}),
    )
}

fn one_shot(route: &str, holds: Value) -> Value {
    json!([{
        "id": "shot-1", "seconds": 2, "size": "wide", "camera": "static",
        "novelty": "first", "route": route, "holds": holds,
    }])
}

fn good_shots() -> Value {
    one_shot(
        "LayeredCode",
        json!([{"drawing": 1, "from_frame": 0, "frames": 48}]),
    )
}

fn advance(store: &mut Store, step: u64) -> Value {
    let mut args = json!({"production": "night-courier", "step": step});
    if [3, 4, 5].contains(&step) {
        args["artefact_ref"] = json!(format!("artefact/step-{step}"));
        args["gate_note"] = json!("shown and approved");
    }
    call(store, "shotplan_step_advance", args)
}

fn all_pass() -> Value {
    let mut items = serde_json::Map::new();
    for item in ardor::shotplan::CHECKLIST {
        items.insert(item.to_string(), json!("Pass"));
    }
    Value::Object(items)
}

fn to_step_8(store: &mut Store) {
    create(store);
    advance(store, 1);
    advance(store, 2);
    call(
        store,
        "shotplan_shots_set",
        json!({"production": "night-courier", "shots": good_shots()}),
    );
    for step in 3..=8 {
        advance(store, step);
    }
}

#[test]
fn malformed_identity_refused_by_name() {
    let root = scratch("identity");
    let mut store = Store::open(&root).unwrap();
    // Five lines instead of six.
    let mut bad_lines = identity();
    bad_lines[0]["lines"] = json!(["a", "b", "c", "d", "e"]);
    refused(
        &mut store,
        "shotplan_create",
        json!({"production": "p1", "title": "T", "identity": bad_lines}),
        "identity_lines_invalid",
    );
    // Four palette colours instead of five.
    let mut bad_palette = identity();
    bad_palette[0]["palette"] = json!(["#101418", "#C8372D", "#D9D3C3", "#7A4A21"]);
    refused(
        &mut store,
        "shotplan_create",
        json!({"production": "p2", "title": "T", "identity": bad_palette}),
        "identity_palette_invalid",
    );
    // A palette entry that is not a #RRGGBB colour.
    let mut bad_hex = identity();
    bad_hex[0]["palette"][0] = json!("black");
    refused(
        &mut store,
        "shotplan_create",
        json!({"production": "p3", "title": "T", "identity": bad_hex}),
        "identity_palette_invalid",
    );
    // Nothing was persisted by any refusal.
    assert!(store.list_shotplans().is_empty());
}

#[test]
fn hold_sum_mismatch_refused_with_arithmetic() {
    let root = scratch("holdsum");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    // 2 s at 24 fps is 48 frames; the spans sum to 36.
    let shots = one_shot(
        "LayeredCode",
        json!([{"drawing": 1, "from_frame": 0, "frames": 36}]),
    );
    let err = refused(
        &mut store,
        "shotplan_shots_set",
        json!({"production": "night-courier", "shots": shots}),
        "hold_sum_mismatch",
    );
    assert!(
        err.message.contains("48"),
        "the refusal shows its arithmetic: {}",
        err.message
    );
    assert!(
        err.message.contains("36"),
        "the refusal shows its arithmetic: {}",
        err.message
    );
}

#[test]
fn hold_span_gap_refused() {
    let root = scratch("holdgap");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    let shots = one_shot(
        "SpecTimeline",
        json!([
            {"drawing": 1, "from_frame": 0, "frames": 24},
            {"drawing": 2, "from_frame": 30, "frames": 18},
        ]),
    );
    refused(
        &mut store,
        "shotplan_shots_set",
        json!({"production": "night-courier", "shots": shots}),
        "hold_span_gap",
    );
}

#[test]
fn foreign_route_refused_by_name() {
    let root = scratch("route");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    let shots = one_shot(
        "DiffusionI2V",
        json!([{"drawing": 1, "from_frame": 0, "frames": 48}]),
    );
    let err = refused(
        &mut store,
        "shotplan_shots_set",
        json!({"production": "night-courier", "shots": shots}),
        "NoRouteForShot",
    );
    assert!(
        err.message.contains("DiffusionI2V"),
        "the refusal names the route: {}",
        err.message
    );
}

#[test]
fn gate_step_without_artefact_refused() {
    let root = scratch("gate");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    advance(&mut store, 1);
    advance(&mut store, 2);
    call(
        &mut store,
        "shotplan_shots_set",
        json!({"production": "night-courier", "shots": good_shots()}),
    );
    refused(
        &mut store,
        "shotplan_step_advance",
        json!({"production": "night-courier", "step": 3, "gate_note": "shown"}),
        "gate_artefact_required",
    );
    refused(
        &mut store,
        "shotplan_step_advance",
        json!({"production": "night-courier", "step": 3, "artefact_ref": "artefact/shots"}),
        "gate_note_required",
    );
}

#[test]
fn step_skip_and_step_nine_refused() {
    let root = scratch("skip");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    refused(
        &mut store,
        "shotplan_step_advance",
        json!({"production": "night-courier", "step": 2}),
        "step_skip_refused",
    );
    refused(
        &mut store,
        "shotplan_step_advance",
        json!({"production": "night-courier", "step": 9}),
        "review_only",
    );
}

#[test]
fn review_approval_refused_before_round_3_and_with_not_run() {
    let root = scratch("review-refused");
    let mut store = Store::open(&root).unwrap();
    to_step_8(&mut store);
    // Round 1, all Pass: still InReview — the round count blocks.
    let out = call(
        &mut store,
        "shotplan_review",
        json!({"production": "night-courier", "items": all_pass(), "weakest": ["hands"], "strip_ref": "strip/round-1"}),
    );
    assert_eq!(out["status"], "InReview");
    assert!(
        out["blocking"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b.as_str().unwrap().starts_with("round_count")),
        "the round count is named as blocking: {out}"
    );
    // Round 2 with a NotRun item: a check not run blocks exactly as a fail.
    let mut items = all_pass();
    items["mouth_shut_when_silent"] = json!("NotRun");
    let out = call(
        &mut store,
        "shotplan_review",
        json!({"production": "night-courier", "items": items, "weakest": [], "strip_ref": "strip/round-2"}),
    );
    assert_eq!(out["status"], "InReview");
    assert!(
        out["blocking"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b == "not_run: mouth_shut_when_silent"),
        "the NotRun item is named as blocking: {out}"
    );
}

#[test]
fn happy_path_approved_at_round_3() {
    let root = scratch("happy");
    let mut store = Store::open(&root).unwrap();
    to_step_8(&mut store);
    for round in 1..=3 {
        let out = call(
            &mut store,
            "shotplan_review",
            json!({
                "production": "night-courier",
                "items": all_pass(),
                "weakest": ["hair settle"],
                "strip_ref": format!("strip/round-{round}"),
            }),
        );
        if round < 3 {
            assert_eq!(
                out["status"], "InReview",
                "round {round} cannot approve yet"
            );
        } else {
            assert_eq!(out["status"], "Approved");
            assert_eq!(out["round"], 3);
        }
    }
    let doc = store.load_shotplan("night-courier").unwrap();
    assert_eq!(doc["status"], "Approved");
    assert_eq!(
        doc["steps"][8]["state"], "Approved",
        "step 9 approved by the review loop"
    );
    assert_eq!(
        doc["gates"].as_array().unwrap().len(),
        3,
        "three gate records (steps 3, 4, 5)"
    );
    assert_eq!(doc["review"]["rounds"], 3);
}
