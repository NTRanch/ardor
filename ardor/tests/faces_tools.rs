//! Typed-form faces (extraction-adaptation Lane F): half
//! validation (each form lands through the real dispatch path
//! and reads back from its document), half adversarial (planted
//! refusals: the named domain code must come back AND the
//! project tree must stay byte-identical). The battle/1 and
//! scheduler/1 conformance halves use the specs' own synthetic
//! fixtures as inputs and the specs' planted controls as
//! refusals. All other fixture strings are invented and
//! synthetic.

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-faces-{name}-{}", std::process::id()));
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
        json!({"name": "Face Fixture", "slug": "facetest", "rating": "all_ages"}),
    );
    call(
        &mut store,
        "upsert_character",
        json!({"project": "facetest", "character": {"id": "ada", "name": "Ada Fixture"}}),
    );
    for node in ["dock", "pier"] {
        call(
            &mut store,
            "upsert_scene",
            json!({"project": "facetest", "node": {"id": node}}),
        );
    }
    for flag in ["met_ada", "work_ready"] {
        call(
            &mut store,
            "declare_flag",
            json!({"project": "facetest", "flag": {"name": flag, "kind": "story"}}),
        );
    }
    (root, store)
}

// ---------- battle/1 fixture payloads (the spec's own synthetic set) ----------

fn difficulty_fixture() -> Value {
    json!({"id": "difficulty_main", "rows": [
        {"combined_milli": 1320, "fixes": {"attack_rate_milli": 1000, "damage_milli": 1100, "hp_milli": 1200}, "id": "diff_alpha"},
        {"combined_milli": 900, "fixes": {"attack_rate_milli": 1250, "damage_milli": 900, "hp_milli": 800}, "id": "diff_beta"},
        {"combined_milli": 1000, "fixes": {"attack_rate_milli": 1000, "damage_milli": 1000, "hp_milli": 1000}, "id": "diff_gamma"}
    ]})
}

fn skill_fixture() -> Value {
    json!({"id": "skill_main", "rows": [
        {"cast_time_ticks": 2, "cooldown_ticks": 3, "cost_amount": 10, "cost_type": "sp", "id": "skill_alpha", "need_time_ticks": 1, "range": 2},
        {"cast_time_ticks": 0, "cooldown_ticks": 0, "cost_amount": 5, "cost_type": "hp", "id": "skill_beta", "need_time_ticks": 0, "range": 1},
        {"cast_time_ticks": 5, "cooldown_ticks": 8, "cost_amount": 0, "cost_type": "none", "id": "skill_gamma", "need_time_ticks": 3, "range": 4}
    ]})
}

fn buff_fixture() -> Value {
    json!({"id": "buff_main", "rows": [
        {"absorb": {"user_alpha": {"hp": 10}}, "blocked_buff_id": "buff_beta", "id": "buff_alpha", "max_stack": 3, "per_stack": {"discipline_percent": 2, "hp_percent": 5, "hp_recovery": 1, "sp_percent": 0}, "required_buff_id": null, "series_id": "series_alpha", "tick_timepoint": "begin_turn", "trigger_timepoint": "on_apply"},
        {"absorb": null, "blocked_buff_id": null, "id": "buff_beta", "max_stack": 2, "per_stack": {"hp_percent": -3}, "required_buff_id": "buff_alpha", "series_id": "series_beta", "tick_timepoint": "end_turn", "trigger_timepoint": "on_hit"}
    ]})
}

fn seed_battle(store: &mut Store) {
    call(
        store,
        "declare_skill_table",
        json!({"project": "facetest", "skill_table": skill_fixture()}),
    );
    call(
        store,
        "declare_buff_table",
        json!({"project": "facetest", "buff_table": buff_fixture()}),
    );
}

// ---------- validation: battle faces over the spec fixtures ----------

