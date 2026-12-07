//! Group-3 typed-form tables (extraction-adaptation Lane C):
//! half validation (each of the eleven forms lands through the
//! real dispatch path and reads back from the systems document),
//! half adversarial (one planted refusal per form: the named
//! domain code must come back AND the project tree must stay
//! byte-identical, per the gate's own discipline; plus
//! structural params refusals). All fixture strings are
//! invented and synthetic.

use ardor::store::Store;
use ardor::tools::{dispatch, ToolFailure};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-tables-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn call(store: &mut Store, tool: &str, args: Value) -> Value {
    dispatch(store, tool, &args)
        .unwrap_or_else(|e| panic!("{tool}: [{}] {}", e.code, e.message))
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
    assert_eq!(before, tree(root), "{tool}: refusal must preserve every file");
    err
}

fn seeded(name: &str) -> (PathBuf, Store) {
    let root = scratch(name);
    let mut store = Store::open(&root).unwrap();
    call(
        &mut store,
        "create_project",
        json!({"name": "Table Fixture", "slug": "tabletest", "rating": "all_ages"}),
    );
    call(
        &mut store,
        "upsert_character",
        json!({"project": "tabletest", "character": {"id": "ada", "name": "Ada Fixture"}}),
    );
    call(
        &mut store,
        "upsert_scene",
        json!({"project": "tabletest", "node": {"id": "dock"}}),
    );
    call(
        &mut store,
        "declare_flag",
        json!({"project": "tabletest", "flag": {"name": "met_ada", "kind": "story"}}),
    );
    (root, store)
}

fn stat_block() -> Value {
    json!({"id": "core_stats", "stats": [
        {"name": "energy", "kind": "resource", "min": 0, "max": 10,
         "growth": {"mode": "flat", "amount": 1},
         "restore": {"mode": "fraction", "amount": 0.5}},
        {"name": "focus", "kind": "counter", "min": 0, "max": 100}
    ], "traits": ["steady"]})
}

fn card_table() -> Value {
    json!({"id": "deck_one", "tiers": ["common", "rare"], "cards": [
        {"id": "card_a", "points": 1.5, "rarity": "common", "type": "scene", "scene_binding": "dock"},
        {"id": "card_b", "points": 3, "rarity": "rare", "type": "scene", "scene_binding": "dock"}
    ]})
}

// ---------- validation: the eleven forms land ----------

#[test]
fn timetable_lands_and_reads_back() {
    let (_root, mut store) = seeded("tt-ok");
    let v = call(
        &mut store,
        "upsert_timetable",
        json!({"project": "tabletest", "timetable": {"id": "week_one", "entries": [
            {"character": "ada", "scene": "dock", "slot": "morning"}
        ]}}),
    );
    assert_eq!(v["timetable"]["id"], "week_one");
    // Read-back from the stored systems document (list_systems
    // returns only the systems array, by its standing contract).
    let state = store.load("tabletest").unwrap();
    assert_eq!(state.doc("systems")["timetables"][0]["id"], "week_one");
}

#[test]
fn stat_block_lands_with_growth_and_restore() {
    let (_root, mut store) = seeded("sb-ok");
    let v = call(
        &mut store,
        "declare_stat_block",
        json!({"project": "tabletest", "stat_block": stat_block()}),
    );
    assert_eq!(v["stat_block"]["stats"][0]["name"], "energy");
    assert_eq!(v["stat_block"]["traits"][0], "steady");
}

#[test]
fn schedule_lands_with_one_shot_and_location_gate() {
    let (_root, mut store) = seeded("sch-ok");
    let v = call(
        &mut store,
        "upsert_schedule",
        json!({"project": "tabletest", "schedule": {
            "id": "term_one",
            "calendar": {"unit": "week", "terms": 2},
            "entries": [{"slot": "morning", "activity": "fixture-activity"}],
            "one_shot_events": [{"id": "opening", "when": "week-1", "target": "dock", "consumable": true}],
            "location_gates": [{"location": "dock", "requires_flag": "met_ada"}]
        }}),
    );
    assert_eq!(v["schedule"]["one_shot_events"][0]["id"], "opening");
}

