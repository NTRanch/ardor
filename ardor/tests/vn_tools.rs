//! Dispatch-level tests for the group-17 VN /
//! investigation tools (AGW phase-3 lane P3-2): half
//! validation (exact outputs on clean fixtures,
//! byte-identical twin runs), half adversarial — one
//! planted error per tool that the gate must catch by
//! name (positive control), plus fail-closed refusals
//! for malformed input (never a pass, never a panic).

use std::path::{Path, PathBuf};

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-vn-{name}-{}", std::process::id()));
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

fn store(dir: &Path) -> Store {
    Store::open(dir).unwrap()
}

// ---------- 1. vn_chapter_summary ----------

#[test]
fn chapter_summary_recaps_choices_and_twins_identically() {
    let dir = scratch("summary");
    let mut s = store(&dir);
    let args = json!({
        "chapter": "ch1",
        "choices": [
            {"choice_id": "c1", "prompt": "Trust the stranger?", "taken": "yes", "chapter": "ch1"},
            {"choice_id": "c2", "prompt": "Take the key?", "taken": "no"}
        ]
    });
    let first = ok(call(&mut s, "vn_chapter_summary", args.clone()));
    assert_eq!(first["verdict"], "pass");
    assert_eq!(first["choice_count"], 2);
    assert_eq!(first["summarised_count"], 2);
    assert_eq!(first["summary"][0]["line"], "Trust the stranger? -> yes");
    let second = ok(call(&mut s, "vn_chapter_summary", args));
    assert_eq!(first, second, "twin run must be byte-identical");
}

#[test]
fn chapter_summary_catches_planted_foreign_and_untaken_choices() {
    // Positive control: one choice from another chapter and
    // one with no taken branch — both named, verdict fail.
    let dir = scratch("summary-bad");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_chapter_summary",
        json!({
            "chapter": "ch1",
            "choices": [
                {"choice_id": "c1", "prompt": "A?", "taken": "x", "chapter": "ch2"},
                {"choice_id": "c2", "prompt": "B?"}
            ]
        }),
    ));
    assert_eq!(out["verdict"], "fail");
    let failures = out["failures"].to_string();
    assert!(failures.contains("belongs to chapter ch2"), "{failures}");
    assert!(failures.contains("no taken branch"), "{failures}");
}

// ---------- 2. vn_episode_entry ----------

#[test]
fn episode_entry_merges_defaults_in_order() {
    let dir = scratch("entry");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_episode_entry",
        json!({
            "episodes": [
                {"episode_id": "ep2", "order": 2, "entry_defaults": {"met_ada": true, "route": "assertive"}},
                {"episode_id": "ep1", "order": 1, "entry_defaults": {"met_ada": false, "gold": 10}},
                {"episode_id": "ep3", "order": 3, "entry_defaults": {"gold": 99}}
            ],
            "target_episode": "ep2"
        }),
    ));
    assert_eq!(out["verdict"], "pass");
    assert_eq!(
        out["start_state"]["met_ada"], true,
        "later episode overrides"
    );
    assert_eq!(
        out["start_state"]["gold"], 10,
        "ep3 defaults must not leak in"
    );
    assert_eq!(out["applied_episodes"].as_array().unwrap().len(), 2);
    assert_eq!(out["skipped_episodes"][0]["episode_id"], "ep3");
}

#[test]
fn episode_entry_refuses_planted_order_gap() {
    // Positive control: orders 1 and 3 — the missing
    // episode's defaults would be silently lost, so refuse.
    let dir = scratch("entry-gap");
    let mut s = store(&dir);
    let err = call(
        &mut s,
        "vn_episode_entry",
        json!({
            "episodes": [
                {"episode_id": "ep1", "order": 1},
                {"episode_id": "ep3", "order": 3}
            ],
            "target_episode": "ep3"
        }),
    )
    .unwrap_err();
    assert_eq!(err.code, "vn_refused");
    assert!(err.message.contains("contiguous"), "{}", err.message);
}

// ---------- 3a. vn_branch_flowchart ----------

fn graph() -> Value {
    json!([
        {"node_id": "a", "chapter": "ch1", "choices": [{"to": "b", "label": "door"}, {"to": "c", "label": "window"}]},
        {"node_id": "b", "chapter": "ch1", "choices": [{"to": "d", "label": "onward"}]},
        {"node_id": "c", "chapter": "ch2", "choices": []},
        {"node_id": "d", "chapter": "ch2", "choices": []}
    ])
}