#[test]
fn battle_fixtures_land_and_read_back() {
    let (_root, mut store) = seeded("battle-ok");
    let v = call(
        &mut store,
        "declare_difficulty_table",
        json!({"project": "facetest", "difficulty_table": difficulty_fixture()}),
    );
    assert_eq!(v["difficulty_table"]["rows"][1]["id"], "diff_beta");
    seed_battle(&mut store);
    let v = call(
        &mut store,
        "declare_combo_table",
        json!({"project": "facetest", "combo_table": {"id": "combo_main", "rows": [
            {"id": "combo_alpha", "steps": [
                {"skill_id": "skill_alpha", "window_end_tick": 10, "window_start_tick": 0},
                {"skill_id": "skill_beta", "window_end_tick": 25, "window_start_tick": 11},
                {"skill_id": "skill_gamma", "window_end_tick": 40, "window_start_tick": 26}
            ]}
        ]}}),
    );
    assert_eq!(
        v["combo_table"]["rows"][0]["steps"][2]["skill_id"],
        "skill_gamma"
    );
    let v = call(
        &mut store,
        "declare_effect_table",
        json!({"project": "facetest", "effect_table": {"id": "effect_main", "rows": [
            {"buff_id": "buff_alpha", "id": "elite_alpha", "stack": 2},
            {"buff_id": "buff_beta", "id": "elite_beta", "stack": 1}
        ]}}),
    );
    assert_eq!(v["effect_table"]["rows"][0]["stack"], 2);
    let v = call(
        &mut store,
        "declare_battle_table",
        json!({"project": "facetest", "battle_table": {
            "id": "battle_main", "cast_ref": "shared_cast", "economy_ref": "shared_economy",
            "entry_currency": "coin_alpha", "reward_currency": "coin_alpha",
            "shares_cast": true, "shares_economy": true,
            "phase_order": ["begin_turn", "pre_handle", "handle", "judge", "end_turn"],
            "judge_removal_before_verdict": true
        }}),
    );
    assert_eq!(v["battle_table"]["cast_ref"], "shared_cast");
    let v = call(
        &mut store,
        "declare_enemy_table",
        json!({"project": "facetest", "enemy_table": {"id": "enemy_main", "rows": [
            {"damage": 12, "hit_stun_frames": 6, "id": "frame_alpha", "invincibility_frames": 20, "knockback_milli": 1500},
            {"damage": 30, "hit_stun_frames": 12, "id": "frame_beta", "invincibility_frames": 45, "knockback_milli": 4000},
            {"damage": 0, "hit_stun_frames": 0, "id": "frame_zero", "invincibility_frames": 0, "knockback_milli": 0}
        ]}}),
    );
    assert_eq!(v["enemy_table"]["rows"][2]["id"], "frame_zero");
    let state = store.load("facetest").unwrap();
    assert_eq!(
        state.doc("systems")["difficulty_tables"][0]["id"],
        "difficulty_main"
    );
    assert_eq!(
        state.doc("systems")["buff_tables"][0]["rows"][0]["series_id"],
        "series_alpha"
    );
}

#[test]
fn stat_block_percent_extension_derives_total_and_cases_land() {
    let (_root, mut store) = seeded("m27-ok");
    // The spec's statblock_cases fixture rows ride as the
    // block's cases; case_alpha must satisfy the §7 algebra
    // (discipline NOT rescaled on increase) and case_beta the
    // clamp on decrease.
    let v = call(
        &mut store,
        "declare_stat_block",
        json!({"project": "facetest", "stat_block": {
            "id": "percent_block",
            "stats": [
                {"name": "vigor", "kind": "resource", "min": 0, "max": 200,
                 "percent": {"upgraded_percent": 30, "buffed_percent": 20}}
            ],
            "cases": [
                {"after_total_percent": {"discipline": 50, "hp": 50, "sp": 50},
                 "before": {"base_max": {"discipline": 50, "hp": 200, "sp": 100},
                            "current": {"discipline": 25, "hp": 100, "sp": 50},
                            "total_percent": {"discipline": 0, "hp": 0, "sp": 0}},
                 "expected_current": {"discipline": 25, "hp": 150, "sp": 75}, "id": "case_alpha"},
                {"after_total_percent": {"discipline": 0, "hp": 0, "sp": 0},
                 "before": {"base_max": {"discipline": 50, "hp": 200, "sp": 100},
                            "current": {"discipline": 40, "hp": 290, "sp": 90},
                            "total_percent": {"discipline": 0, "hp": 50, "sp": 0}},
                 "expected_current": {"discipline": 40, "hp": 200, "sp": 90}, "id": "case_beta"}
            ]
        }}),
    );
    assert_eq!(v["stat_block"]["stats"][0]["total_percent"], 50);
    assert_eq!(
        v["stat_block"]["stats"][0]["percent"]["upgraded_percent"],
        30
    );
}

