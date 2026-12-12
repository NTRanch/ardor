//! Dispatch-level tests for the group-21 localization tools:
//! half validation (the pipeline end to end on fixtures with
//! fake LOCAL engine commands), half adversarial (idempotency
//! replay, pack refusals, the engine-config http fence,
//! template-integrity defects, terminal-task refusals,
//! unknown workspace/engine refusals, glossary violations).

use std::path::{Path, PathBuf};

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-loc-tools-{name}-{}", std::process::id()));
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

/// A Unity-Mono-shaped build root fixture.
fn build_root(dir: &Path) -> PathBuf {
    let root = dir.join("game");
    std::fs::create_dir_all(root.join("Game_Data/Managed")).unwrap();
    std::fs::write(root.join("Game_Data/Managed/Assembly-CSharp.dll"), b"MZ").unwrap();
    std::fs::write(root.join("Game_Data/globalgamemanagers.assets"), b"unity").unwrap();
    std::fs::write(
        root.join("Game_Data/globalgamemanagers.assets.resS"),
        b"res",
    )
    .unwrap();
    std::fs::write(root.join("readme.txt"), b"hello").unwrap();
    root
}

fn open_ws(store: &mut Store, root: &Path) -> Value {
    ok(call(
        store,
        "loc_open",
        json!({"workspace": "demo", "build_root": root.display().to_string()}),
    ))
}

fn import_two(store: &mut Store) {
    ok(call(
        store,
        "loc_inventory_import",
        json!({
            "workspace": "demo",
            "entries": [
                {"id": "greeting", "source": "Hello {0}", "carrier": "code", "scope": "player_facing", "object_path": "UI/Greeting", "occurrences": 2},
                {"id": "farewell", "source": "Bye", "carrier": "asset", "scope": "player_facing", "object_path": "UI/Farewell", "occurrences": 1}
            ]
        }),
    ));
}

fn write_engines(store_root: &Path, config: Value) {
    std::fs::write(
        store_root.join("loc-engines.json"),
        serde_json::to_string(&config).unwrap(),
    )
    .unwrap();
}

const TRANSLATE_SCRIPT: &str = "\
import sys
for line in sys.stdin:
    line = line.rstrip('\\n')
    if not line:
        continue
    i, _, s = line.partition('\\t')
    sys.stdout.write(f'{i}\\tEN:{s}\\n')
";

// ---------- validation half ----------