#[test]
fn flowchart_lists_missed_branches_and_replay_chapters() {
    let dir = scratch("flow");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_branch_flowchart",
        json!({"nodes": graph(), "visited": ["a", "b"]}),
    ));
    assert_eq!(out["verdict"], "pass");
    assert_eq!(out["missed_count"], 2);
    assert_eq!(out["replay_chapters"], json!(["ch1", "ch2"]));
}

#[test]
fn flowchart_catches_planted_dangling_edge() {
    // Positive control: an edge to an undeclared node.
    let dir = scratch("flow-bad");
    let mut s = store(&dir);
    let mut nodes = graph();
    nodes[0]["choices"]
        .as_array_mut()
        .unwrap()
        .push(json!({"to": "ghost", "label": "trap"}));
    let out = ok(call(
        &mut s,
        "vn_branch_flowchart",
        json!({"nodes": nodes, "visited": ["a"]}),
    ));
    assert_eq!(out["verdict"], "fail");
    assert!(
        out["failures"]
            .to_string()
            .contains("undeclared node: ghost"),
        "{}",
        out["failures"]
    );
}

// ---------- 3b. vn_case_mode ----------

#[test]
fn case_mode_story_walks_and_detective_scores() {
    let dir = scratch("case");
    let mut s = store(&dir);
    let case = json!({"required_facts": ["f1", "f2", "f3"]});
    let story = ok(call(
        &mut s,
        "vn_case_mode",
        json!({"mode": "story", "case": case}),
    ));
    assert_eq!(story["verdict"], "pass");
    assert_eq!(story["solution_walk"], json!(["f1", "f2", "f3"]));
    let solved = ok(call(
        &mut s,
        "vn_case_mode",
        json!({"mode": "detective", "case": case, "deductions": ["f3", "f1", "f2"]}),
    ));
    assert_eq!(solved["verdict"], "pass");
}

#[test]
fn case_mode_detective_catches_planted_missing_fact() {
    // Positive control: the player never deduced f2.
    let dir = scratch("case-bad");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_case_mode",
        json!({
            "mode": "detective",
            "case": {"required_facts": ["f1", "f2"]},
            "deductions": ["f1"]
        }),
    ));
    assert_eq!(out["verdict"], "fail");
    assert_eq!(out["missing_facts"], json!(["f2"]));
}

// ---------- 4a. vn_evidence_present ----------

fn evidence() -> Value {
    json!([{
        "evidence_id": "e1",
        "unlocks_scene": "scene_confession",
        "reactions": {"ada": "Ada pales and looks away."}
    }])
}

#[test]
fn evidence_present_unlocks_above_threshold() {
    let dir = scratch("evidence");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_evidence_present",
        json!({
            "evidence": evidence(),
            "present": {"evidence_id": "e1", "character": "ada"},
            "pressure": 70, "threshold": 50
        }),
    ));
    assert_eq!(out["verdict"], "pass");
    assert_eq!(out["unlocked_scene"], "scene_confession");
    let blocked = ok(call(
        &mut s,
        "vn_evidence_present",
        json!({
            "evidence": evidence(),
            "present": {"evidence_id": "e1", "character": "ada"},
            "pressure": 10, "threshold": 50
        }),
    ));
    assert_eq!(blocked["verdict"], "blocked");
    assert!(blocked["unlocked_scene"].is_null());
}

#[test]
fn evidence_present_refuses_planted_unknown_character_reaction() {
    // Positive control: presenting to a character the clue
    // holds no reaction for must refuse, never improvise.
    let dir = scratch("evidence-bad");
    let mut s = store(&dir);
    let err = call(
        &mut s,
        "vn_evidence_present",
        json!({
            "evidence": evidence(),
            "present": {"evidence_id": "e1", "character": "bob"},
            "pressure": 99, "threshold": 1
        }),
    )
    .unwrap_err();
    assert_eq!(err.code, "vn_refused");
    assert!(err.message.contains("no reaction"), "{}", err.message);
}

// ---------- 4b. vn_deduction_assemble ----------

fn deduction_args() -> Value {
    json!({
        "nodes": [
            {"node_id": "ada", "kind": "person"},
            {"node_id": "fire", "kind": "event"},
            {"node_id": "dock", "kind": "place"}
        ],
        "links": [
            {"from": "ada", "to": "fire"},
            {"from": "fire", "to": "dock"}
        ],
        "proof": ["ada", "fire", "dock"],
        "required_kinds": ["person", "event", "place"]
    })
}

#[test]
fn deduction_assembles_proof_with_vignettes() {
    let dir = scratch("deduction");
    let mut s = store(&dir);
    let out = ok(call(&mut s, "vn_deduction_assemble", deduction_args()));
    assert_eq!(out["verdict"], "pass");
    assert_eq!(out["vignettes"].as_array().unwrap().len(), 2);
    assert_eq!(out["vignettes"][0]["kind_pair"], "person-event");
}

