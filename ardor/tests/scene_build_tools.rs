//! Dispatch-level tests for the group-22 scene-building
//! tools: half validation (open / apply / check / job end to
//! end, scaffold instantiation), half adversarial (malformed
//! documents, cycle injection, unknown arguments, a job on an
//! unconfigured renderer degrading in-band, duplicate job
//! submission, refused edits leaving state untouched).

use std::path::PathBuf;

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-scene-tools-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn call(store: &mut Store, tool: &str, args: Value) -> Result<Value, ToolFailure> {
    dispatch(store, tool, &args)
}

fn ok(r: Result<Value, ToolFailure>) -> Value {
    match r {
        Ok(v) => v,
        Err(e) => panic!("tool failed [{}]: {}", e.code, e.message),
    }
}

fn err_code(r: Result<Value, ToolFailure>) -> String {
    match r {
        Ok(v) => panic!("expected refusal, got success: {v}"),
        Err(e) => e.code,
    }
}

fn open_blank(store: &mut Store) -> Value {
    ok(call(
        store,
        "scene_build_open",
        json!({"scene": "demo", "title": "Demo Scene"}),
    ))
}

// ---------- validation half ----------

#[test]
fn open_blank_scene_and_check_clean() {
    let dir = scratch("open");
    let mut s = Store::open(&dir.join("home")).unwrap();
    let opened = open_blank(&mut s);
    assert_eq!(opened["created"], true);
    assert_eq!(opened["summary"]["nodes"], 2);
    assert_eq!(opened["valid"], true);
    // Reopening returns the same scene, not a fresh one.
    let again = open_blank(&mut s);
    assert_eq!(again["created"], false);
    let check = ok(call(&mut s, "scene_build_check", json!({"scene": "demo"})));
    assert_eq!(check["valid"], true);
    assert_eq!(check["findings"].as_array().unwrap().len(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn apply_edits_build_a_lit_set() {
    let dir = scratch("apply");
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_blank(&mut s);
    let out = ok(call(
        &mut s,
        "scene_build_apply",
        json!({"scene": "demo", "edit": {"op": "add_node", "node": {
            "id": "lamp", "kind": "light", "parent": "stage-root",
            "light": {"light_kind": "point", "intensity": 20.0, "range_m": 5.0}}}}),
    ));
    assert_eq!(out["edit"]["node"], "lamp");
    let out = ok(call(
        &mut s,
        "scene_build_apply",
        json!({"scene": "demo", "edit": {"op": "set_light", "id": "lamp",
            "light": {"light_kind": "spot", "intensity": 40.0, "range_m": 9.0, "angle_deg": 30.0}}}),
    ));
    assert_eq!(out["summary"]["by_kind"]["light"], 1);
    let check = ok(call(&mut s, "scene_build_check", json!({"scene": "demo"})));
    assert_eq!(check["valid"], true);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scaffold_instantiation_with_parameters() {
    let dir = scratch("scaffold");
    let mut s = Store::open(&dir.join("home")).unwrap();
    let opened = ok(call(
        &mut s,
        "scene_build_open",
        json!({"scene": "lounge-1", "scaffold": "staging-lounge",
            "params": {"title": "The Lounge", "set_asset": "sets/lounge.glb"}}),
    ));
    assert_eq!(opened["created"], true);
    assert_eq!(opened["valid"], true);
    assert_eq!(opened["summary"]["by_kind"]["light"], 3);
    assert_eq!(opened["summary"]["by_kind"]["anchor"], 4);
    assert_eq!(opened["summary"]["active_camera"], "camera-main");
    let check = ok(call(
        &mut s,
        "scene_build_check",
        json!({"scene": "lounge-1"}),
    ));
    assert_eq!(check["valid"], true);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn job_with_configured_renderer_completes_both_steps() {
    let dir = scratch("jobcfg");
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    open_blank(&mut s);
    // A fake LOCAL still renderer: echoes its arguments.
    let script = dir.join("fake-still.py");
    std::fs::write(
        &script,
        "import sys\nprint('still:' + sys.argv[1] + ':' + sys.argv[2])\n",
    )
    .unwrap();
    std::fs::write(
        home.join("scene-engines.json"),
        serde_json::to_string(&json!({"engines": {"still": {"command": [
            "python3", script.display().to_string(), "{scene}", "{out}"]}}}))
        .unwrap(),
    )
    .unwrap();
    let job = ok(call(&mut s, "scene_build_job", json!({"scene": "demo"})));
    assert_eq!(job["status"], "completed");
    assert_eq!(job["degraded"], false);
    let steps = job["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[1]["status"], "completed");
    let job_id = job["job_id"].as_str().unwrap().to_string();
    let status = ok(call(
        &mut s,
        "scene_build_job_status",
        json!({"job_id": job_id}),
    ));
    assert_eq!(status["status"], "completed");
    let result = ok(call(
        &mut s,
        "scene_build_job_result",
        json!({"job_id": job_id}),
    ));
    assert_eq!(result["result"]["scene"], "demo");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- adversarial half ----------

#[test]
fn malformed_document_refused_at_open() {
    let dir = scratch("malformed");
    let mut s = Store::open(&dir.join("home")).unwrap();
    let code = err_code(call(
        &mut s,
        "scene_build_open",
        json!({"scene": "bad", "document": {
        "format": "scene-3d/1", "id": "bad", "title": "Bad", "active_camera": null,
        "nodes": [
            {"id": "x", "kind": "widget", "parent": null},
            {"id": "x", "kind": "anchor", "parent": null, "anchor": {"role": "r"}}
        ]}}),
    ));
    assert_eq!(code, "scene_invalid");
    // Nothing landed: the scene does not exist afterwards.
    let code = err_code(call(&mut s, "scene_build_check", json!({"scene": "bad"})));
    assert_eq!(code, "scene_not_found");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cycle_injection_refused_and_state_untouched() {
    let dir = scratch("cycle");
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_blank(&mut s);
    ok(call(
        &mut s,
        "scene_build_apply",
        json!({"scene": "demo", "edit": {"op": "add_node", "node": {
            "id": "prop", "kind": "anchor", "parent": "stage-root",
            "anchor": {"role": "prop"}}}}),
    ));
    // Inject a cycle: stage-root under its own child.
    let code = err_code(call(
        &mut s,
        "scene_build_apply",
        json!({"scene": "demo", "edit": {"op": "reparent", "id": "stage-root", "parent": "prop"}}),
    ));
    assert_eq!(code, "scene_edit_refused");
    // The stored document still validates clean.
    let check = ok(call(&mut s, "scene_build_check", json!({"scene": "demo"})));
    assert_eq!(check["valid"], true);
    assert_eq!(check["summary"]["nodes"], 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_argument_and_unknown_scene_refused() {
    let dir = scratch("unknown");
    let mut s = Store::open(&dir.join("home")).unwrap();
    // An unadvertised key is a params refusal (contract gate).
    let r = call(
        &mut s,
        "scene_build_open",
        json!({"scene": "demo", "bogus_key": 1}),
    );
    assert!(r.is_err());
    let code = err_code(call(
        &mut s,
        "scene_build_apply",
        json!({"scene": "ghost", "edit": {"op": "add_node", "node": {}}}),
    ));
    assert_eq!(code, "scene_not_found");
    let code = err_code(call(
        &mut s,
        "scene_build_job_status",
        json!({"job_id": "task-999"}),
    ));
    assert_eq!(code, "scene_job_not_found");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn job_on_unconfigured_renderer_degrades_in_band() {
    let dir = scratch("jobdegraded");
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_blank(&mut s);
    // No scene-engines.json exists in this home: render_still
    // must degrade honestly, not succeed silently.
    let job = ok(call(&mut s, "scene_build_job", json!({"scene": "demo"})));
    assert_eq!(job["status"], "completed");
    assert_eq!(job["degraded"], true);
    let steps = job["steps"].as_array().unwrap();
    assert_eq!(steps[0]["step"], "validate");
    assert_eq!(steps[0]["status"], "completed");
    assert_eq!(steps[1]["step"], "render_still");
    assert_eq!(steps[1]["status"], "degraded");
    assert_eq!(steps[1]["reason"], "renderer_unconfigured");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn duplicate_job_submission_creates_distinct_handles() {
    let dir = scratch("jobdup");
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_blank(&mut s);
    let first = ok(call(&mut s, "scene_build_job", json!({"scene": "demo"})));
    let second = ok(call(&mut s, "scene_build_job", json!({"scene": "demo"})));
    assert_ne!(first["job_id"], second["job_id"]);
    for job in [&first, &second] {
        let status = ok(call(
            &mut s,
            "scene_build_job_status",
            json!({"job_id": job["job_id"]}),
        ));
        assert_eq!(status["status"], "completed");
    }
    // An unknown build step is refused before any handle exists.
    let code = err_code(call(
        &mut s,
        "scene_build_job",
        json!({"scene": "demo", "steps": ["validate", "explode"]}),
    ));
    assert_eq!(code, "invalid_params");
    let _ = std::fs::remove_dir_all(&dir);
}