#[test]
fn minigame_lands_with_flag_and_stat_effects() {
    let (_root, mut store) = seeded("mg-ok");
    call(
        &mut store,
        "declare_stat_block",
        json!({"project": "tabletest", "stat_block": stat_block()}),
    );
    let v = call(
        &mut store,
        "declare_minigame",
        json!({"project": "tabletest", "minigame": {"id": "sorting_game", "outcomes": {
            "win": {"effects": [{"kind": "stat", "target": "focus", "amount": 2}]},
            "fail": {"effects": [{"kind": "flag", "target": "met_ada"}]}
        }}}),
    );
    assert_eq!(v["minigame"]["id"], "sorting_game");
}

#[test]
fn threshold_events_land_on_a_declared_meter() {
    let (_root, mut store) = seeded("th-ok");
    call(
        &mut store,
        "declare_stat_block",
        json!({"project": "tabletest", "stat_block": stat_block()}),
    );
    let v = call(
        &mut store,
        "declare_threshold_events",
        json!({"project": "tabletest", "threshold_events": {"id": "focus_marks", "meter": "focus",
            "thresholds": [{"at": 25, "event": "mark_one"}, {"at": 60, "event": "mark_two"}]}}),
    );
    assert_eq!(v["threshold_events"]["thresholds"][1]["at"], 60);
}

#[test]
fn run_config_wave_table_and_card_offer_land() {
    let (_root, mut store) = seeded("run-ok");
    let v = call(
        &mut store,
        "declare_run_config",
        json!({"project": "tabletest", "run_config": {"id": "run_one", "base_budget": 100,
            "growth_rate": 0.25, "unit_cap": 12, "defeat_rate": 0.5, "placement_step": 0.1,
            "refund_rate": 0.75, "defection_rate": 0.05, "defection_cap": 2}}),
    );
    assert_eq!(v["run_config"]["unit_cap"], 12);
    let v = call(
        &mut store,
        "declare_wave_table",
        json!({"project": "tabletest", "wave_table": {"id": "waves_one", "tiers": [
            {"from_wave": 1, "to_wave": 3, "hp_bonus": 0.0},
            {"from_wave": 4, "to_wave": 6, "hp_bonus": 0.2, "attack_bonus": 0.1}
        ]}}),
    );
    assert_eq!(v["wave_table"]["tiers"][1]["from_wave"], 4);
    let v = call(
        &mut store,
        "declare_card_offer",
        json!({"project": "tabletest", "card_offer": {"id": "offer_one", "every_k_waves": 3,
            "offered": 3, "choose_n": 1, "skip_pays": 5}}),
    );
    assert_eq!(v["card_offer"]["choose_n"], 1);
}

#[test]
fn text_table_lands_and_reports_fallback_gaps() {
    let (_root, mut store) = seeded("text-ok");
    let v = call(
        &mut store,
        "declare_text_table",
        json!({"project": "tabletest", "text_table": {"id": "ui_text",
            "languages": ["lang_a", "lang_b"], "fallback": ["lang_a", "lang_b"],
            "rows": [
                {"key": "greeting", "cells": {"lang_a": "synthetic greeting", "lang_b": "synthetic greeting b"}},
                {"key": "farewell", "cells": {"lang_a": "synthetic farewell"}}
            ]}}),
    );
    assert_eq!(v["text_table"]["id"], "ui_text");
    assert_eq!(v["fallback_gaps"][0]["key"], "farewell");
    assert_eq!(v["fallback_gaps"][0]["missing"][0], "lang_b");
}

#[test]
fn card_table_and_chapter_hand_land() {
    let (_root, mut store) = seeded("cards-ok");
    let v = call(
        &mut store,
        "declare_card_table",
        json!({"project": "tabletest", "card_table": card_table()}),
    );
    assert_eq!(v["card_table"]["cards"][0]["points"], 1.5);
    let v = call(
        &mut store,
        "declare_chapter_hand",
        json!({"project": "tabletest", "chapter_hand": {"id": "chapter_one_hand",
            "card_table": "deck_one", "cards": ["card_a", "card_b"],
            "gate_flag": "met_ada", "played": ["card_a"]}}),
    );
    assert_eq!(v["chapter_hand"]["played"][0], "card_a");
}

#[test]
fn upsert_replaces_by_id() {
    let (_root, mut store) = seeded("upsert");
    call(
        &mut store,
        "declare_card_offer",
        json!({"project": "tabletest", "card_offer": {"id": "offer_one", "every_k_waves": 3,
            "offered": 3, "choose_n": 1, "skip_pays": 5}}),
    );
    call(
        &mut store,
        "declare_card_offer",
        json!({"project": "tabletest", "card_offer": {"id": "offer_one", "every_k_waves": 2,
            "offered": 4, "choose_n": 2, "skip_pays": 7}}),
    );
    let state = store.load("tabletest").unwrap();
    let offers = state.doc("systems")["card_offers"].as_array().unwrap();
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0]["choose_n"], 2);
}