#[test]
fn deduction_catches_planted_unlinked_proof_node() {
    // Positive control: drop the fire->dock link; dock is
    // asserted in the proof but linked to nothing.
    let dir = scratch("deduction-bad");
    let mut s = store(&dir);
    let mut args = deduction_args();
    args["links"] = json!([{"from": "ada", "to": "fire"}]);
    let out = ok(call(&mut s, "vn_deduction_assemble", args));
    assert_eq!(out["verdict"], "fail");
    assert!(
        out["failures"].to_string().contains("not linked"),
        "{}",
        out["failures"]
    );
}

// ---------- 5. vn_relationship_define ----------

#[test]
fn relationship_define_generates_framing_from_the_parameter() {
    let dir = scratch("rel");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_relationship_define",
        json!({
            "relationship": {
                "label": "wife",
                "terms": {"address": "dear wife", "reference": "his wife"}
            },
            "scenes": [
                {"scene_id": "s1", "template": "He turned to his {label}: \"Come here, {address}.\" Everyone knew her as {reference}."}
            ]
        }),
    ));
    assert_eq!(out["verdict"], "pass");
    assert_eq!(
        out["rendered"][0]["framing"],
        "He turned to his wife: \"Come here, dear wife.\" Everyone knew her as his wife."
    );
}

#[test]
fn relationship_define_catches_planted_missing_term() {
    // Positive control: the template uses {address} but
    // the declaration supplies no address term.
    let dir = scratch("rel-bad");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_relationship_define",
        json!({
            "relationship": {"label": "partner", "terms": {}},
            "scenes": [{"scene_id": "s1", "template": "\"Come here, {address}.\""}]
        }),
    ));
    assert_eq!(out["verdict"], "fail");
    assert!(
        out["failures"].to_string().contains("no address term"),
        "{}",
        out["failures"]
    );
}

// ---------- 6. vn_key_phrase_use ----------

fn phrases() -> Value {
    json!([{
        "phrase_id": "p1",
        "phrase": "the bell rings twice",
        "unlocks": {"ada": "line_ada_secret"}
    }])
}

#[test]
fn key_phrase_spends_and_unlocks_the_character_line() {
    let dir = scratch("phrase");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_key_phrase_use",
        json!({
            "phrases": phrases(),
            "inventory": ["p1", "p9"],
            "spent": [],
            "use": {"phrase_id": "p1", "character": "ada"}
        }),
    ));
    assert_eq!(out["verdict"], "pass");
    assert_eq!(out["unlocked_line"], "line_ada_secret");
    assert_eq!(
        out["remaining_inventory"],
        json!(["p9"]),
        "consumable: p1 is spent"
    );
}

#[test]
fn key_phrase_catches_planted_double_spend() {
    // Positive control: the same phrase spent twice.
    let dir = scratch("phrase-bad");
    let mut s = store(&dir);
    let out = ok(call(
        &mut s,
        "vn_key_phrase_use",
        json!({
            "phrases": phrases(),
            "inventory": ["p1"],
            "spent": ["p1"],
            "use": {"phrase_id": "p1", "character": "ada"}
        }),
    ));
    assert_eq!(out["verdict"], "fail");
    assert!(
        out["failures"].to_string().contains("already spent"),
        "{}",
        out["failures"]
    );
}

// ---------- fail-closed ----------

#[test]
fn malformed_input_is_refused_never_a_pass_or_panic() {
    let dir = scratch("malformed");
    let mut s = store(&dir);
    for (tool, args) in [
        (
            "vn_chapter_summary",
            json!({"chapter": 1, "choices": "nope"}),
        ),
        (
            "vn_episode_entry",
            json!({"episodes": [42], "target_episode": "e"}),
        ),
        ("vn_branch_flowchart", json!({"nodes": [null]})),
        ("vn_case_mode", json!({"mode": "hardcore", "case": {}})),
        (
            "vn_evidence_present",
            json!({"evidence": [], "present": {}, "pressure": -1, "threshold": 0}),
        ),
        (
            "vn_deduction_assemble",
            json!({"nodes": [{"node_id": "x", "kind": "idea"}], "proof": []}),
        ),
        (
            "vn_relationship_define",
            json!({"relationship": {}, "scenes": []}),
        ),
        ("vn_key_phrase_use", json!({"phrases": [], "use": {}})),
    ] {
        let err = call(&mut s, tool, args).unwrap_err();
        assert_eq!(err.code, "vn_refused", "{tool} must refuse as vn_refused");
    }
}
