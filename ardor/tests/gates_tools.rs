//! Group-3 typed-form gates & galleries (extraction-adaptation
//! Lane E): half validation (each of the five forms lands
//! through the real dispatch path and reads back from the
//! systems document), half adversarial (planted refusals: the
//! named domain code must come back AND the project tree must
//! stay byte-identical, per the gate's own discipline; plus
//! structural params refusals). The programme's two named
//! controls are here: an unlock chain with a missing
//! intermediate key, and a gallery condition naming an
//! undeclared state field. All fixture strings are invented
//! and synthetic; all dates are synthetic.

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-gates-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn call(store: &mut Store, tool: &str, args: Value) -> Value {
    dispatch(store, tool, &args).unwrap_or_else(|e| panic!("{tool}: [{}] {}", e.code, e.message))
}

fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            out.extend(tree(&p));
        } else {
            out.insert(p.clone(), std::fs::read(p).unwrap());
        }
    }
    out
}

/// A refused write: the named code comes back and every file in
/// the project tree is byte-identical afterwards.
fn refused(store: &mut Store, root: &Path, tool: &str, args: Value, code: &str) -> ToolFailure {
    let before = tree(root);
    let err = dispatch(store, tool, &args).expect_err("planted payload must be refused");
    assert_eq!(err.code, code, "{tool}: {}", err.message);
    assert_eq!(
        before,
        tree(root),
        "{tool}: refusal must preserve every file"
    );
    err
}

fn seeded(name: &str) -> (PathBuf, Store) {
    let root = scratch(name);
    let mut store = Store::open(&root).unwrap();
    call(
        &mut store,
        "create_project",
        json!({"name": "Gate Fixture", "slug": "gatetest", "rating": "all_ages"}),
    );
    call(
        &mut store,
        "upsert_character",
        json!({"project": "gatetest", "character": {"id": "ada", "name": "Ada Fixture"}}),
    );
    call(
        &mut store,
        "upsert_scene",
        json!({"project": "gatetest", "node": {"id": "dock"}}),
    );
    call(
        &mut store,
        "upsert_scene",
        json!({"project": "gatetest", "node": {"id": "pier"}}),
    );
    for flag in ["met_ada", "lock_main", "key_one", "key_two"] {
        call(
            &mut store,
            "declare_flag",
            json!({"project": "gatetest", "flag": {"name": flag, "kind": "story"}}),
        );
    }
    call(
        &mut store,
        "declare_stat_block",
        json!({"project": "gatetest", "stat_block": {"id": "core_stats", "stats": [
            {"name": "energy", "kind": "resource", "min": 0, "max": 10},
            {"name": "level", "kind": "counter", "min": 0, "max": 99}
        ]}}),
    );
    (root, store)
}

fn unlock_gate() -> Value {
    json!({"id": "harbour_gate", "subjects": ["exhibit_a", "exhibit_b"], "conditions": [
        {"field": "met_ada", "op": "is_true"},
        {"field": "energy", "op": "at_least", "value": 3}
    ]})
}

// ---------- validation: the five forms land ----------

#[test]
fn unlock_gate_lands_and_reads_back() {
    let (_root, mut store) = seeded("ug-ok");
    let v = call(
        &mut store,
        "declare_unlock_gate",
        json!({"project": "gatetest", "unlock_gate": unlock_gate()}),
    );
    assert_eq!(v["unlock_gate"]["id"], "harbour_gate");
    assert_eq!(v["unlock_gate"]["subjects"][1], "exhibit_b");
    let state = store.load("gatetest").unwrap();
    assert_eq!(
        state.doc("systems")["unlock_gates"][0]["id"],
        "harbour_gate"
    );
}