// ---------- validation: scheduler faces over the spec fixtures ----------

fn timeline_fixture() -> Value {
    // scheduler/1 schedule_alpha + fan_buff + eval_cases +
    // buff_cases fixtures, composed into one declaration.
    json!({"id": "timeline_main",
        "tracks": [
            {"cooldown_ticks": 0, "events": [
                {"event_id": "evt_alpha", "tick": 0, "value": 10},
                {"event_id": "evt_beta", "tick": 5, "value": 20},
                {"event_id": "evt_gamma", "tick": 9, "value": 30}], "track_id": "track_alpha"},
            {"cooldown_ticks": 4, "events": [
                {"event_id": "evt_delta", "tick": 2, "value": 40},
                {"event_id": "evt_epsilon", "tick": 6, "value": 50},
                {"event_id": "evt_zeta", "tick": 12, "value": 60}], "track_id": "track_beta"}
        ],
        "fan_buffs": [
            {"base_milli": 1000, "cap_milli": 3000, "id": "buff_alpha", "max_fans": 12, "per_fan_milli": 250},
            {"base_milli": 500, "cap_milli": 2000, "id": "buff_beta", "max_fans": 10, "per_fan_milli": 100}
        ],
        "eval_cases": [
            {"expected_fired": ["evt_alpha", "evt_delta", "evt_beta", "evt_epsilon"], "id": "case_alpha", "until_tick": 6},
            {"expected_fired": ["evt_delta", "evt_epsilon", "evt_zeta"], "id": "case_beta", "tracks": ["track_beta"], "until_tick": 12},
            {"expected_fired": ["evt_alpha"], "id": "case_gamma", "until_tick": 0}
        ],
        "buff_cases": [
            {"buff_id": "buff_alpha", "expected_milli": 2000, "fan_count": 4, "id": "case_alpha"},
            {"buff_id": "buff_alpha", "expected_milli": 3000, "fan_count": 8, "id": "case_beta"},
            {"buff_id": "buff_beta", "expected_milli": 800, "fan_count": 3, "id": "case_gamma"}
        ]
    })
}

#[test]
fn scheduler_fixtures_land_and_read_back() {
    let (_root, mut store) = seeded("sched-ok");
    let v = call(
        &mut store,
        "declare_timeline",
        json!({"project": "facetest", "timeline": timeline_fixture()}),
    );
    assert_eq!(v["timeline"]["tracks"][1]["track_id"], "track_beta");
    let state = store.load("facetest").unwrap();
    assert_eq!(state.doc("story")["timelines"][0]["id"], "timeline_main");
    let v = call(
        &mut store,
        "declare_skill_tree",
        json!({"project": "facetest", "skill_tree": {"id": "tree_main", "nodes": [
            {"id": "node_root", "cost": 0},
            {"id": "node_next", "cost": 3, "requires": ["node_root"]}
        ]}}),
    );
    assert_eq!(v["skill_tree"]["nodes"][1]["cost"], 3);
}

#[test]
fn quest_lands_upserts_and_reads_back() {
    let (_root, mut store) = seeded("quest-ok");
    let v = call(
        &mut store,
        "upsert_quest",
        json!({"project": "facetest", "quest": {
            "id": "quest_main", "name": "Harbour Errand", "character": "ada",
            "requires_flag": "met_ada", "calendar_gate": {"min_tick": 2, "max_tick": 9},
            "grant": {"kind": "scene_unlock", "target": "dock"}
        }}),
    );
    assert_eq!(v["quest"]["name"], "Harbour Errand");
    let v = call(
        &mut store,
        "upsert_quest",
        json!({"project": "facetest", "quest": {
            "id": "quest_main", "name": "Harbour Errand Revised", "character": "ada"
        }}),
    );
    assert_eq!(v["quest"]["name"], "Harbour Errand Revised");
    let state = store.load("facetest").unwrap();
    assert_eq!(state.doc("story")["quests"].as_array().unwrap().len(), 1);
}