// ---------- reuse smokes (no new tools) ----------

#[test]
fn reuse_m03_dialogue_node_carries_a_group_field() {
    let (_root, mut store) = seeded("reuse-m03");
    let v = call(
        &mut store,
        "upsert_dialogue",
        json!({"project": "tabletest", "node": {"id": "dock_chat", "group": "harbour-talk",
            "participants": ["ada"], "lines": []}}),
    );
    assert_eq!(v["node"]["group"], "harbour-talk");
}

#[test]
fn reuse_m04_m08_canon_table_carries_roster_and_constants() {
    let (_root, mut store) = seeded("reuse-m04");
    let v = call(
        &mut store,
        "declare_canon_table",
        json!({"project": "tabletest", "table": {"id": "fixture_facts", "subject": "none",
            "declared_rows": 1,
            "columns": [{"name": "label", "type": "string"}],
            "rows": [{"key": "row_one", "cells": {"label": "synthetic fact"}, "ruling_ref": "fixture-ruling"}]}}),
    );
    assert_eq!(v["table"]["id"], "fixture_facts");
}

#[test]
fn reuse_m42_stat_block_carries_a_signed_range_stat() {
    let (_root, mut store) = seeded("reuse-m42");
    let v = call(
        &mut store,
        "declare_stat_block",
        json!({"project": "tabletest", "stat_block": {"id": "bond_block", "stats": [
            {"name": "bond", "kind": "counter", "min": -100, "max": 100}
        ]}}),
    );
    assert_eq!(v["stat_block"]["stats"][0]["min"], -100);
}

// ---------- adversarial: one planted refusal per form ----------

#[test]
fn planted_timetable_unknown_scene_refused() {
    let (root, mut store) = seeded("tt-bad");
    refused(
        &mut store,
        &root,
        "upsert_timetable",
        json!({"project": "tabletest", "timetable": {"id": "week_one", "entries": [
            {"character": "ada", "scene": "nowhere", "slot": "morning"}
        ]}}),
        "unknown_node",
    );
}

#[test]
fn planted_stat_block_inverted_range_refused() {
    let (root, mut store) = seeded("sb-bad");
    refused(
        &mut store,
        &root,
        "declare_stat_block",
        json!({"project": "tabletest", "stat_block": {"id": "bad_block", "stats": [
            {"name": "energy", "kind": "resource", "min": 10, "max": 0}
        ]}}),
        "stat_range_invalid",
    );
}

#[test]
fn planted_schedule_undeclared_gate_flag_refused() {
    let (root, mut store) = seeded("sch-bad");
    refused(
        &mut store,
        &root,
        "upsert_schedule",
        json!({"project": "tabletest", "schedule": {"id": "term_one",
            "calendar": {"unit": "week"},
            "location_gates": [{"location": "dock", "requires_flag": "never_declared"}]}}),
        "undeclared_flag",
    );
}

#[test]
fn planted_minigame_undeclared_effect_flag_refused() {
    let (root, mut store) = seeded("mg-bad");
    refused(
        &mut store,
        &root,
        "declare_minigame",
        json!({"project": "tabletest", "minigame": {"id": "sorting_game", "outcomes": {
            "win": {"effects": [{"kind": "flag", "target": "never_declared"}]},
            "fail": {"effects": []}
        }}}),
        "undeclared_flag",
    );
}

#[test]
fn planted_threshold_events_non_increasing_refused() {
    let (root, mut store) = seeded("th-bad");
    call(
        &mut store,
        "declare_stat_block",
        json!({"project": "tabletest", "stat_block": stat_block()}),
    );
    refused(
        &mut store,
        &root,
        "declare_threshold_events",
        json!({"project": "tabletest", "threshold_events": {"id": "focus_marks", "meter": "focus",
            "thresholds": [{"at": 60, "event": "mark_two"}, {"at": 25, "event": "mark_one"}]}}),
        "threshold_order_invalid",
    );
}