#[test]
fn unlock_gate_upsert_replaces() {
    let (_root, mut store) = seeded("ug-replace");
    call(
        &mut store,
        "declare_unlock_gate",
        json!({"project": "gatetest", "unlock_gate": unlock_gate()}),
    );
    let mut changed = unlock_gate();
    changed["subjects"] = json!(["exhibit_c"]);
    let v = call(
        &mut store,
        "declare_unlock_gate",
        json!({"project": "gatetest", "unlock_gate": changed}),
    );
    assert_eq!(v["unlock_gate"]["subjects"][0], "exhibit_c");
    let state = store.load("gatetest").unwrap();
    assert_eq!(
        state.doc("systems")["unlock_gates"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn gallery_lands_composing_the_gate() {
    let (_root, mut store) = seeded("gal-ok");
    call(
        &mut store,
        "declare_unlock_gate",
        json!({"project": "gatetest", "unlock_gate": unlock_gate()}),
    );
    let v = call(
        &mut store,
        "declare_gallery",
        json!({"project": "gatetest", "gallery": {"id": "harbour_gallery", "gate": "harbour_gate", "entries": [
            {"id": "entry_one", "conditions": [{"field": "level", "op": "at_least", "value": 2}]},
            {"id": "entry_two", "conditions": [{"field": "met_ada", "op": "is_false"}]}
        ]}}),
    );
    assert_eq!(v["gallery"]["entries"][0]["id"], "entry_one");
    let state = store.load("gatetest").unwrap();
    assert_eq!(state.doc("systems")["galleries"][0]["gate"], "harbour_gate");
}

#[test]
fn gallery_entry_with_no_conditions_lands() {
    let (_root, mut store) = seeded("gal-open");
    let v = call(
        &mut store,
        "declare_gallery",
        json!({"project": "gatetest", "gallery": {"id": "open_gallery", "entries": [
            {"id": "entry_open", "conditions": []}
        ]}}),
    );
    assert_eq!(v["gallery"]["id"], "open_gallery");
}

#[test]
fn unlock_chain_lands_with_destinations() {
    let (_root, mut store) = seeded("chain-ok");
    let v = call(
        &mut store,
        "declare_unlock_chain",
        json!({"project": "gatetest", "unlock_chain": {"id": "rush_one", "lock_key": "lock_main", "stages": [
            {"id": "stage_one", "unlock_key": "key_one", "destination": "dock"},
            {"id": "stage_two", "unlock_key": "key_two", "destination": "pier"}
        ]}}),
    );
    assert_eq!(v["unlock_chain"]["stages"][1]["destination"], "pier");
    let state = store.load("gatetest").unwrap();
    assert_eq!(
        state.doc("systems")["unlock_chains"][0]["lock_key"],
        "lock_main"
    );
}

#[test]
fn unlock_chain_lands_composing_a_gate_without_destinations() {
    let (_root, mut store) = seeded("chain-gate");
    call(
        &mut store,
        "declare_unlock_gate",
        json!({"project": "gatetest", "unlock_gate": unlock_gate()}),
    );
    let v = call(
        &mut store,
        "declare_unlock_chain",
        json!({"project": "gatetest", "unlock_chain": {"id": "rush_two", "lock_key": "lock_main", "gate": "harbour_gate", "stages": [
            {"id": "stage_one", "unlock_key": "key_one"},
            {"id": "stage_two", "unlock_key": "key_two"}
        ]}}),
    );
    assert_eq!(v["unlock_chain"]["gate"], "harbour_gate");
}

#[test]
fn age_gate_lands_with_explicit_birthdate() {
    let (_root, mut store) = seeded("age-ok");
    let v = call(
        &mut store,
        "declare_age_gate",
        json!({"project": "gatetest", "age_gate": {"id": "ada_gate", "character": "ada",
            "birthdate": "1990-05-17", "min_age": 21, "as_of": "2024-06-01"}}),
    );
    assert_eq!(v["age_gate"]["birthdate"], "1990-05-17");
    assert_eq!(v["age_gate"]["min_age"], 21);
    let state = store.load("gatetest").unwrap();
    assert_eq!(state.doc("systems")["age_gates"][0]["character"], "ada");
}

#[test]
fn age_gate_defaults_birthdate_to_as_of_minus_21_years() {
    let (_root, mut store) = seeded("age-default");
    let v = call(
        &mut store,
        "declare_age_gate",
        json!({"project": "gatetest", "age_gate": {"id": "ada_gate", "character": "ada",
            "as_of": "2024-06-01"}}),
    );
    // The M-37 default: today (here as_of) minus 21 years.
    assert_eq!(v["age_gate"]["birthdate"], "2003-06-01");
    assert_eq!(v["age_gate"]["min_age"], 21);
    assert_eq!(v["age_gate"]["as_of"], "2024-06-01");
}

#[test]
fn age_gate_accepts_a_leap_day_birthdate() {
    let (_root, mut store) = seeded("age-leap");
    let v = call(
        &mut store,
        "declare_age_gate",
        json!({"project": "gatetest", "age_gate": {"id": "ada_gate", "character": "ada",
            "birthdate": "2000-02-29", "min_age": 21, "as_of": "2021-03-01"}}),
    );
    assert_eq!(v["age_gate"]["birthdate"], "2000-02-29");
}

#[test]
fn age_gate_at_the_18_floor_lands() {
    let (_root, mut store) = seeded("age-floor");
    let v = call(
        &mut store,
        "declare_age_gate",
        json!({"project": "gatetest", "age_gate": {"id": "ada_gate", "character": "ada",
            "birthdate": "2006-04-02", "min_age": 18, "as_of": "2024-04-02"}}),
    );
    assert_eq!(v["age_gate"]["min_age"], 18);
}

#[test]
fn stage_gate_lands_and_reads_back() {
    let (_root, mut store) = seeded("stage-ok");
    let v = call(
        &mut store,
        "declare_stage_gate",
        json!({"project": "gatetest", "stage_gate": {"id": "ada_stages", "character": "ada",
        "level_stat": "level", "stages": [
            {"min_level": 0, "stage": "dock"},
            {"min_level": 5, "stage": "pier"}
        ]}}),
    );
    assert_eq!(v["stage_gate"]["stages"][1]["stage"], "pier");
    let state = store.load("gatetest").unwrap();
    assert_eq!(state.doc("systems")["stage_gates"][0]["id"], "ada_stages");
}

// ---------- adversarial: planted refusals ----------

#[test]
fn unlock_gate_condition_on_undeclared_field_is_refused() {
    let (root, mut store) = seeded("ug-undeclared");
    let mut bad = unlock_gate();
    bad["conditions"] = json!([{"field": "never_declared", "op": "is_true"}]);
    refused(
        &mut store,
        &root,
        "declare_unlock_gate",
        json!({"project": "gatetest", "unlock_gate": bad}),
        "undeclared_state_field",
    );
}

#[test]
fn unlock_gate_numeric_op_on_a_flag_is_refused() {
    let (root, mut store) = seeded("ug-op");
    let mut bad = unlock_gate();
    bad["conditions"] = json!([{"field": "met_ada", "op": "at_least", "value": 1}]);
    refused(
        &mut store,
        &root,
        "declare_unlock_gate",
        json!({"project": "gatetest", "unlock_gate": bad}),
        "condition_op_invalid",
    );
}

/// The programme's named control: a gallery condition naming
/// an undeclared state field must be refused.
#[test]
fn gallery_condition_on_undeclared_field_is_refused() {
    let (root, mut store) = seeded("gal-undeclared");
    refused(
        &mut store,
        &root,
        "declare_gallery",
        json!({"project": "gatetest", "gallery": {"id": "bad_gallery", "entries": [
            {"id": "entry_one", "conditions": [{"field": "ghost_field", "op": "is_true"}]}
        ]}}),
        "undeclared_state_field",
    );
}

#[test]
fn gallery_composing_an_undeclared_gate_is_refused() {
    let (root, mut store) = seeded("gal-gate");
    refused(
        &mut store,
        &root,
        "declare_gallery",
        json!({"project": "gatetest", "gallery": {"id": "bad_gallery", "gate": "no_such_gate", "entries": [
            {"id": "entry_one", "conditions": []}
        ]}}),
        "unknown_unlock_gate",
    );
}

/// The programme's named control: an unlock chain with a
/// missing intermediate key must be refused.
#[test]
fn unlock_chain_with_a_missing_intermediate_key_is_refused() {
    let (root, mut store) = seeded("chain-missing");
    refused(
        &mut store,
        &root,
        "declare_unlock_chain",
        json!({"project": "gatetest", "unlock_chain": {"id": "rush_bad", "lock_key": "lock_main", "stages": [
            {"id": "stage_one", "unlock_key": "key_one", "destination": "dock"},
            {"id": "stage_two", "unlock_key": "key_never_declared", "destination": "pier"},
            {"id": "stage_three", "unlock_key": "key_two"}
        ]}}),
        "chain_key_missing",
    );
}

#[test]
fn unlock_chain_with_an_undeclared_lock_key_is_refused() {
    let (root, mut store) = seeded("chain-lock");
    refused(
        &mut store,
        &root,
        "declare_unlock_chain",
        json!({"project": "gatetest", "unlock_chain": {"id": "rush_bad", "lock_key": "lock_never_declared", "stages": [
            {"id": "stage_one", "unlock_key": "key_one"},
            {"id": "stage_two", "unlock_key": "key_two"}
        ]}}),
        "chain_key_missing",
    );
}

#[test]
fn unlock_chain_destination_must_resolve() {
    let (root, mut store) = seeded("chain-dest");
    refused(
        &mut store,
        &root,
        "declare_unlock_chain",
        json!({"project": "gatetest", "unlock_chain": {"id": "rush_bad", "lock_key": "lock_main", "stages": [
            {"id": "stage_one", "unlock_key": "key_one", "destination": "nowhere"},
            {"id": "stage_two", "unlock_key": "key_two"}
        ]}}),
        "unknown_node",
    );
}

#[test]
fn age_gate_below_the_18_floor_is_refused() {
    let (root, mut store) = seeded("age-floor-bad");
    refused(
        &mut store,
        &root,
        "declare_age_gate",
        json!({"project": "gatetest", "age_gate": {"id": "ada_gate", "character": "ada",
            "birthdate": "1990-05-17", "min_age": 16, "as_of": "2024-06-01"}}),
        "age_floor_below_minimum",
    );
}

#[test]
fn age_gate_with_a_nonexistent_birthdate_is_refused() {
    let (root, mut store) = seeded("age-nodate");
    refused(
        &mut store,
        &root,
        "declare_age_gate",
        // 2001 was not a leap year: Feb 29 does not exist.
        json!({"project": "gatetest", "age_gate": {"id": "ada_gate", "character": "ada",
            "birthdate": "2001-02-29", "min_age": 21, "as_of": "2024-06-01"}}),
        "birthdate_invalid",
    );
}

#[test]
fn age_gate_for_an_underage_character_is_refused() {
    let (root, mut store) = seeded("age-under");
    refused(
        &mut store,
        &root,
        "declare_age_gate",
        json!({"project": "gatetest", "age_gate": {"id": "ada_gate", "character": "ada",
            "birthdate": "2005-01-15", "min_age": 21, "as_of": "2024-06-01"}}),
        "age_below_gate",
    );
}

#[test]
fn stage_gate_with_non_increasing_levels_is_refused() {
    let (root, mut store) = seeded("stage-order");
    refused(
        &mut store,
        &root,
        "declare_stage_gate",
        json!({"project": "gatetest", "stage_gate": {"id": "ada_stages", "character": "ada",
        "level_stat": "level", "stages": [
            {"min_level": 5, "stage": "dock"},
            {"min_level": 5, "stage": "pier"}
        ]}}),
        "stage_order_invalid",
    );
}

#[test]
fn stage_gate_for_an_unknown_character_is_refused() {
    let (root, mut store) = seeded("stage-char");
    refused(
        &mut store,
        &root,
        "declare_stage_gate",
        json!({"project": "gatetest", "stage_gate": {"id": "ghost_stages", "character": "ghost",
        "level_stat": "level", "stages": [
            {"min_level": 0, "stage": "dock"}
        ]}}),
        "unknown_character",
    );
}

#[test]
fn structural_refusals_are_params_errors() {
    let (root, mut store) = seeded("structural");
    // Unknown field on the gate payload.
    let mut bad = unlock_gate();
    bad["surprise"] = json!(true);
    refused(
        &mut store,
        &root,
        "declare_unlock_gate",
        json!({"project": "gatetest", "unlock_gate": bad}),
        "invalid_params",
    );
    // A one-stage chain is not a chain.
    refused(
        &mut store,
        &root,
        "declare_unlock_chain",
        json!({"project": "gatetest", "unlock_chain": {"id": "rush_bad", "lock_key": "lock_main", "stages": [
            {"id": "stage_one", "unlock_key": "key_one"}
        ]}}),
        "invalid_params",
    );
    // A malformed date shape never reaches the calendar check.
    refused(
        &mut store,
        &root,
        "declare_age_gate",
        json!({"project": "gatetest", "age_gate": {"id": "ada_gate", "character": "ada",
            "birthdate": "17/05/1990", "as_of": "2024-06-01"}}),
        "invalid_params",
    );
    // A flag condition carrying a numeric value is structural.
    refused(
        &mut store,
        &root,
        "declare_gallery",
        json!({"project": "gatetest", "gallery": {"id": "bad_gallery", "entries": [
            {"id": "entry_one", "conditions": [{"field": "met_ada", "op": "is_true", "value": 1}]}
        ]}}),
        "invalid_params",
    );
}
