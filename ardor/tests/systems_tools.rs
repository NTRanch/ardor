//! Group-17 game-system pattern tools (AGW P3-3): half
//! validation (exact scores/plans on clean fixtures,
//! byte-identical twin runs), half adversarial (planted
//! defects the evaluator must catch: an occluded blurry shot
//! refused, an unaffordable tool chain left locked with its
//! missing tools named, a late decision scoring zero, a
//! conversion shortfall running zero times, an unplayed
//! minigame refused auto-clear, a bet on the loser paying 0).
//! Every family carries its positive control: a known-good
//! input whose exact expected output is asserted — a clean
//! result without the control would be UNVERIFIED.

use ardor::store::Store;
use ardor::tools::{dispatch, ToolFailure};
use serde_json::{json, Value};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-sys-{name}-{}", std::process::id()));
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

fn call(store: &mut Store, tool: &str, args: Value) -> Value {
    ok(dispatch(store, tool, &args))
}

// ----- family 1: photography scoring + encyclopaedia -----

fn perfect_shot() -> Value {
    json!({
        "shot": {"species": "fox", "behaviour": "hunting", "sharpness": 1.0,
                 "subject_fraction": 1.0, "distance_score": 1.0,
                 "behaviour_natural": true, "occluded": false, "subject_present": true},
        "catalogue_species": ["fox", "owl"],
        "submitted_species": ["owl"],
    })
}

#[test]
fn photo_positive_control_perfect_shot_scores_100_and_completes() {
    let mut store = Store::open(&scratch("photo-pos")).unwrap();
    let v = call(&mut store, "photo_score_submission", perfect_shot());
    assert_eq!(v["score"], 100);
    assert_eq!(v["suitable"], true);
    assert_eq!(v["newly_catalogued"], true);
    assert_eq!(v["catalogue"]["catalogued_after"], 2);
    assert_eq!(v["catalogue"]["completion_pct"], 100);
    assert_eq!(v["catalogue"]["complete"], true);
    assert_eq!(v["content_label"], "sfw");
}

#[test]
fn photo_adversarial_occluded_blur_is_refused() {
    let mut store = Store::open(&scratch("photo-adv")).unwrap();
    let v = call(
        &mut store,
        "photo_score_submission",
        json!({
            "shot": {"species": "fox", "behaviour": "hunting", "sharpness": 0.2,
                     "subject_fraction": 0.2, "distance_score": 0.2,
                     "behaviour_natural": false, "occluded": true, "subject_present": true},
            "catalogue_species": ["fox", "owl"],
            "submitted_species": [],
        }),
    );
    // 100*(0.07+0.05+0.05+0) = 17, minus 25 occlusion -> clamped 0.
    assert_eq!(v["score"], 0);
    assert_eq!(v["suitable"], false);
    assert_eq!(v["newly_catalogued"], false);
    assert_eq!(v["catalogue"]["completion_pct"], 0);
}

#[test]
fn photo_unknown_species_is_domain_refusal_and_twin_run_identical() {
    let mut store = Store::open(&scratch("photo-twin")).unwrap();
    let mut bad = perfect_shot();
    bad["shot"]["species"] = json!("dragon");
    match dispatch(&mut store, "photo_score_submission", &bad) {
        Ok(v) => panic!("unknown species must refuse, got {v}"),
        Err(e) => assert_eq!(e.code, "unknown_species"),
    }
    let a = call(&mut store, "photo_score_submission", perfect_shot());
    let b = call(&mut store, "photo_score_submission", perfect_shot());
    assert_eq!(a.to_string(), b.to_string(), "twin runs byte-identical");
}

// ----- family 2: exploration-economy gating -----

fn expedition() -> Value {
    json!({
        "currency": 10,
        "artifacts": [{"id": "amulet", "value": 50}, {"id": "coin-hoard", "value": 40}],
        "tools": [
            {"id": "shovel", "cost": 30, "requires": []},
            {"id": "grapple", "cost": 60, "requires": ["shovel"]},
            {"id": "lantern", "cost": 500, "requires": []}
        ],
        "areas": [
            {"id": "beach", "requires_tools": []},
            {"id": "temple", "requires_tools": ["shovel", "grapple"]},
            {"id": "deep-cave", "requires_tools": ["lantern"]}
        ]
    })
}

#[test]
fn economy_positive_control_income_becomes_traversal_capability() {
    let mut store = Store::open(&scratch("econ-pos")).unwrap();
    let v = call(&mut store, "exploration_economy_plan", expedition());
    assert_eq!(v["funds_start"], 100);
    assert_eq!(v["artifact_income"], 90);
    assert_eq!(v["purchase_order"], json!(["shovel", "grapple"]));
    assert_eq!(v["funds_end"], 10);
    assert_eq!(v["unlocked_areas"], json!(["beach", "temple"]));
    assert_eq!(v["content_label"], "sfw");
}