// ---------- validation: the remaining forms land ----------

#[test]
fn remaining_forms_land_and_read_back() {
    let (_root, mut store) = seeded("rest-ok");
    let v = call(
        &mut store,
        "declare_client_generator",
        json!({"project": "facetest", "client_generator": {
            "id": "gen_main", "second_issue_denominator": 8,
            "pool": [{"id": "issue_alpha"}, {"id": "issue_beta", "requires_flag": "work_ready"}],
            "trait_grants": [{"trait": "careful", "emotion": "calm"}, {"trait": "swift"}]
        }}),
    );
    assert_eq!(v["client_generator"]["pool"][1]["id"], "issue_beta");
    let v = call(
        &mut store,
        "declare_settlement",
        json!({"project": "facetest", "settlement": {
            "id": "settle_main", "per_issue_skill_points": 1, "reputation_fixed": 2,
            "care_divisor": 2, "careless_penalty": 1
        }}),
    );
    assert_eq!(v["settlement"]["care_divisor"], 2);
    let v = call(
        &mut store,
        "declare_scene_table",
        json!({"project": "facetest", "scene_table": {
            "id": "scenes_main",
            "chapters": [{"id": "chap_one", "next": "chap_two"}, {"id": "chap_two"}],
            "entries": [
                {"id": "entry_alpha", "folder": "opening", "chapter": "chap_one"},
                {"id": "entry_beta", "folder": "opening", "chapter": "chap_two"}
            ]
        }}),
    );
    assert_eq!(v["scene_table"]["entries"][0]["folder"], "opening");
    let v = call(
        &mut store,
        "declare_deduction_board",
        json!({"project": "facetest", "deduction_board": {
            "id": "board_main",
            "clues": [{"id": "clue_alpha", "label": "Brass key"}, {"id": "clue_beta", "label": "Wet footprint"}],
            "deductions": [{"id": "ded_alpha", "requires": ["clue_alpha", "clue_beta"], "conclusion": "The visitor came by boat"}]
        }}),
    );
    assert_eq!(
        v["deduction_board"]["deductions"][0]["requires"][1],
        "clue_beta"
    );
    let v = call(
        &mut store,
        "declare_gauge_game",
        json!({"project": "facetest", "gauge_game": {
            "id": "gauge_main", "stamina_cost_per_cycle": 2, "wrap_effect": "counter_increment",
            "bands": [
                {"id": "band_low", "up_to": 40, "value": 1},
                {"id": "band_mid", "up_to": 75, "value": 3},
                {"id": "band_high", "up_to": 100, "value": 6}
            ]
        }}),
    );
    assert_eq!(v["gauge_game"]["bands"][2]["value"], 6);
    let v = call(
        &mut store,
        "declare_stage_sequence",
        json!({"project": "facetest", "stage_sequence": {
            "id": "seq_main", "character": "ada",
            "stages": [
                {"id": "stage_open", "number": 1, "scene_classes": ["script_a", "script_b"]},
                {"id": "stage_two", "number": 2, "scene_classes": ["script_a", "script_b"]}
            ],
            "endings": [
                {"id": "end_good", "kind": "good", "target": "dock"},
                {"id": "end_fall", "kind": "fall", "target": "pier"}
            ]
        }}),
    );
    assert_eq!(v["stage_sequence"]["stages"][1]["number"], 2);
    let v = call(
        &mut store,
        "bind_reaction_item",
        json!({"project": "facetest", "reaction_item": {
            "id": "item_main", "character": "ada", "item": "star_emote",
            "events": ["timeline_tick", "ui_button_press"]
        }}),
    );
    assert_eq!(v["reaction_item"]["item"], "star_emote");
    let state = store.load("facetest").unwrap();
    assert_eq!(state.doc("cast")["reaction_items"][0]["id"], "item_main");
    assert_eq!(state.doc("story")["stage_sequences"][0]["id"], "seq_main");
    assert_eq!(state.doc("systems")["gauge_games"][0]["id"], "gauge_main");
}