#[test]
fn open_and_census_fixture() {
    let dir = scratch("open");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    let opened = open_ws(&mut s, &root);
    assert_eq!(opened["fingerprint"]["kind"], "unity_mono");
    assert_eq!(opened["created"], true);
    let out = ok(call(&mut s, "loc_census", json!({"workspace": "demo"})));
    assert_eq!(out["census"]["total_files"], 4);
    assert_eq!(out["census"]["texture_bearing_files"], 2);
    let carriers = out["census"]["carriers"].as_array().unwrap();
    assert!(
        carriers
            .iter()
            .any(|c| c["carrier"] == "assembly" && c["files"] == 1)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn inventory_import_totals_and_slices() {
    let dir = scratch("inventory");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    import_two(&mut s);
    let out = ok(call(&mut s, "loc_inventory", json!({"workspace": "demo"})));
    assert_eq!(out["totals"]["total"], 2);
    assert_eq!(out["totals"]["by_status"]["missing"], 2);
    assert_eq!(out["totals"]["by_carrier"]["code"], 1);
    let slice = ok(call(
        &mut s,
        "loc_inventory",
        json!({"workspace": "demo", "carrier": "asset"}),
    ));
    assert_eq!(slice["slice_count"], 1);
    assert_eq!(slice["entries"][0]["id"], "farewell");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn glossary_lock_and_compliant_check_passes() {
    let dir = scratch("glossary");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    import_two(&mut s);
    ok(call(
        &mut s,
        "loc_glossary_set",
        json!({"workspace": "demo", "entries": [{"source": "Hello", "target": "Bonjour", "note": "greeting"}]}),
    ));
    ok(call(
        &mut s,
        "loc_translation_set",
        json!({"workspace": "demo", "id": "greeting", "target": "Bonjour {0}", "reviewed": true}),
    ));
    let out = ok(call(
        &mut s,
        "loc_glossary_check",
        json!({"workspace": "demo"}),
    ));
    assert_eq!(out["verdict"], "pass");
    assert_eq!(out["checked_entries"], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn translate_job_lands_drafts_and_completes_the_handle() {
    let dir = scratch("translate");
    let root = build_root(&dir);
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    open_ws(&mut s, &root);
    import_two(&mut s);
    let script = dir.join("fake_translate.py");
    std::fs::write(
        &script,
        format!("#!/usr/bin/env python3\n{TRANSLATE_SCRIPT}"),
    )
    .unwrap();
    write_engines(
        &home,
        json!({"engines": {"fake": {"kind": "translate", "command": ["python3", script.display().to_string()]}}}),
    );
    let out = ok(call(
        &mut s,
        "loc_translate_job",
        json!({"workspace": "demo", "engine": "fake"}),
    ));
    assert_eq!(out["translated"], 2);
    let job_id = out["job_id"].as_str().unwrap().to_string();
    assert!(job_id.starts_with("task-"), "{job_id}");
    let inv = ok(call(&mut s, "loc_inventory", json!({"workspace": "demo"})));
    assert_eq!(
        inv["totals"]["by_status"]["draft"], 2,
        "engine output is DRAFT only"
    );
    assert_eq!(inv["entries"][0]["target"], "EN:Hello {0}");
    let status = ok(call(&mut s, "loc_job_status", json!({"job_id": job_id})));
    assert_eq!(status["status"], "completed");
    assert_eq!(status["terminal"], true);
    let result = ok(call(&mut s, "loc_job_result", json!({"job_id": job_id})));
    assert_eq!(result["result"]["translated"], 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pack_from_reviewed_writes_pack_and_manifest() {
    let dir = scratch("pack");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    import_two(&mut s);
    ok(call(
        &mut s,
        "loc_translations_import",
        json!({"workspace": "demo", "entries": [
            {"id": "greeting", "target": "Bonjour {0}"},
            {"id": "farewell", "target": "Adieu"}
        ]}),
    ));
    let out_dir = dir.join("pack");
    let out = ok(call(
        &mut s,
        "loc_pack_xunity",
        json!({"workspace": "demo", "out_dir": out_dir.display().to_string()}),
    ));
    assert_eq!(out["manifest"]["entries_packed"], 2);
    assert_eq!(out["manifest"]["packed_reviewed"], 2);
    assert_eq!(out["manifest"]["partial"], false);
    let text =
        std::fs::read_to_string(out_dir.join("Translation/en/Text/_AutoGeneratedTranslations.txt"))
            .unwrap();
    assert!(text.contains("Hello {0}=Bonjour {0}"), "{text}");
    let config =
        std::fs::read_to_string(out_dir.join("BepInEx/config/AutoTranslatorConfig.ini")).unwrap();
    assert!(config.contains("Endpoint=\n"), "live MT off: {config}");
    assert!(!config.contains("http"), "no endpoint anywhere: {config}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ocr_ledgers_image_unverified() {
    let dir = scratch("ocr");
    let root = build_root(&dir);
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    open_ws(&mut s, &root);
    write_engines(
        &home,
        json!({"engines": {"echo-ocr": {"kind": "ocr", "command": ["/bin/echo", "FAKE-OCR"]}}}),
    );
    let image = dir.join("logo.png");
    std::fs::write(&image, b"\x89PNG-fake-bytes").unwrap();
    let out = ok(call(
        &mut s,
        "loc_ocr_image",
        json!({"workspace": "demo", "image": image.display().to_string()}),
    ));
    assert_eq!(out["status"], "UNVERIFIED");
    assert_eq!(out["text"], "FAKE-OCR");
    assert_eq!(
        out["sha256"],
        ardor::loc::sha256_file(&image).unwrap().as_str()
    );
    let ws = s.load_loc_workspace("demo").unwrap();
    assert_eq!(ws["images"][0]["status"], "unverified");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipeline_job_ledgers_images_needs_review() {
    let dir = scratch("pipeline");
    let root = build_root(&dir);
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    open_ws(&mut s, &root);
    write_engines(
        &home,
        json!({"engines": {
            "d": {"kind": "detect", "command": ["/bin/true"]},
            "o": {"kind": "ocr", "command": ["/bin/echo", "IMG-TEXT"]},
            "t": {"kind": "translate", "command": ["/bin/echo", "{text}"]}
        }}),
    );
    let imgs = dir.join("imgs");
    std::fs::create_dir_all(&imgs).unwrap();
    std::fs::write(imgs.join("a.png"), b"aaa").unwrap();
    std::fs::write(imgs.join("b.png"), b"bbb").unwrap();
    let out = ok(call(
        &mut s,
        "loc_image_pipeline_job",
        json!({"workspace": "demo", "dir": imgs.display().to_string()}),
    ));
    assert_eq!(out["processed"], 2);
    assert_eq!(out["images"][0]["status"], "needs_review");
    assert_eq!(out["images"][0]["ocr_text"], "IMG-TEXT");
    assert_eq!(out["images"][0]["translated_text"], "IMG-TEXT");
    assert_eq!(out["images"][0]["ocr_status"], "unverified");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn artifact_register_and_coverage_complete() {
    let dir = scratch("coverage");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    import_two(&mut s);
    ok(call(
        &mut s,
        "loc_translations_import",
        json!({"workspace": "demo", "entries": [
            {"id": "greeting", "target": "Bonjour {0}"},
            {"id": "farewell", "target": "Adieu"}
        ]}),
    ));
    let artifact = dir.join("workbook.json");
    std::fs::write(&artifact, b"{}").unwrap();
    let out = ok(call(
        &mut s,
        "loc_artifact_register",
        json!({"workspace": "demo", "path": artifact.display().to_string(), "kind": "workbook"}),
    ));
    assert_eq!(out["artifact"]["kind"], "workbook");
    let cov = ok(call(&mut s, "loc_coverage", json!({"workspace": "demo"})));
    assert_eq!(cov["verdict"], "complete");
    assert_eq!(cov["by_status"]["reviewed"], 2);
    assert_eq!(cov["defect_count"], 0);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- adversarial half ----------

#[test]
fn cue_replay_is_idempotent() {
    let dir = scratch("cue");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    let cue_args = json!({
        "workspace": "demo",
        "programme": "manifest-a",
        "line": 7,
        "slug": "game-x",
        "placed_path": root.display().to_string(),
        "census": {"files": 4, "bytes": 15},
        "engine": "unity_mono",
        "s3_status": "cleared"
    });
    let first = ok(call(&mut s, "loc_intake_cue", cue_args.clone()));
    assert_eq!(first["created"], true);
    assert_eq!(first["cue"]["stage"], "census-pending");
    let second = ok(call(&mut s, "loc_intake_cue", cue_args));
    assert_eq!(
        second["created"], false,
        "replay must not create a second item"
    );
    assert_eq!(second["cue"]["id"], first["cue"]["id"]);
    let ws = s.load_loc_workspace("demo").unwrap();
    assert_eq!(ws["cues"].as_array().unwrap().len(), 1);
    // The census run against the cue advances its stage.
    let job_id = first["cue"]["id"].as_str().unwrap().to_string();
    ok(call(
        &mut s,
        "loc_census",
        json!({"workspace": "demo", "cue_id": job_id}),
    ));
    let ws = s.load_loc_workspace("demo").unwrap();
    assert_eq!(ws["cues"][0]["stage"], "censused");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pack_refuses_incomplete_coverage_and_unflagged_drafts() {
    let dir = scratch("pack-refuse");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    import_two(&mut s);
    let out_dir = dir.join("pack");
    let args = json!({"workspace": "demo", "out_dir": out_dir.display().to_string()});
    // Nothing translated at all: incomplete player-facing coverage.
    assert_eq!(
        err_code(call(&mut s, "loc_pack_xunity", args.clone())),
        "loc_pack_incomplete"
    );
    assert!(!out_dir.exists(), "a refused pack writes nothing");
    // Drafts alone do not pack without the explicit flag.
    ok(call(
        &mut s,
        "loc_translation_set",
        json!({"workspace": "demo", "id": "greeting", "target": "Bonjour {0}"}),
    ));
    ok(call(
        &mut s,
        "loc_translation_set",
        json!({"workspace": "demo", "id": "farewell", "target": "Adieu"}),
    ));
    assert_eq!(
        err_code(call(&mut s, "loc_pack_xunity", args.clone())),
        "loc_pack_incomplete"
    );
    let mut flagged = args.clone();
    flagged["include_drafts"] = json!(true);
    let out = ok(call(&mut s, "loc_pack_xunity", flagged));
    assert_eq!(out["manifest"]["includes_drafts"], true);
    assert_eq!(out["manifest"]["packed_drafts"], 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn engine_config_http_is_refused_at_load() {
    let dir = scratch("fence");
    let root = build_root(&dir);
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    open_ws(&mut s, &root);
    import_two(&mut s);
    // An http(s) command argument refuses the whole config.
    write_engines(
        &home,
        json!({"engines": {"webby": {"kind": "translate", "command": ["curl", "https://example.invalid/translate"]}}}),
    );
    assert_eq!(
        err_code(call(
            &mut s,
            "loc_translate_job",
            json!({"workspace": "demo", "engine": "webby"})
        )),
        "loc_engine_config_refused"
    );
    // An endpoint field refuses it too, on any tool that loads config.
    write_engines(
        &home,
        json!({"engines": {"webby": {"kind": "ocr", "endpoint": "https://example.invalid", "command": ["/bin/echo"]}}}),
    );
    let image = dir.join("x.png");
    std::fs::write(&image, b"x").unwrap();
    assert_eq!(
        err_code(call(
            &mut s,
            "loc_ocr_image",
            json!({"workspace": "demo", "image": image.display().to_string()})
        )),
        "loc_engine_config_refused"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn template_integrity_defects_are_detected() {
    let dir = scratch("template");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    ok(call(
        &mut s,
        "loc_inventory_import",
        json!({"workspace": "demo", "entries": [
            {"id": "hp", "source": "<b>HP {0}</b>", "carrier": "asset", "scope": "player_facing"}
        ]}),
    ));
    // The translation drops both the placeholder and the TMP tags.
    ok(call(
        &mut s,
        "loc_translation_set",
        json!({"workspace": "demo", "id": "hp", "target": "PV", "reviewed": true}),
    ));
    let cov = ok(call(&mut s, "loc_coverage", json!({"workspace": "demo"})));
    assert_eq!(cov["verdict"], "incomplete");
    let kinds: Vec<&str> = cov["defects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"placeholder_mismatch"), "{kinds:?}");
    assert!(kinds.contains(&"tmp_tag_mismatch"), "{kinds:?}");
    assert_eq!(cov["defects"][0]["entry"], "hp");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn terminal_task_refuses_further_transitions() {
    let dir = scratch("terminal");
    let root = build_root(&dir);
    let home = dir.join("home");
    let mut s = Store::open(&home).unwrap();
    open_ws(&mut s, &root);
    import_two(&mut s);
    let script = dir.join("fake_translate.py");
    std::fs::write(
        &script,
        format!("#!/usr/bin/env python3\n{TRANSLATE_SCRIPT}"),
    )
    .unwrap();
    write_engines(
        &home,
        json!({"engines": {"fake": {"kind": "translate", "command": ["python3", script.display().to_string()]}}}),
    );
    let out = ok(call(
        &mut s,
        "loc_translate_job",
        json!({"workspace": "demo", "engine": "fake"}),
    ));
    let job_id = out["job_id"].as_str().unwrap().to_string();
    let mut tasks = s.load_task_store().unwrap();
    assert_eq!(
        tasks.get(&job_id).unwrap().status,
        ardor::tasks::Status::Completed
    );
    assert!(
        tasks.cancel(&job_id).is_err(),
        "terminal cancel must refuse"
    );
    assert!(
        tasks.complete(&job_id, "late".to_string()).is_err(),
        "terminal complete must refuse"
    );
    assert!(tasks.fail(&job_id, "late".to_string()).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_workspace_engine_and_job_refuse_by_name() {
    let dir = scratch("unknown");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    assert_eq!(
        err_code(call(&mut s, "loc_inventory", json!({"workspace": "nope"}))),
        "loc_workspace_not_found"
    );
    open_ws(&mut s, &root);
    import_two(&mut s);
    // No engines config exists at all: the named engine is unconfigured.
    assert_eq!(
        err_code(call(
            &mut s,
            "loc_translate_job",
            json!({"workspace": "demo", "engine": "ghost"})
        )),
        "loc_engine_unconfigured"
    );
    assert_eq!(
        err_code(call(&mut s, "loc_job_status", json!({"job_id": "task-99"}))),
        "loc_job_not_found"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn glossary_violation_is_detected_by_name() {
    let dir = scratch("glossary-bad");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    ok(call(
        &mut s,
        "loc_inventory_import",
        json!({"workspace": "demo", "entries": [
            {"id": "addr", "source": "Sensei, come here", "carrier": "code", "scope": "player_facing"}
        ]}),
    ));
    ok(call(
        &mut s,
        "loc_glossary_set",
        json!({"workspace": "demo", "entries": [{"source": "Sensei", "target": "Teacher"}]}),
    ));
    ok(call(
        &mut s,
        "loc_translation_set",
        json!({"workspace": "demo", "id": "addr", "target": "Master, come here", "reviewed": true}),
    ));
    let out = ok(call(
        &mut s,
        "loc_glossary_check",
        json!({"workspace": "demo"}),
    ));
    assert_eq!(out["verdict"], "fail");
    assert_eq!(out["violations"][0]["term"], "Sensei");
    assert_eq!(out["violations"][0]["expected"], "Teacher");
    assert_eq!(out["violations"][0]["entry"], "addr");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn overflow_flags_at_the_stated_ratio() {
    let dir = scratch("overflow");
    let root = build_root(&dir);
    let mut s = Store::open(&dir.join("home")).unwrap();
    open_ws(&mut s, &root);
    ok(call(
        &mut s,
        "loc_inventory_import",
        json!({"workspace": "demo", "entries": [
            {"id": "short", "source": "Hi", "carrier": "code", "scope": "player_facing"}
        ]}),
    ));
    ok(call(
        &mut s,
        "loc_translation_set",
        json!({"workspace": "demo", "id": "short", "target": "A considerably longer rendering", "reviewed": true}),
    ));
    let cov = ok(call(&mut s, "loc_coverage", json!({"workspace": "demo"})));
    assert_eq!(cov["overflow_flags"][0]["entry"], "short");
    let relaxed = ok(call(
        &mut s,
        "loc_coverage",
        json!({"workspace": "demo", "overflow_ratio": 100.0}),
    ));
    assert_eq!(relaxed["overflow_flags"].as_array().unwrap().len(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