#[test]
fn economy_adversarial_unaffordable_tool_leaves_area_locked_and_named() {
    let mut store = Store::open(&scratch("econ-adv")).unwrap();
    let v = call(&mut store, "exploration_economy_plan", expedition());
    assert_eq!(v["uncrafted_tools"], json!(["lantern"]));
    assert_eq!(v["locked_areas"][0]["area"], "deep-cave");
    assert_eq!(v["locked_areas"][0]["missing_tools"], json!(["lantern"]));
    // Duplicate tool ids are a params refusal, never a silent merge.
    let mut dup = expedition();
    dup["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "shovel", "cost": 1, "requires": []}));
    assert!(dispatch(&mut store, "exploration_economy_plan", &dup).is_err());
}

// ----- family 3: race as timed choice sequence + betting -----

fn race(bet_entrant: &str) -> Value {
    json!({
        "segments": [
            {"id": "launch", "decision_window_ms": 800, "shift_ideal_ms": 1200, "shift_tolerance_ms": 100},
            {"id": "hairpin", "decision_window_ms": 600, "shift_ideal_ms": 2000, "shift_tolerance_ms": 200}
        ],
        "inputs": [
            {"segment": "launch", "response_ms": 500, "decision_correct": true, "shift_ms": 1250},
            {"segment": "hairpin", "response_ms": 900, "decision_correct": true, "shift_ms": 2000}
        ],
        "rivals": [{"id": "rival-a", "score": 120}],
        "bet": {"entrant": bet_entrant, "stake": 100, "odds_bp": 20000}
    })
}

#[test]
fn race_positive_control_exact_segment_scores_and_winning_bet() {
    let mut store = Store::open(&scratch("race-pos")).unwrap();
    let v = call(&mut store, "race_run_sequence", race("player"));
    // launch: decision 50 (in window) + shift 50 (err 50 <= tol 100) = 100.
    // hairpin: decision 0 (900ms > 600ms window, the planted late
    // decision) + shift 50 (exact) = 50. Total 150 > rival 120.
    assert_eq!(v["segments"][0]["points"], 100);
    assert_eq!(v["segments"][1]["decision_points"], 0);
    assert_eq!(v["segments"][1]["points"], 50);
    assert_eq!(v["total_score"], 150);
    assert_eq!(v["winner"], "player");
    assert_eq!(v["player_position"], 1);
    assert_eq!(v["bet"]["payout"], 200);
    assert_eq!(v["bet"]["net"], 100);
}

#[test]
fn race_adversarial_bet_on_loser_pays_zero() {
    let mut store = Store::open(&scratch("race-adv")).unwrap();
    let v = call(&mut store, "race_run_sequence", race("rival-a"));
    assert_eq!(v["bet"]["won"], false);
    assert_eq!(v["bet"]["payout"], 0);
    assert_eq!(v["bet"]["net"], -100);
}

// ----- family 4: two-phase conversion + auto-clear -----

#[test]
fn conversion_positive_control_loot_becomes_management_input_and_chains() {
    let mut store = Store::open(&scratch("conv-pos")).unwrap();
    let v = call(
        &mut store,
        "conversion_plan",
        json!({
            "inventory": {"berry": 10, "herb": 4},
            "recipes": [
                {"id": "jam", "requires": {"berry": 3}, "yields": {"jam-pot": 1}, "price": 12},
                {"id": "tonic", "requires": {"jam-pot": 1, "herb": 2}, "yields": {"tonic": 1}, "price": 30}
            ]
        }),
    );
    // jam runs floor(10/3)=3 -> 3 jam-pots, 1 berry left; tonic
    // then runs min(3, floor(4/2))=2 -> revenue 3*12 + 2*30 = 96.
    assert_eq!(v["recipes"][0]["runs"], 3);
    assert_eq!(v["recipes"][1]["runs"], 2);
    assert_eq!(v["total_revenue"], 96);
    assert_eq!(
        v["remaining_inventory"],
        json!([{"item": "berry", "qty": 1}, {"item": "jam-pot", "qty": 1}, {"item": "tonic", "qty": 2}])
    );
}

#[test]
fn conversion_adversarial_shortfall_runs_zero_times() {
    let mut store = Store::open(&scratch("conv-adv")).unwrap();
    let v = call(
        &mut store,
        "conversion_plan",
        json!({
            "inventory": {"berry": 2},
            "recipes": [{"id": "jam", "requires": {"berry": 3}, "yields": {"jam-pot": 1}, "price": 12}]
        }),
    );
    assert_eq!(v["recipes"][0]["runs"], 0);
    assert_eq!(v["total_revenue"], 0);
    assert_eq!(
        v["remaining_inventory"],
        json!([{"item": "berry", "qty": 2}])
    );
}

#[test]
fn autoclear_positive_control_pays_at_best_record() {
    let mut store = Store::open(&scratch("auto-pos")).unwrap();
    let v = call(
        &mut store,
        "minigame_autoclear",
        json!({"minigame": "shell-collect", "manual_plays": 3, "best_record": 140, "rate": 2}),
    );
    assert_eq!(v["available"], true);
    assert_eq!(v["payout"], 280);
    assert_eq!(v["capped"], false);
}

#[test]
fn autoclear_adversarial_unplayed_refused_and_cap_holds() {
    let mut store = Store::open(&scratch("auto-adv")).unwrap();
    let v = call(
        &mut store,
        "minigame_autoclear",
        json!({"minigame": "shell-collect", "manual_plays": 0, "best_record": 140}),
    );
    assert_eq!(v["available"], false);
    assert_eq!(v["payout"], 0);
    let capped = call(
        &mut store,
        "minigame_autoclear",
        json!({"minigame": "shell-collect", "manual_plays": 1, "best_record": 9999, "rate": 1, "cap": 500}),
    );
    assert_eq!(capped["payout"], 500);
    assert_eq!(capped["capped"], true);
}

#[test]
fn systems_tools_reject_unknown_arguments() {
    let mut store = Store::open(&scratch("sys-strict")).unwrap();
    let mut args = perfect_shot();
    args["surprise"] = json!(1);
    assert!(dispatch(&mut store, "photo_score_submission", &args).is_err());
    assert!(dispatch(&mut store, "no_such_tool", &json!({})).is_err());
}