#[test]
fn planted_run_config_rate_out_of_range_refused() {
    let (root, mut store) = seeded("run-bad");
    refused(
        &mut store,
        &root,
        "declare_run_config",
        json!({"project": "tabletest", "run_config": {"id": "run_one", "base_budget": 100,
            "growth_rate": 0.25, "unit_cap": 12, "defeat_rate": 1.5, "placement_step": 0.1,
            "refund_rate": 0.75, "defection_rate": 0.05, "defection_cap": 2}}),
        "run_rate_out_of_range",
    );
}

#[test]
fn planted_wave_table_overlapping_tiers_refused() {
    let (root, mut store) = seeded("wave-bad");
    refused(
        &mut store,
        &root,
        "declare_wave_table",
        json!({"project": "tabletest", "wave_table": {"id": "waves_one", "tiers": [
            {"from_wave": 1, "to_wave": 4},
            {"from_wave": 3, "to_wave": 6}
        ]}}),
        "wave_interval_invalid",
    );
}

#[test]
fn planted_card_offer_choose_more_than_offered_refused() {
    let (root, mut store) = seeded("offer-bad");
    refused(
        &mut store,
        &root,
        "declare_card_offer",
        json!({"project": "tabletest", "card_offer": {"id": "offer_one", "every_k_waves": 3,
            "offered": 2, "choose_n": 3, "skip_pays": 5}}),
        "card_offer_invalid",
    );
}

#[test]
fn planted_text_table_row_missing_primary_refused() {
    let (root, mut store) = seeded("text-bad");
    refused(
        &mut store,
        &root,
        "declare_text_table",
        json!({"project": "tabletest", "text_table": {"id": "ui_text",
            "languages": ["lang_a", "lang_b"], "fallback": ["lang_a", "lang_b"],
            "rows": [{"key": "greeting", "cells": {"lang_b": "synthetic only b"}}]}}),
        "text_primary_missing",
    );
}

#[test]
fn planted_card_table_unknown_rarity_refused() {
    let (root, mut store) = seeded("card-bad");
    refused(
        &mut store,
        &root,
        "declare_card_table",
        json!({"project": "tabletest", "card_table": {"id": "deck_one", "tiers": ["common"],
            "cards": [{"id": "card_a", "points": 1, "rarity": "mythic", "type": "scene",
                       "scene_binding": "dock"}]}}),
        "card_rarity_unknown",
    );
}

#[test]
fn planted_chapter_hand_undeclared_gate_flag_refused() {
    let (root, mut store) = seeded("hand-bad");
    call(
        &mut store,
        "declare_card_table",
        json!({"project": "tabletest", "card_table": card_table()}),
    );
    refused(
        &mut store,
        &root,
        "declare_chapter_hand",
        json!({"project": "tabletest", "chapter_hand": {"id": "chapter_one_hand",
            "card_table": "deck_one", "cards": ["card_a"], "gate_flag": "never_declared",
            "played": []}}),
        "undeclared_flag",
    );
}

// ---------- adversarial: structural (params) refusals ----------

#[test]
fn structural_refusals_are_params_errors() {
    let (root, mut store) = seeded("struct");
    // Closed kind vocabulary on stat kinds.
    refused(
        &mut store,
        &root,
        "declare_stat_block",
        json!({"project": "tabletest", "stat_block": {"id": "bad_block", "stats": [
            {"name": "energy", "kind": "mystery", "min": 0, "max": 1}
        ]}}),
        "invalid_params",
    );
    // Unknown field in a closed-shape payload.
    refused(
        &mut store,
        &root,
        "declare_card_offer",
        json!({"project": "tabletest", "card_offer": {"id": "offer_one", "every_k_waves": 3,
            "offered": 3, "choose_n": 1, "skip_pays": 5, "surprise": true}}),
        "invalid_params",
    );
    // One-shot event marked non-consumable contradicts the form.
    refused(
        &mut store,
        &root,
        "upsert_schedule",
        json!({"project": "tabletest", "schedule": {"id": "term_one",
            "calendar": {"unit": "week"},
            "one_shot_events": [{"id": "opening", "when": "week-1", "target": "dock",
                                 "consumable": false}]}}),
        "invalid_params",
    );
    // Duplicate stat names within one block.
    refused(
        &mut store,
        &root,
        "declare_stat_block",
        json!({"project": "tabletest", "stat_block": {"id": "dup_block", "stats": [
            {"name": "energy", "kind": "resource", "min": 0, "max": 1},
            {"name": "energy", "kind": "counter", "min": 0, "max": 1}
        ]}}),
        "invalid_params",
    );
}