// ---------- no-new-tool confirmations (M-34 / M-40 / M-43) ----------

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn m34_blueprint_image_asset_kind_lands_with_palette_groups() {
    let (_root, mut store) = seeded("m34-ok");
    let v = call(
        &mut store,
        "register_asset",
        json!({"project": "facetest", "asset": {
            "id": "blueprint-alpha", "kind": "blueprint_image", "sha256": SHA,
            "provenance": {"source": "fixture studio"},
            "origin_lane": "ntranch", "content_label": "sfw", "route_to": "local",
            "palette_groups": [
                {"name": "cloth_primary", "base": "#A1B2C3", "shade_1": "#8191A3", "shade_2": "#C1D2E3"},
                {"name": "trim", "base": "#102030", "shade_1": "#0A1824", "shade_2": "#203040"}
            ]
        }}),
    );
    assert_eq!(v["asset"]["kind"], "blueprint_image");
    assert_eq!(v["asset"]["palette_groups"][0]["shade_2"], "#C1D2E3");
}

#[test]
fn m40_gallery_carries_the_capture_unlock_ledger_shape() {
    let (_root, mut store) = seeded("m40-ok");
    call(
        &mut store,
        "declare_flag",
        json!({"project": "facetest", "flag": {"name": "capture_done_alpha", "kind": "system"}}),
    );
    // The ledger shape: completion ids are the gallery entry
    // ids, appended as captures complete; the gallery is
    // generated from the same table that keys the scenes —
    // here the entries key on the completion flags.
    let v = call(
        &mut store,
        "declare_gallery",
        json!({"project": "facetest", "gallery": {
            "id": "capture_gallery",
            "entries": [
                {"id": "capture_alpha", "conditions": [{"field": "capture_done_alpha", "op": "is_true"}]},
                {"id": "capture_beta", "conditions": [{"field": "met_ada", "op": "is_true"}]}
            ]
        }}),
    );
    let ids: Vec<&str> = v["gallery"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["capture_alpha", "capture_beta"]);
}

#[test]
fn m43_canon_table_carries_config_table_shapes() {
    let (_root, mut store) = seeded("m43-ok");
    // A Luban-style table shape as a declaration: typed columns
    // in declaration order, rows keyed by id — declare_canon_table
    // carries it unchanged (the binary format itself is
    // specs/config-table/1.0, not an ardor concern).
    let v = call(
        &mut store,
        "declare_canon_table",
        json!({"project": "facetest", "table": {
            "id": "config_rows", "subject": "none",
            "columns": [
                {"name": "label", "type": "string"},
                {"name": "cost", "type": "integer"},
                {"name": "active", "type": "boolean"}
            ],
            "declared_rows": 2,
            "rows": [
                {"key": "row_alpha", "ruling_ref": "fixture-ruling",
                 "cells": {"label": "Alpha row", "cost": 3, "active": true}},
                {"key": "row_beta", "ruling_ref": "fixture-ruling",
                 "cells": {"label": "Beta row", "cost": 5, "active": false}}
            ]
        }}),
    );
    assert_eq!(v["table"]["id"], "config_rows");
}

// ---------- adversarial: the battle/1 planted controls ----------

#[test]
fn control_difficulty_product_mismatch_refused() {
    let (root, mut store) = seeded("ctl-diff");
    refused(
        &mut store,
        &root,
        "declare_difficulty_table",
        json!({"project": "facetest", "difficulty_table": {"id": "difficulty_bad", "rows": [
            {"combined_milli": 9999, "fixes": {"attack_rate_milli": 1000, "damage_milli": 1100, "hp_milli": 1200}, "id": "diff_bad"}
        ]}}),
        "fix_product_mismatch",
    );
}

#[test]
fn control_buff_over_series_max_refused() {
    let (root, mut store) = seeded("ctl-buff");
    seed_battle(&mut store);
    refused(
        &mut store,
        &root,
        "declare_effect_table",
        json!({"project": "facetest", "effect_table": {"id": "effect_bad", "rows": [
            {"buff_id": "buff_alpha", "id": "elite_bad", "stack": 5}
        ]}}),
        "buff_stack_exceeds_series_max",
    );
}

