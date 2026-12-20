//! Schisma tranche-2 tests for the scene build job's proving
//! block: half validation (a real job over a valid scene, with
//! a configured renderer and on the degraded no-renderer path,
//! carries a PASS proving block), half adversarial (an invalid
//! scene fails the job AND the proving verdict, naming the
//! failed checks).

use std::path::PathBuf;

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("ardor-scene-proving-{name}-{}", std::process::id()));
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

fn open_blank(store: &mut Store) {
    ok(call(
        store,
        "scene_build_open",
        json!({"scene": "demo", "title": "Demo Scene"}),
    ));
}

fn check_outcome<'a>(proving: &'a Value, id: &str) -> &'a str {
    proving["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("check {id} not registered in {proving}"))["outcome"]
        .as_str()
        .unwrap()
}

// ---------- validation half ----------

#[test]
fn job_with_renderer_carries_pass_proving_with_census() {
    let dir = scratch("renderer");
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    open_blank(&mut s);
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
    let proving = &job["proving"];
    assert_eq!(proving["verdict"], "PASS", "proving block: {proving}");
    assert_eq!(proving["counts"]["pass"], 3);
    assert_eq!(check_outcome(proving, "last-build-verdict"), "PASS");
    assert_eq!(check_outcome(proving, "template-conformance"), "PASS");
    // An export was written this run, so the census check is live.
    assert_eq!(check_outcome(proving, "export-census-agree"), "PASS");
    // The stored task result carries the same proving block.
    let result = ok(call(
        &mut s,
        "scene_build_job_result",
        json!({"job_id": job["job_id"]}),
    ));
    assert_eq!(result["result"]["proving"]["verdict"], "PASS");
    // The verdict record landed under the store's proving/ area.
    assert!(home.join("proving").join("verdicts").is_dir());
    let events = std::fs::read_to_string(home.join("proving").join("events.jsonl")).unwrap();
    assert!(events.contains("scene-build-proved"), "events: {events}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn degraded_job_carries_pass_proving_without_census() {
    let dir = scratch("degraded");
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    open_blank(&mut s);
    // No scene-engines.json: render_still degrades, no export.
    let job = ok(call(&mut s, "scene_build_job", json!({"scene": "demo"})));
    assert_eq!(job["status"], "completed");
    assert_eq!(job["degraded"], true);
    let proving = &job["proving"];
    assert_eq!(proving["verdict"], "PASS", "proving block: {proving}");
    assert_eq!(proving["counts"]["pass"], 2);
    assert!(
        proving["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"] != "export-census-agree"),
        "census must not register without an export: {proving}"
    );
    let events = std::fs::read_to_string(home.join("proving").join("events.jsonl")).unwrap();
    assert!(
        events.contains("export-census-skipped"),
        "skip event recorded: {events}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- adversarial half ----------

#[test]
fn invalid_scene_fails_job_and_proving_by_name() {
    let dir = scratch("invalid");
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    // Plant an invalid scene document directly in the store
    // (open would refuse it): wrong format string, which
    // scenebuild::validate flags.
    let scene_dir = home.join("scene-builds");
    std::fs::create_dir_all(&scene_dir).unwrap();
    let mut doc = ardor::scenebuild::blank_scene("bad", "Bad Scene");
    doc["format"] = json!("not-a-scene-format");
    std::fs::write(
        scene_dir.join("bad.json"),
        serde_json::to_string_pretty(&doc).unwrap(),
    )
    .unwrap();
    assert!(!ardor::scenebuild::validate(&doc).is_empty());
    let job = ok(call(&mut s, "scene_build_job", json!({"scene": "bad"})));
    assert_eq!(job["status"], "failed");
    let proving = &job["proving"];
    assert_eq!(proving["verdict"], "FAIL", "proving block: {proving}");
    assert_eq!(check_outcome(proving, "last-build-verdict"), "FAIL");
    assert_eq!(check_outcome(proving, "template-conformance"), "FAIL");
    let _ = std::fs::remove_dir_all(&dir);
}
