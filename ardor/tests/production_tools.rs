//! Group 24: character-production coordination graph. Half
//! validation (a four-branch production runs end-to-end:
//! parallel proposals, review approvals, production Approved),
//! half adversarial (planted refusals return the named domain
//! code: a concurrent write by a second writer refused by
//! name, a submission without comparison evidence refused, a
//! review without evidence refused, an unknown branch, a
//! review of a branch never proposed). Resume reproduces the
//! saved graph state exactly. All fixture strings are
//! invented and synthetic.

use ardor::store::Store;
use ardor::tools::dispatch;
use serde_json::{Value, json};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-production-{name}-{}", std::process::id()));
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

fn create(store: &mut Store) -> Value {
    call(
        store,
        "production_create",
        json!({"production": "courier-character", "title": "Courier Character", "character": "courier-1"}),
    )
}

fn submit(store: &mut Store, branch: &str, writer: &str) -> Value {
    call(
        store,
        "production_branch_submit",
        json!({
            "production": "courier-character",
            "branch": branch,
            "writer": writer,
            "proposal": {"summary": format!("{branch} proposal v1")},
            "comparison_refs": [format!("compare/{branch}-matched")],
        }),
    )
}

fn approve(store: &mut Store, branch: &str) -> Value {
    call(
        store,
        "production_review",
        json!({
            "production": "courier-character",
            "branch": branch,
            "decision": "Approve",
            "comparison_refs": [format!("compare/{branch}-review")],
        }),
    )
}

#[test]
fn four_branch_production_runs_end_to_end() {
    let root = scratch("happy");
    let mut store = Store::open(&root).unwrap();
    let view = create(&mut store);
    assert_eq!(view["status"], "InProduction");
    assert_eq!(view["branches"].as_array().unwrap().len(), 4);
    // Parallel proposals: all four branches stand Proposed at once.
    for branch in ardor::production::BRANCHES {
        submit(&mut store, branch, "specialist-a");
    }
    let doc = store.load_production("courier-character").unwrap();
    assert!(
        doc["branches"]
            .as_array()
            .unwrap()
            .iter()
            .all(|b| b["state"] == "Proposed"),
        "parallel proposals all stand: {doc}"
    );
    for branch in ardor::production::BRANCHES {
        approve(&mut store, branch);
    }
    let doc = store.load_production("courier-character").unwrap();
    assert_eq!(doc["status"], "Approved");
    assert_eq!(doc["writer"], Value::Null, "the writer hold is released");
    assert_eq!(doc["reviews"].as_array().unwrap().len(), 4);
}

#[test]
fn concurrent_write_refused_by_name() {
    let root = scratch("writer");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    submit(&mut store, "head", "specialist-a");
    let err = refused(
        &mut store,
        "production_branch_submit",
        json!({
            "production": "courier-character",
            "branch": "body",
            "writer": "specialist-b",
            "proposal": {"summary": "body proposal v1"},
            "comparison_refs": ["compare/body-matched"],
        }),
        "writer_conflict",
    );
    assert!(
        err.message.contains("specialist-a"),
        "the refusal names the holding writer: {}",
        err.message
    );
    assert!(
        err.message.contains("specialist-b"),
        "the refusal names the refused writer: {}",
        err.message
    );
    // The refused write landed nothing.
    let doc = store.load_production("courier-character").unwrap();
    assert_eq!(doc["branches"][1]["state"], "NotStarted");
}

#[test]
fn submission_without_evidence_refused_by_name() {
    let root = scratch("evidence-submit");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    refused(
        &mut store,
        "production_branch_submit",
        json!({
            "production": "courier-character",
            "branch": "hair",
            "writer": "specialist-a",
            "proposal": {"summary": "hair proposal v1"},
            "comparison_refs": [],
        }),
        "comparison_evidence_required",
    );
    let doc = store.load_production("courier-character").unwrap();
    assert_eq!(doc["branches"][2]["state"], "NotStarted");
    assert_eq!(doc["writer"], Value::Null);
}

#[test]
fn approval_only_via_review_with_evidence() {
    let root = scratch("review-only");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    submit(&mut store, "garments", "specialist-a");
    // Submission alone never approves.
    let doc = store.load_production("courier-character").unwrap();
    assert_eq!(doc["branches"][3]["state"], "Proposed");
    // A review without comparison evidence is refused by name.
    refused(
        &mut store,
        "production_review",
        json!({
            "production": "courier-character",
            "branch": "garments",
            "decision": "Approve",
            "comparison_refs": [],
        }),
        "comparison_evidence_required",
    );
    let doc = store.load_production("courier-character").unwrap();
    assert_eq!(
        doc["branches"][3]["state"], "Proposed",
        "the refused review approved nothing"
    );
    // The review tool, with evidence, is the approval path.
    let out = approve(&mut store, "garments");
    assert_eq!(out["state"], "Approved");
}

#[test]
fn unknown_branch_and_unproposed_review_refused() {
    let root = scratch("branch");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    let err = refused(
        &mut store,
        "production_branch_submit",
        json!({
            "production": "courier-character",
            "branch": "wings",
            "writer": "specialist-a",
            "proposal": {"summary": "wings proposal v1"},
            "comparison_refs": ["compare/wings-matched"],
        }),
        "branch_unknown",
    );
    assert!(
        err.message.contains("wings"),
        "the refusal names the branch: {}",
        err.message
    );
    refused(
        &mut store,
        "production_review",
        json!({
            "production": "courier-character",
            "branch": "head",
            "decision": "Approve",
            "comparison_refs": ["compare/head-review"],
        }),
        "branch_not_proposed",
    );
}

#[test]
fn duplicate_create_refused_and_nothing_persisted_on_refusal() {
    let root = scratch("duplicate");
    let mut store = Store::open(&root).unwrap();
    create(&mut store);
    refused(
        &mut store,
        "production_create",
        json!({"production": "courier-character", "title": "Again", "character": "courier-2"}),
        "production_exists",
    );
    assert_eq!(store.list_productions(), vec!["courier-character"]);
}

#[test]
fn resume_reproduces_saved_graph_exactly() {
    let root = scratch("resume");
    let saved = {
        let mut store = Store::open(&root).unwrap();
        create(&mut store);
        submit(&mut store, "head", "specialist-a");
        submit(&mut store, "body", "specialist-a");
        approve(&mut store, "head");
        store.load_production("courier-character").unwrap()
    };
    // A fresh store over the same home: the saved run resumes.
    let mut store = Store::open(&root).unwrap();
    let out = call(
        &mut store,
        "production_resume",
        json!({"production": "courier-character"}),
    );
    assert_eq!(out["graph"], saved, "resume reproduces the saved graph exactly");
    assert_eq!(out["status"], saved["status"]);
    // The resumed graph is live: the remaining branches finish it.
    submit(&mut store, "hair", "specialist-a");
    submit(&mut store, "garments", "specialist-a");
    approve(&mut store, "body");
    approve(&mut store, "hair");
    let out = approve(&mut store, "garments");
    assert_eq!(out["status"], "Approved");
}

#[test]
fn resume_unknown_production_refused() {
    let root = scratch("resume-unknown");
    let mut store = Store::open(&root).unwrap();
    refused(
        &mut store,
        "production_resume",
        json!({"production": "no-such-run"}),
        "production_not_found",
    );
}