#[test]
fn control_rescale_asymmetry_refused() {
    let (root, mut store) = seeded("ctl-rescale");
    // The spec's statblock_bad control: discipline expected
    // scaled to 37 on a total increase — the asymmetry rule
    // forbids exactly that.
    refused(
        &mut store,
        &root,
        "declare_stat_block",
        json!({"project": "facetest", "stat_block": {
            "id": "bad_block",
            "stats": [{"name": "vigor", "kind": "resource", "min": 0, "max": 200}],
            "cases": [
                {"after_total_percent": {"discipline": 50, "hp": 50, "sp": 50},
                 "before": {"base_max": {"discipline": 50, "hp": 200, "sp": 100},
                            "current": {"discipline": 25, "hp": 100, "sp": 50},
                            "total_percent": {"discipline": 0, "hp": 0, "sp": 0}},
                 "expected_current": {"discipline": 37, "hp": 150, "sp": 75}, "id": "case_bad"}
            ]
        }}),
        "rescale_discipline_scaled",
    );
}

#[test]
fn control_negative_frame_row_refused() {
    let (root, mut store) = seeded("ctl-frame");
    refused(
        &mut store,
        &root,
        "declare_enemy_table",
        json!({"project": "facetest", "enemy_table": {"id": "enemy_bad", "rows": [
            {"damage": 10, "hit_stun_frames": -1, "id": "frame_bad", "invincibility_frames": 20, "knockback_milli": 100}
        ]}}),
        "negative_frames",
    );
}

// ---------- adversarial: the scheduler/1 planted controls ----------

#[test]
fn control_timeline_cooldown_refused() {
    let (root, mut store) = seeded("ctl-cool");
    refused(
        &mut store,
        &root,
        "declare_timeline",
        json!({"project": "facetest", "timeline": {"id": "timeline_bad",
            "tracks": [{"cooldown_ticks": 5, "events": [
                {"event_id": "evt_alpha", "tick": 0, "value": 10},
                {"event_id": "evt_beta", "tick": 3, "value": 20}], "track_id": "track_alpha"}]
        }}),
        "timeline_cooldown_violation",
    );
}

#[test]
fn control_timeline_event_order_refused() {
    let (root, mut store) = seeded("ctl-order");
    refused(
        &mut store,
        &root,
        "declare_timeline",
        json!({"project": "facetest", "timeline": {"id": "timeline_bad",
            "tracks": [{"cooldown_ticks": 0, "events": [
                {"event_id": "evt_alpha", "tick": 5, "value": 10},
                {"event_id": "evt_beta", "tick": 3, "value": 20}], "track_id": "track_alpha"}]
        }}),
        "timeline_event_order",
    );
}

#[test]
fn control_timeline_undeclared_track_refused() {
    let (root, mut store) = seeded("ctl-track");
    let mut tl = timeline_fixture();
    tl["eval_cases"] = json!([{"expected_fired": [], "id": "case_bad", "tracks": ["track_undeclared"], "until_tick": 6}]);
    refused(
        &mut store,
        &root,
        "declare_timeline",
        json!({"project": "facetest", "timeline": tl}),
        "timeline_undeclared_track",
    );
}

#[test]
fn control_timeline_refired_one_shot_refused() {
    let (root, mut store) = seeded("ctl-refire");
    let mut tl = timeline_fixture();
    tl["eval_cases"] =
        json!([{"expected_fired": ["evt_alpha", "evt_alpha"], "id": "case_bad", "until_tick": 0}]);
    refused(
        &mut store,
        &root,
        "declare_timeline",
        json!({"project": "facetest", "timeline": tl}),
        "timeline_event_refired",
    );
}

#[test]
fn control_buff_over_cap_refused() {
    let (root, mut store) = seeded("ctl-cap");
    let mut tl = timeline_fixture();
    tl["buff_cases"] = json!([{"buff_id": "buff_alpha", "expected_milli": 3001, "fan_count": 8, "id": "case_bad"}]);
    refused(
        &mut store,
        &root,
        "declare_timeline",
        json!({"project": "facetest", "timeline": tl}),
        "fan_buff_cap_violation",
    );
}

// ---------- adversarial: one planted refusal per remaining form ----------

#[test]
fn combo_unknown_skill_refused() {
    let (root, mut store) = seeded("ctl-combo");
    seed_battle(&mut store);
    refused(
        &mut store,
        &root,
        "declare_combo_table",
        json!({"project": "facetest", "combo_table": {"id": "combo_bad", "rows": [
            {"id": "combo_bad", "steps": [{"skill_id": "skill_missing", "window_start_tick": 0, "window_end_tick": 5}]}
        ]}}),
        "combo_unknown_skill",
    );
}

#[test]
fn battle_judge_order_refused() {
    let (root, mut store) = seeded("ctl-judge");
    refused(
        &mut store,
        &root,
        "declare_battle_table",
        json!({"project": "facetest", "battle_table": {
            "id": "battle_bad", "cast_ref": "shared_cast", "economy_ref": "shared_economy",
            "entry_currency": "coin_alpha", "reward_currency": "coin_alpha",
            "shares_cast": true, "shares_economy": true, "judge_removal_before_verdict": false
        }}),
        "judge_order_invalid",
    );
}

#[test]
fn buff_series_max_conflict_refused() {
    let (root, mut store) = seeded("ctl-series");
    refused(
        &mut store,
        &root,
        "declare_buff_table",
        json!({"project": "facetest", "buff_table": {"id": "buff_bad", "rows": [
            {"absorb": null, "blocked_buff_id": null, "id": "buff_one", "max_stack": 3, "per_stack": {}, "required_buff_id": null, "series_id": "series_x", "tick_timepoint": "never", "trigger_timepoint": "on_apply"},
            {"absorb": null, "blocked_buff_id": null, "id": "buff_two", "max_stack": 5, "per_stack": {}, "required_buff_id": null, "series_id": "series_x", "tick_timepoint": "never", "trigger_timepoint": "on_apply"}
        ]}}),
        "buff_series_max_conflict",
    );
}

#[test]
fn settlement_divisor_refused() {
    let (root, mut store) = seeded("ctl-settle");
    refused(
        &mut store,
        &root,
        "declare_settlement",
        json!({"project": "facetest", "settlement": {
            "id": "settle_bad", "per_issue_skill_points": 1, "reputation_fixed": 0,
            "care_divisor": 0, "careless_penalty": 0
        }}),
        "settlement_divisor_invalid",
    );
}

#[test]
fn client_generator_undeclared_flag_refused() {
    let (root, mut store) = seeded("ctl-gen");
    refused(
        &mut store,
        &root,
        "declare_client_generator",
        json!({"project": "facetest", "client_generator": {
            "id": "gen_bad", "second_issue_denominator": 8,
            "pool": [{"id": "issue_alpha", "requires_flag": "never_declared"}]
        }}),
        "undeclared_flag",
    );
}

#[test]
fn scene_table_unknown_chapter_refused() {
    let (root, mut store) = seeded("ctl-scene");
    refused(
        &mut store,
        &root,
        "declare_scene_table",
        json!({"project": "facetest", "scene_table": {
            "id": "scenes_bad", "chapters": [{"id": "chap_one"}],
            "entries": [{"id": "entry_alpha", "folder": "opening", "chapter": "chap_missing"}]
        }}),
        "scene_chapter_unknown",
    );
}

#[test]
fn deduction_unknown_clue_refused() {
    let (root, mut store) = seeded("ctl-ded");
    refused(
        &mut store,
        &root,
        "declare_deduction_board",
        json!({"project": "facetest", "deduction_board": {
            "id": "board_bad", "clues": [{"id": "clue_alpha", "label": "Brass key"}],
            "deductions": [{"id": "ded_bad", "requires": ["clue_missing"], "conclusion": "Nope"}]
        }}),
        "deduction_clue_unknown",
    );
}

#[test]
fn gauge_band_order_refused() {
    let (root, mut store) = seeded("ctl-gauge");
    refused(
        &mut store,
        &root,
        "declare_gauge_game",
        json!({"project": "facetest", "gauge_game": {
            "id": "gauge_bad", "stamina_cost_per_cycle": 1, "wrap_effect": "counter_increment",
            "bands": [
                {"id": "band_a", "up_to": 75, "value": 3},
                {"id": "band_b", "up_to": 40, "value": 1}
            ]
        }}),
        "gauge_band_order",
    );
}

#[test]
fn skill_tree_unknown_requirement_refused() {
    let (root, mut store) = seeded("ctl-tree");
    refused(
        &mut store,
        &root,
        "declare_skill_tree",
        json!({"project": "facetest", "skill_tree": {"id": "tree_bad", "nodes": [
            {"id": "node_a", "cost": 1, "requires": ["node_missing"]}
        ]}}),
        "skill_node_requirement_unknown",
    );
}

#[test]
fn quest_unknown_node_refused() {
    let (root, mut store) = seeded("ctl-quest");
    refused(
        &mut store,
        &root,
        "upsert_quest",
        json!({"project": "facetest", "quest": {
            "id": "quest_bad", "name": "Nowhere Errand",
            "grant": {"kind": "scene_unlock", "target": "nowhere"}
        }}),
        "unknown_node",
    );
}

#[test]
fn stage_sequence_numbering_refused() {
    let (root, mut store) = seeded("ctl-seq");
    refused(
        &mut store,
        &root,
        "declare_stage_sequence",
        json!({"project": "facetest", "stage_sequence": {
            "id": "seq_bad", "character": "ada",
            "stages": [
                {"id": "stage_open", "number": 1, "scene_classes": ["script_a", "script_b"]},
                {"id": "stage_three", "number": 3, "scene_classes": ["script_a", "script_b"]}
            ],
            "endings": [{"id": "end_good", "kind": "good", "target": "dock"}]
        }}),
        "stage_sequence_order",
    );
}

#[test]
fn reaction_item_unknown_character_refused() {
    let (root, mut store) = seeded("ctl-react");
    refused(
        &mut store,
        &root,
        "bind_reaction_item",
        json!({"project": "facetest", "reaction_item": {
            "id": "item_bad", "character": "nobody", "item": "star_emote", "events": ["ui_button_press"]
        }}),
        "unknown_character",
    );
}

#[test]
fn structural_controls_refused_as_params() {
    let (root, mut store) = seeded("ctl-struct");
    // A float fix in a difficulty row: battle/1 is integer-only.
    refused(
        &mut store,
        &root,
        "declare_difficulty_table",
        json!({"project": "facetest", "difficulty_table": {"id": "difficulty_float", "rows": [
            {"combined_milli": 1320, "fixes": {"attack_rate_milli": 1000, "damage_milli": 1100, "hp_milli": 1.5}, "id": "diff_float"}
        ]}}),
        "invalid_params",
    );
    // blueprint_image without its palette-group payload.
    refused(
        &mut store,
        &root,
        "register_asset",
        json!({"project": "facetest", "asset": {
            "id": "blueprint-bare", "kind": "blueprint_image", "sha256": SHA,
            "provenance": {"source": "fixture studio"},
            "origin_lane": "ntranch", "content_label": "sfw", "route_to": "local"
        }}),
        "invalid_params",
    );
    // A lowercase hex is malformed under character/1 §4.1 —
    // refused, never normalised.
    refused(
        &mut store,
        &root,
        "register_asset",
        json!({"project": "facetest", "asset": {
            "id": "blueprint-lower", "kind": "blueprint_image", "sha256": SHA,
            "provenance": {"source": "fixture studio"},
            "origin_lane": "ntranch", "content_label": "sfw", "route_to": "local",
            "palette_groups": [
                {"name": "cloth_primary", "base": "#a1b2c3", "shade_1": "#8191A3", "shade_2": "#C1D2E3"}
            ]
        }}),
        "invalid_params",
    );
    // An unknown payload field on a typed face.
    refused(
        &mut store,
        &root,
        "declare_settlement",
        json!({"project": "facetest", "settlement": {
            "id": "settle_extra", "per_issue_skill_points": 1, "reputation_fixed": 0,
            "care_divisor": 2, "careless_penalty": 0, "surprise": true
        }}),
        "invalid_params",
    );
}
