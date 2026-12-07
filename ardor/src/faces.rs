//! Typed-form faces (extraction-adaptation Lane F): the ardor
//! authoring faces over the shared-core battle/1 and scheduler/1
//! specs, plus the remaining typed forms of the programme —
//! client generation / settlement, scene tables / deduction
//! boards, stage sequences, banded gauge games, reaction-item
//! bindings, timelines, skill trees, and quests.
//! Mechanism only: every payload is caller-authored data;
//! nothing here carries any source title's content. The battle
//! and scheduler forms conform to the specs of record
//! (battle/1.0, scheduler/1.0): their fixtures are accepted and
//! their planted controls are refused, with the spec refusal
//! sets mapped onto ardor's own codes (see the lane record).
//!
//! Discipline, following `canon`, `tables`, and `gates`:
//! - `validate` is structural: required fields, types, closed
//!   key sets, closed vocabularies, bounded lists. Failures are
//!   params errors, raised before an Op is even built.
//! - `decide` is semantic: references must resolve and each
//!   form's algebra / ordering laws must hold. Failures are
//!   typed domain refusals through the gate, so a refused write
//!   leaves project state byte-identical.
//! - `apply` upserts the payload by id into its array in the
//!   form's document: the systems document for the group-3
//!   forms, the story document for the group-5 forms, and the
//!   cast document for the group-4 reaction-item binding.
//!
//! Kinds (the `kind` strings are internal wiring):
//! difficulty_table, skill_table, combo_table, effect_table,
//! battle_table, buff_table, enemy_table, client_generator,
//! settlement, scene_table, deduction_board, gauge_game,
//! timeline, skill_tree, quest, stage_sequence, reaction_item.

use serde_json::{Map, Value};

use crate::gate::Refusal;
use crate::model::{arr, find_by_id, is_valid_id};
use crate::store::ProjectState;

const MAX_ITEMS: usize = 256;

/// The document a kind stores into.
pub fn doc_name(kind: &str) -> &'static str {
    match kind {
        "timeline" | "skill_tree" | "quest" | "stage_sequence" => "story",
        "reaction_item" => "cast",
        _ => "systems",
    }
}

/// The document array a kind stores into.
pub fn array_name(kind: &str) -> &'static str {
    match kind {
        "difficulty_table" => "difficulty_tables",
        "skill_table" => "skill_tables",
        "combo_table" => "combo_tables",
        "effect_table" => "effect_tables",
        "battle_table" => "battle_tables",
        "buff_table" => "buff_tables",
        "enemy_table" => "enemy_tables",
        "client_generator" => "client_generators",
        "settlement" => "settlements",
        "scene_table" => "scene_tables",
        "deduction_board" => "deduction_boards",
        "gauge_game" => "gauge_games",
        "timeline" => "timelines",
        "skill_tree" => "skill_trees",
        "quest" => "quests",
        "stage_sequence" => "stage_sequences",
        "reaction_item" => "reaction_items",
        _ => unreachable!("unknown typed-face kind"),
    }
}

// ---------- structural helpers (params errors) ----------

fn p(message: impl Into<String>) -> String {
    message.into()
}

fn obj(v: &Value, what: &str) -> Result<Map<String, Value>, String> {
    v.as_object()
        .cloned()
        .ok_or_else(|| p(format!("{what} must be a JSON object")))
}

fn closed(o: &Map<String, Value>, allowed: &[&str], what: &str) -> Result<(), String> {
    for key in o.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(p(format!("{what} carries unknown field '{key}'")));
        }
    }
    Ok(())
}

fn req_id(o: &Map<String, Value>, what: &str) -> Result<String, String> {
    match o.get("id").and_then(Value::as_str) {
        Some(id) if is_valid_id(id) => Ok(id.to_string()),
        _ => Err(p(format!(
            "{what} requires an 'id' that is a lowercase slug"
        ))),
    }
}

fn req_str(o: &Map<String, Value>, key: &str, what: &str) -> Result<String, String> {
    match o.get(key).and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(p(format!("{what} requires a non-empty string '{key}'"))),
    }
}

fn opt_str(o: &Map<String, Value>, key: &str, what: &str) -> Result<Option<String>, String> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => req_str(o, key, what).map(Some),
    }
}

/// An integer field: the shared-core specs are integer-only, so
/// a float or a string is a structural refusal, never a coercion.
fn req_int(o: &Map<String, Value>, key: &str, what: &str) -> Result<i64, String> {
    match o.get(key).and_then(Value::as_i64) {
        Some(n) => Ok(n),
        _ => Err(p(format!("{what} requires an integer '{key}'"))),
    }
}

fn opt_int(o: &Map<String, Value>, key: &str, what: &str) -> Result<Option<i64>, String> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => req_int(o, key, what).map(Some),
    }
}

fn req_arr(o: &Map<String, Value>, key: &str, what: &str) -> Result<Vec<Value>, String> {
    match o.get(key).and_then(Value::as_array) {
        Some(a) if a.len() <= MAX_ITEMS => Ok(a.clone()),
        Some(_) => Err(p(format!("{what} '{key}' exceeds {MAX_ITEMS} entries"))),
        None => Err(p(format!("{what} requires an array '{key}'"))),
    }
}

fn opt_arr(o: &Map<String, Value>, key: &str, what: &str) -> Result<Vec<Value>, String> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(_) => req_arr(o, key, what),
    }
}

fn str_list(v: &Value, what: &str) -> Result<Vec<String>, String> {
    let a = v
        .as_array()
        .ok_or_else(|| p(format!("{what} must be an array of strings")))?;
    if a.len() > MAX_ITEMS {
        return Err(p(format!("{what} exceeds {MAX_ITEMS} entries")));
    }
    let mut out = Vec::new();
    for item in a {
        match item.as_str() {
            Some(s) if !s.is_empty() => out.push(s.to_string()),
            _ => return Err(p(format!("{what} entries must be non-empty strings"))),
        }
    }
    Ok(out)
}

fn unique(items: &[String], what: &str) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for item in items {
        if !seen.insert(item.clone()) {
            return Err(p(format!("{what} contains a duplicate entry '{item}'")));
        }
    }
    Ok(())
}

fn rows_nonempty(o: &Map<String, Value>, what: &str) -> Result<Vec<Value>, String> {
    let rows = req_arr(o, "rows", what)?;
    if rows.is_empty() {
        return Err(p(format!("{what} requires at least one row")));
    }
    let mut ids = Vec::new();
    for r in &rows {
        let ro = obj(r, "row")?;
        ids.push(req_id(&ro, "row")?);
    }
    unique(&ids, "rows")?;
    Ok(rows)
}

// ---------- semantic helpers (domain refusals) ----------

fn refuse(code: &'static str, message: impl Into<String>) -> Refusal {
    Refusal::new(code, message)
}

fn character_exists(state: &ProjectState, id: &str) -> bool {
    find_by_id(state.doc("cast"), "characters", id).is_some()
}

fn node_exists(state: &ProjectState, id: &str) -> bool {
    id == crate::gate::TERMINAL || find_by_id(state.doc("graph"), "nodes", id).is_some()
}

fn flag_declared(state: &ProjectState, name: &str) -> bool {
    arr(state.doc("graph"), "flags")
        .iter()
        .any(|f| f.get("name").and_then(Value::as_str) == Some(name))
}

fn undeclared_flag(name: &str) -> Refusal {
    refuse(
        "undeclared_flag",
        format!("flag '{name}' is not declared; declare it with declare_flag first"),
    )
}

/// Row ids of one declared table array in the systems document.
fn table_row_ids(state: &ProjectState, array: &str, table_id: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    for t in arr(state.doc("systems"), array) {
        if let Some(want) = table_id
            && t.get("id").and_then(Value::as_str) != Some(want)
        {
            continue;
        }
        for r in arr(t, "rows") {
            if let Some(id) = r.get("id").and_then(Value::as_str) {
                out.push(id.to_string());
            }
        }
    }
    out
}

fn int_field(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

// ---------- battle/1 faces (group 3) ----------

fn validate_difficulty_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "difficulty_table")?;
    closed(&o, &["id", "rows"], "difficulty_table")?;
    req_id(&o, "difficulty_table")?;
    for r in rows_nonempty(&o, "difficulty_table")? {
        let ro = obj(&r, "difficulty row")?;
        closed(&ro, &["id", "fixes", "combined_milli"], "difficulty row")?;
        let fixes = obj(
            ro.get("fixes")
                .ok_or_else(|| p("difficulty row requires a 'fixes' object"))?,
            "difficulty fixes",
        )?;
        closed(
            &fixes,
            &["hp_milli", "damage_milli", "attack_rate_milli"],
            "difficulty fixes",
        )?;
        for k in ["hp_milli", "damage_milli", "attack_rate_milli"] {
            req_int(&fixes, k, "difficulty fixes")?;
        }
        req_int(&ro, "combined_milli", "difficulty row")?;
    }
    Ok(())
}

fn decide_difficulty_table(v: &Value) -> Result<(), Refusal> {
    for r in arr(v, "rows") {
        let fixes = r.get("fixes").cloned().unwrap_or(Value::Null);
        let hp = int_field(&fixes, "hp_milli") as i128;
        let dmg = int_field(&fixes, "damage_milli") as i128;
        let rate = int_field(&fixes, "attack_rate_milli") as i128;
        if hp <= 0 || dmg <= 0 || rate <= 0 {
            return Err(refuse(
                "fix_nonpositive",
                format!(
                    "difficulty row '{}' carries a non-positive fix; fixes are milli-unit multipliers and must be > 0",
                    str_field(r, "id")
                ),
            ));
        }
        let product = hp * dmg * rate / 1_000_000;
        let combined = int_field(r, "combined_milli") as i128;
        if combined != product {
            return Err(refuse(
                "fix_product_mismatch",
                format!(
                    "difficulty row '{}' declares combined_milli {combined} but its fixes multiply out to {product}",
                    str_field(r, "id")
                ),
            ));
        }
    }
    Ok(())
}

const COST_TYPES: [&str; 3] = ["sp", "hp", "none"];

fn validate_skill_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "skill_table")?;
    closed(&o, &["id", "rows"], "skill_table")?;
    req_id(&o, "skill_table")?;
    for r in rows_nonempty(&o, "skill_table")? {
        let ro = obj(&r, "skill row")?;
        closed(
            &ro,
            &[
                "id",
                "cost_type",
                "cost_amount",
                "cast_time_ticks",
                "need_time_ticks",
                "cooldown_ticks",
                "range",
            ],
            "skill row",
        )?;
        let ct = req_str(&ro, "cost_type", "skill row")?;
        if !COST_TYPES.contains(&ct.as_str()) {
            return Err(p(format!(
                "skill row cost_type must be sp, hp or none: {ct}"
            )));
        }
        for k in [
            "cost_amount",
            "cast_time_ticks",
            "need_time_ticks",
            "cooldown_ticks",
            "range",
        ] {
            req_int(&ro, k, "skill row")?;
        }
    }
    Ok(())
}

fn decide_skill_table(v: &Value) -> Result<(), Refusal> {
    for r in arr(v, "rows") {
        for k in [
            "cost_amount",
            "cast_time_ticks",
            "need_time_ticks",
            "cooldown_ticks",
            "range",
        ] {
            if int_field(r, k) < 0 {
                return Err(refuse(
                    "skill_negative_field",
                    format!(
                        "skill row '{}' carries a negative '{k}'",
                        str_field(r, "id")
                    ),
                ));
            }
        }
        if str_field(r, "cost_type") == "none" && int_field(r, "cost_amount") != 0 {
            return Err(refuse(
                "skill_cost_invalid",
                format!(
                    "skill row '{}' has cost_type 'none' but a non-zero cost_amount",
                    str_field(r, "id")
                ),
            ));
        }
    }
    Ok(())
}

fn validate_combo_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "combo_table")?;
    closed(&o, &["id", "rows", "skill_table"], "combo_table")?;
    req_id(&o, "combo_table")?;
    opt_str(&o, "skill_table", "combo_table")?;
    for r in rows_nonempty(&o, "combo_table")? {
        let ro = obj(&r, "combo row")?;
        closed(&ro, &["id", "steps"], "combo row")?;
        for s in req_arr(&ro, "steps", "combo row")? {
            let so = obj(&s, "combo step")?;
            closed(
                &so,
                &["skill_id", "window_start_tick", "window_end_tick"],
                "combo step",
            )?;
            req_str(&so, "skill_id", "combo step")?;
            req_int(&so, "window_start_tick", "combo step")?;
            req_int(&so, "window_end_tick", "combo step")?;
        }
    }
    Ok(())
}

fn decide_combo_table(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let table = v.get("skill_table").and_then(Value::as_str);
    let skills = table_row_ids(state, "skill_tables", table);
    for r in arr(v, "rows") {
        let steps = arr(r, "steps");
        if steps.is_empty() {
            return Err(refuse(
                "combo_empty",
                format!("combo row '{}' declares no steps", str_field(r, "id")),
            ));
        }
        let mut prev_end: Option<i64> = None;
        for s in steps {
            let skill = str_field(s, "skill_id");
            if !skills.iter().any(|k| k == skill) {
                return Err(refuse(
                    "combo_unknown_skill",
                    format!(
                        "combo row '{}' names skill '{skill}', which is not a row of a declared skill table",
                        str_field(r, "id")
                    ),
                ));
            }
            let start = int_field(s, "window_start_tick");
            let end = int_field(s, "window_end_tick");
            if start < 0 || end <= start {
                return Err(refuse(
                    "combo_window_invalid",
                    format!(
                        "combo row '{}' has a step window [{start}, {end}] that is negative or empty",
                        str_field(r, "id")
                    ),
                ));
            }
            if let Some(pe) = prev_end
                && start <= pe
            {
                return Err(refuse(
                    "combo_window_order",
                    format!(
                        "combo row '{}' has a step window starting at {start}, not after the previous window's end {pe}",
                        str_field(r, "id")
                    ),
                ));
            }
            prev_end = Some(end);
        }
    }
    Ok(())
}

const TIMEPOINTS: [&str; 6] = [
    "on_apply",
    "begin_turn",
    "end_turn",
    "on_hit",
    "on_suffer",
    "never",
];
const ABSORB_RESOURCES: [&str; 3] = ["hp", "sp", "discipline"];

fn validate_buff_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "buff_table")?;
    closed(&o, &["id", "rows"], "buff_table")?;
    req_id(&o, "buff_table")?;
    for r in rows_nonempty(&o, "buff_table")? {
        let ro = obj(&r, "buff row")?;
        closed(
            &ro,
            &[
                "id",
                "series_id",
                "max_stack",
                "per_stack",
                "trigger_timepoint",
                "tick_timepoint",
                "required_buff_id",
                "blocked_buff_id",
                "absorb",
            ],
            "buff row",
        )?;
        req_str(&ro, "series_id", "buff row")?;
        req_int(&ro, "max_stack", "buff row")?;
        let per_stack = obj(
            ro.get("per_stack")
                .ok_or_else(|| p("buff row requires a 'per_stack' object"))?,
            "buff per_stack",
        )?;
        for (k, val) in &per_stack {
            if val.as_i64().is_none() {
                return Err(p(format!("buff per_stack field '{k}' must be an integer")));
            }
        }
        for k in ["trigger_timepoint", "tick_timepoint"] {
            let tp = req_str(&ro, k, "buff row")?;
            if !TIMEPOINTS.contains(&tp.as_str()) {
                return Err(p(format!(
                    "buff row {k} must be one of {}: {tp}",
                    TIMEPOINTS.join(", ")
                )));
            }
        }
        opt_str(&ro, "required_buff_id", "buff row")?;
        opt_str(&ro, "blocked_buff_id", "buff row")?;
        if let Some(absorb) = ro.get("absorb")
            && !absorb.is_null()
        {
            let ao = obj(absorb, "buff absorb")?;
            for (_user, per) in &ao {
                let po = obj(per, "buff absorb entry")?;
                for (_res, pct) in &po {
                    if pct.as_i64().is_none() {
                        return Err(p("buff absorb percents must be integers"));
                    }
                }
            }
        }
    }
    Ok(())
}

fn decide_buff_table(v: &Value) -> Result<(), Refusal> {
    let rows = arr(v, "rows");
    let ids: Vec<&str> = rows.iter().map(|r| str_field(r, "id")).collect();
    let mut series_max: std::collections::BTreeMap<&str, i64> = std::collections::BTreeMap::new();
    for r in rows {
        let max_stack = int_field(r, "max_stack");
        if max_stack < 1 {
            return Err(refuse(
                "buff_max_stack_invalid",
                format!(
                    "buff row '{}' declares max_stack {max_stack}; a series max-stack is at least 1",
                    str_field(r, "id")
                ),
            ));
        }
        let series = str_field(r, "series_id");
        if let Some(prev) = series_max.insert(series, max_stack)
            && prev != max_stack
        {
            return Err(refuse(
                "buff_series_max_conflict",
                format!(
                    "buff series '{series}' declares conflicting max-stack values {prev} and {max_stack}"
                ),
            ));
        }
        let required = r.get("required_buff_id").and_then(Value::as_str);
        let blocked = r.get("blocked_buff_id").and_then(Value::as_str);
        for (gate, label) in [(required, "required"), (blocked, "blocked")] {
            if let Some(g) = gate
                && !ids.contains(&g)
            {
                return Err(refuse(
                    "buff_gate_unknown",
                    format!(
                        "buff row '{}' names {label} buff '{g}', which is not a row of this table",
                        str_field(r, "id")
                    ),
                ));
            }
        }
        if required.is_some() && required == blocked {
            return Err(refuse(
                "buff_gate_contradiction",
                format!(
                    "buff row '{}' both requires and blocks the same buff",
                    str_field(r, "id")
                ),
            ));
        }
        if let Some(absorb) = r.get("absorb").and_then(Value::as_object) {
            for per in absorb.values() {
                if let Some(po) = per.as_object() {
                    for (res, pct) in po {
                        if !ABSORB_RESOURCES.contains(&res.as_str()) {
                            return Err(refuse(
                                "buff_absorb_resource_invalid",
                                format!(
                                    "buff row '{}' absorb names resource '{res}'; absorb resources are hp, sp, discipline",
                                    str_field(r, "id")
                                ),
                            ));
                        }
                        let pct = pct.as_i64().unwrap_or(0);
                        if !(0..=100).contains(&pct) {
                            return Err(refuse(
                                "buff_absorb_range",
                                format!(
                                    "buff row '{}' absorb percent {pct} for '{res}' is outside 0..=100",
                                    str_field(r, "id")
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// The series max-stack of one buff row in a declared buff
/// table, if the buff is declared.
fn buff_series_max(state: &ProjectState, buff_id: &str) -> Option<i64> {
    for t in arr(state.doc("systems"), "buff_tables") {
        for r in arr(t, "rows") {
            if str_field(r, "id") == buff_id {
                return Some(int_field(r, "max_stack"));
            }
        }
    }
    None
}

fn validate_effect_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "effect_table")?;
    closed(&o, &["id", "rows"], "effect_table")?;
    req_id(&o, "effect_table")?;
    for r in rows_nonempty(&o, "effect_table")? {
        let ro = obj(&r, "effect row")?;
        closed(&ro, &["id", "buff_id", "stack"], "effect row")?;
        req_str(&ro, "buff_id", "effect row")?;
        req_int(&ro, "stack", "effect row")?;
    }
    Ok(())
}

fn decide_effect_table(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    for r in arr(v, "rows") {
        let buff = str_field(r, "buff_id");
        let Some(max) = buff_series_max(state, buff) else {
            return Err(refuse(
                "effect_unknown_buff",
                format!(
                    "effect row '{}' names buff '{buff}', which is not a row of a declared buff table",
                    str_field(r, "id")
                ),
            ));
        };
        let stack = int_field(r, "stack");
        if stack < 1 {
            return Err(refuse(
                "effect_stack_invalid",
                format!(
                    "effect row '{}' declares stack {stack}; an applied stack is at least 1",
                    str_field(r, "id")
                ),
            ));
        }
        if stack > max {
            return Err(refuse(
                "buff_stack_exceeds_series_max",
                format!(
                    "effect row '{}' applies buff '{buff}' at stack {stack}, above its series max-stack {max}",
                    str_field(r, "id")
                ),
            ));
        }
    }
    Ok(())
}

const PHASE_ORDER: [&str; 5] = ["begin_turn", "pre_handle", "handle", "judge", "end_turn"];

fn validate_battle_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "battle_table")?;
    closed(
        &o,
        &[
            "id",
            "cast_ref",
            "economy_ref",
            "shares_cast",
            "shares_economy",
            "reward_currency",
            "entry_currency",
            "phase_order",
            "judge_removal_before_verdict",
        ],
        "battle_table",
    )?;
    req_id(&o, "battle_table")?;
    req_str(&o, "cast_ref", "battle_table")?;
    req_str(&o, "economy_ref", "battle_table")?;
    req_str(&o, "reward_currency", "battle_table")?;
    req_str(&o, "entry_currency", "battle_table")?;
    for k in [
        "shares_cast",
        "shares_economy",
        "judge_removal_before_verdict",
    ] {
        if let Some(b) = o.get(k)
            && !b.is_boolean()
        {
            return Err(p(format!("battle_table '{k}' must be a boolean")));
        }
    }
    if let Some(order) = o.get("phase_order") {
        str_list(order, "battle_table phase_order")?;
    }
    Ok(())
}

fn decide_battle_table(v: &Value) -> Result<(), Refusal> {
    for k in ["shares_cast", "shares_economy"] {
        if v.get(k).and_then(Value::as_bool) != Some(true) {
            return Err(refuse(
                "subsystem_seam_invalid",
                format!(
                    "battle table '{}' must declare {k}: true — battle references the host's shared cast and economy; it never copies them",
                    str_field(v, "id")
                ),
            ));
        }
    }
    if let Some(order) = v.get("phase_order").and_then(Value::as_array) {
        let names: Vec<&str> = order.iter().filter_map(Value::as_str).collect();
        if names != PHASE_ORDER {
            return Err(refuse(
                "phase_order_invalid",
                "battle phase order is fixed by battle/1: begin_turn, pre_handle, handle, judge, end_turn",
            ));
        }
    }
    if let Some(j) = v.get("judge_removal_before_verdict")
        && j.as_bool() != Some(true)
    {
        return Err(refuse(
            "judge_order_invalid",
            "battle/1 judge ordering is judge-after-removal: participants at or below zero are removed before the verdict is evaluated",
        ));
    }
    Ok(())
}

fn validate_enemy_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "enemy_table")?;
    closed(&o, &["id", "rows"], "enemy_table")?;
    req_id(&o, "enemy_table")?;
    for r in rows_nonempty(&o, "enemy_table")? {
        let ro = obj(&r, "enemy row")?;
        closed(
            &ro,
            &[
                "id",
                "damage",
                "hit_stun_frames",
                "invincibility_frames",
                "knockback_milli",
            ],
            "enemy row",
        )?;
        for k in [
            "damage",
            "hit_stun_frames",
            "invincibility_frames",
            "knockback_milli",
        ] {
            req_int(&ro, k, "enemy row")?;
        }
    }
    Ok(())
}

fn decide_enemy_table(v: &Value) -> Result<(), Refusal> {
    for r in arr(v, "rows") {
        for k in ["hit_stun_frames", "invincibility_frames"] {
            if int_field(r, k) < 0 {
                return Err(refuse(
                    "negative_frames",
                    format!(
                        "enemy row '{}' carries a negative '{k}'; frame fields are frame counts",
                        str_field(r, "id")
                    ),
                ));
            }
        }
        for k in ["damage", "knockback_milli"] {
            if int_field(r, k) < 0 {
                return Err(refuse(
                    "frame_row_negative",
                    format!(
                        "enemy row '{}' carries a negative '{k}'",
                        str_field(r, "id")
                    ),
                ));
            }
        }
    }
    Ok(())
}

// ---------- scheduler/1 faces (group 5, story document) ----------

fn validate_timeline(v: &Value) -> Result<(), String> {
    let o = obj(v, "timeline")?;
    closed(
        &o,
        &["id", "tracks", "fan_buffs", "eval_cases", "buff_cases"],
        "timeline",
    )?;
    req_id(&o, "timeline")?;
    let tracks = req_arr(&o, "tracks", "timeline")?;
    if tracks.is_empty() {
        return Err(p("timeline requires at least one track"));
    }
    let mut track_ids = Vec::new();
    let mut event_ids = Vec::new();
    for t in &tracks {
        let to = obj(t, "timeline track")?;
        closed(
            &to,
            &["track_id", "cooldown_ticks", "events"],
            "timeline track",
        )?;
        track_ids.push(req_str(&to, "track_id", "timeline track")?);
        req_int(&to, "cooldown_ticks", "timeline track")?;
        for e in req_arr(&to, "events", "timeline track")? {
            let eo = obj(&e, "timeline event")?;
            closed(&eo, &["event_id", "tick", "value"], "timeline event")?;
            event_ids.push(req_str(&eo, "event_id", "timeline event")?);
            req_int(&eo, "tick", "timeline event")?;
            req_int(&eo, "value", "timeline event")?;
        }
    }
    unique(&track_ids, "timeline tracks")?;
    unique(&event_ids, "timeline events")?;
    for c in opt_arr(&o, "eval_cases", "timeline")? {
        let co = obj(&c, "timeline eval case")?;
        closed(
            &co,
            &["id", "until_tick", "tracks", "expected_fired"],
            "timeline eval case",
        )?;
        req_id(&co, "timeline eval case")?;
        req_int(&co, "until_tick", "timeline eval case")?;
        if let Some(t) = co.get("tracks") {
            str_list(t, "timeline eval case tracks")?;
        }
        let fired = str_list(
            co.get("expected_fired")
                .ok_or_else(|| p("timeline eval case requires an 'expected_fired' array"))?,
            "timeline eval case expected_fired",
        )?;
        let _ = fired;
    }
    for c in opt_arr(&o, "buff_cases", "timeline")? {
        let co = obj(&c, "timeline buff case")?;
        closed(
            &co,
            &["id", "buff_id", "fan_count", "expected_milli"],
            "timeline buff case",
        )?;
        req_id(&co, "timeline buff case")?;
        req_str(&co, "buff_id", "timeline buff case")?;
        req_int(&co, "fan_count", "timeline buff case")?;
        req_int(&co, "expected_milli", "timeline buff case")?;
    }
    for b in opt_arr(&o, "fan_buffs", "timeline")? {
        let bo = obj(&b, "fan buff")?;
        closed(
            &bo,
            &["id", "base_milli", "per_fan_milli", "cap_milli", "max_fans"],
            "fan buff",
        )?;
        req_id(&bo, "fan buff")?;
        for k in ["base_milli", "per_fan_milli", "cap_milli", "max_fans"] {
            req_int(&bo, k, "fan buff")?;
        }
    }
    Ok(())
}

fn decide_timeline(v: &Value) -> Result<(), Refusal> {
    for t in arr(v, "tracks") {
        let cooldown = int_field(t, "cooldown_ticks");
        if cooldown < 0 {
            return Err(refuse(
                "timeline_negative_field",
                format!(
                    "timeline track '{}' declares a negative cooldown",
                    str_field(t, "track_id")
                ),
            ));
        }
        let mut prev: Option<i64> = None;
        for e in arr(t, "events") {
            let tick = int_field(e, "tick");
            if tick < 0 {
                return Err(refuse(
                    "timeline_negative_field",
                    format!(
                        "timeline event '{}' carries a negative tick",
                        str_field(e, "event_id")
                    ),
                ));
            }
            if let Some(pt) = prev {
                if tick <= pt {
                    return Err(refuse(
                        "timeline_event_order",
                        format!(
                            "timeline track '{}' events are not in strictly increasing tick order: {} follows {pt}",
                            str_field(t, "track_id"),
                            str_field(e, "event_id")
                        ),
                    ));
                }
                if cooldown > 0 && tick - pt < cooldown {
                    return Err(refuse(
                        "timeline_cooldown_violation",
                        format!(
                            "timeline track '{}' events at ticks {pt} and {tick} are closer than its cooldown of {cooldown} ticks",
                            str_field(t, "track_id")
                        ),
                    ));
                }
            }
            prev = Some(tick);
        }
    }
    for b in arr(v, "fan_buffs") {
        for k in ["base_milli", "per_fan_milli", "cap_milli", "max_fans"] {
            if int_field(b, k) < 0 {
                return Err(refuse(
                    "fan_buff_negative_field",
                    format!("fan buff '{}' carries a negative '{k}'", str_field(b, "id")),
                ));
            }
        }
        if int_field(b, "base_milli") > int_field(b, "cap_milli") {
            return Err(refuse(
                "fan_buff_cap_violation",
                format!(
                    "fan buff '{}' base exceeds its cap at zero fans",
                    str_field(b, "id")
                ),
            ));
        }
    }
    // scheduler/1 §5 evaluation cases, checked against the
    // declared schedule and fan-buff rows in this same payload:
    // the fired sequence is a pure function of (schedule,
    // until_tick, filter) — ascending tick, then track
    // declaration order, then event order within the track.
    let tracks = arr(v, "tracks");
    for c in arr(v, "eval_cases") {
        let until = int_field(c, "until_tick");
        if until < 0 {
            return Err(refuse(
                "timeline_negative_field",
                "timeline eval case carries a negative until_tick",
            ));
        }
        let filter: Option<Vec<String>> = c.get("tracks").and_then(Value::as_array).map(|a| {
            a.iter()
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect()
        });
        if let Some(f) = &filter {
            for name in f {
                if !tracks.iter().any(|t| str_field(t, "track_id") == name) {
                    return Err(refuse(
                        "timeline_undeclared_track",
                        format!(
                            "timeline eval case '{}' filters on track '{name}', which the schedule does not declare",
                            str_field(c, "id")
                        ),
                    ));
                }
            }
        }
        let expected: Vec<String> = arr(c, "expected_fired")
            .iter()
            .filter_map(|e| e.as_str().map(str::to_string))
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        for e in &expected {
            if !seen.insert(e.clone()) {
                return Err(refuse(
                    "timeline_event_refired",
                    format!(
                        "timeline eval case '{}' claims event '{e}' fired twice; timeline events are one-shot",
                        str_field(c, "id")
                    ),
                ));
            }
        }
        let mut fired: Vec<(i64, usize, usize, String)> = Vec::new();
        for (ti, t) in tracks.iter().enumerate() {
            if let Some(f) = &filter
                && !f.iter().any(|n| n == str_field(t, "track_id"))
            {
                continue;
            }
            for (ei, e) in arr(t, "events").iter().enumerate() {
                let tick = int_field(e, "tick");
                if tick <= until {
                    fired.push((tick, ti, ei, str_field(e, "event_id").to_string()));
                }
            }
        }
        fired.sort();
        let fired_ids: Vec<String> = fired.into_iter().map(|f| f.3).collect();
        if fired_ids != expected {
            return Err(refuse(
                "timeline_eval_mismatch",
                format!(
                    "timeline eval case '{}' expected fired sequence {expected:?} but the schedule evaluates to {fired_ids:?}",
                    str_field(c, "id")
                ),
            ));
        }
    }
    for c in arr(v, "buff_cases") {
        let buff_id = str_field(c, "buff_id");
        let Some(b) = arr(v, "fan_buffs")
            .iter()
            .find(|b| str_field(b, "id") == buff_id)
            .cloned()
        else {
            return Err(refuse(
                "fan_buff_unknown",
                format!(
                    "timeline buff case '{}' names fan buff '{buff_id}', which is not declared",
                    str_field(c, "id")
                ),
            ));
        };
        let fans = int_field(c, "fan_count");
        if fans < 0 || fans > int_field(&b, "max_fans") {
            return Err(refuse(
                "fan_buff_count_range",
                format!(
                    "timeline buff case '{}' fan count {fans} is outside the buff's range",
                    str_field(c, "id")
                ),
            ));
        }
        let expected = int_field(c, "expected_milli");
        if expected > int_field(&b, "cap_milli") {
            return Err(refuse(
                "fan_buff_cap_violation",
                format!(
                    "timeline buff case '{}' claims {expected} milli, above the buff's cap",
                    str_field(c, "id")
                ),
            ));
        }
        let value = (int_field(&b, "base_milli") + int_field(&b, "per_fan_milli") * fans)
            .min(int_field(&b, "cap_milli"));
        if expected != value {
            return Err(refuse(
                "fan_buff_mismatch",
                format!(
                    "timeline buff case '{}' claims {expected} milli but the fan-buff algebra gives {value}",
                    str_field(c, "id")
                ),
            ));
        }
    }
    Ok(())
}

fn validate_skill_tree(v: &Value) -> Result<(), String> {
    let o = obj(v, "skill_tree")?;
    closed(&o, &["id", "nodes"], "skill_tree")?;
    req_id(&o, "skill_tree")?;
    let nodes = req_arr(&o, "nodes", "skill_tree")?;
    if nodes.is_empty() {
        return Err(p("skill_tree requires at least one node"));
    }
    let mut ids = Vec::new();
    for n in &nodes {
        let no = obj(n, "skill tree node")?;
        closed(&no, &["id", "cost", "requires"], "skill tree node")?;
        ids.push(req_id(&no, "skill tree node")?);
        req_int(&no, "cost", "skill tree node")?;
        if let Some(r) = no.get("requires") {
            str_list(r, "skill tree node requires")?;
        }
    }
    unique(&ids, "skill_tree nodes")?;
    Ok(())
}

fn decide_skill_tree(v: &Value) -> Result<(), Refusal> {
    let nodes = arr(v, "nodes");
    let ids: Vec<&str> = nodes.iter().map(|n| str_field(n, "id")).collect();
    for n in nodes {
        if int_field(n, "cost") < 0 {
            return Err(refuse(
                "skill_node_cost_invalid",
                format!(
                    "skill tree node '{}' carries a negative point cost",
                    str_field(n, "id")
                ),
            ));
        }
        for req in arr(n, "requires") {
            let req = req.as_str().unwrap_or("");
            if !ids.contains(&req) {
                return Err(refuse(
                    "skill_node_requirement_unknown",
                    format!(
                        "skill tree node '{}' requires node '{req}', which is not a node of this tree",
                        str_field(n, "id")
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn validate_quest(v: &Value) -> Result<(), String> {
    let o = obj(v, "quest")?;
    closed(
        &o,
        &[
            "id",
            "name",
            "character",
            "requires_flag",
            "calendar_gate",
            "grant",
        ],
        "quest",
    )?;
    req_id(&o, "quest")?;
    req_str(&o, "name", "quest")?;
    opt_str(&o, "character", "quest")?;
    opt_str(&o, "requires_flag", "quest")?;
    if let Some(g) = o.get("calendar_gate") {
        let go = obj(g, "quest calendar_gate")?;
        closed(&go, &["min_tick", "max_tick"], "quest calendar_gate")?;
        opt_int(&go, "min_tick", "quest calendar_gate")?;
        opt_int(&go, "max_tick", "quest calendar_gate")?;
    }
    if let Some(g) = o.get("grant") {
        let go = obj(g, "quest grant")?;
        closed(&go, &["kind", "target"], "quest grant")?;
        let kind = req_str(&go, "kind", "quest grant")?;
        if kind != "scene_unlock" {
            return Err(p(format!("quest grant kind must be scene_unlock: {kind}")));
        }
        req_str(&go, "target", "quest grant")?;
    }
    Ok(())
}

fn decide_quest(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    if let Some(c) = v.get("character").and_then(Value::as_str)
        && !character_exists(state, c)
    {
        return Err(refuse(
            "unknown_character",
            format!("quest references unknown character '{c}'"),
        ));
    }
    if let Some(f) = v.get("requires_flag").and_then(Value::as_str)
        && !flag_declared(state, f)
    {
        return Err(undeclared_flag(f));
    }
    if let Some(g) = v.get("calendar_gate") {
        let min = g.get("min_tick").and_then(Value::as_i64);
        let max = g.get("max_tick").and_then(Value::as_i64);
        if min.is_some_and(|m| m < 0) || max.is_some_and(|m| m < 0) {
            return Err(refuse(
                "quest_calendar_invalid",
                "quest calendar gate ticks must be non-negative",
            ));
        }
        if let (Some(mn), Some(mx)) = (min, max)
            && mn > mx
        {
            return Err(refuse(
                "quest_calendar_invalid",
                format!("quest calendar gate min_tick {mn} exceeds max_tick {mx}"),
            ));
        }
    }
    if let Some(g) = v.get("grant") {
        let target = str_field(g, "target");
        if !node_exists(state, target) {
            return Err(refuse(
                "unknown_node",
                format!("quest grant target references unknown node '{target}'"),
            ));
        }
    }
    Ok(())
}

fn validate_stage_sequence(v: &Value) -> Result<(), String> {
    let o = obj(v, "stage_sequence")?;
    closed(
        &o,
        &["id", "character", "stages", "endings"],
        "stage_sequence",
    )?;
    req_id(&o, "stage_sequence")?;
    req_str(&o, "character", "stage_sequence")?;
    let stages = req_arr(&o, "stages", "stage_sequence")?;
    if stages.is_empty() {
        return Err(p("stage_sequence requires at least one stage"));
    }
    let mut ids = Vec::new();
    for s in &stages {
        let so = obj(s, "stage sequence stage")?;
        closed(
            &so,
            &["id", "number", "scene_classes"],
            "stage sequence stage",
        )?;
        ids.push(req_id(&so, "stage sequence stage")?);
        req_int(&so, "number", "stage sequence stage")?;
        let classes = str_list(
            so.get("scene_classes")
                .ok_or_else(|| p("stage sequence stage requires a 'scene_classes' array"))?,
            "stage sequence stage scene_classes",
        )?;
        if classes.len() != 2 {
            return Err(p(
                "stage sequence stage carries exactly two scene-script classes",
            ));
        }
        unique(&classes, "stage scene_classes")?;
    }
    unique(&ids, "stage_sequence stages")?;
    let endings = req_arr(&o, "endings", "stage_sequence")?;
    if endings.is_empty() {
        return Err(p("stage_sequence requires at least one ending"));
    }
    let mut eids = Vec::new();
    for e in &endings {
        let eo = obj(e, "stage sequence ending")?;
        closed(&eo, &["id", "kind", "target"], "stage sequence ending")?;
        eids.push(req_id(&eo, "stage sequence ending")?);
        let kind = req_str(&eo, "kind", "stage sequence ending")?;
        if !["good", "fall"].contains(&kind.as_str()) {
            return Err(p(format!(
                "stage sequence ending kind must be good or fall: {kind}"
            )));
        }
        req_str(&eo, "target", "stage sequence ending")?;
    }
    unique(&eids, "stage_sequence endings")?;
    Ok(())
}

fn decide_stage_sequence(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let character = str_field(v, "character");
    if !character_exists(state, character) {
        return Err(refuse(
            "unknown_character",
            format!("stage sequence for unknown character '{character}'"),
        ));
    }
    for (i, s) in arr(v, "stages").iter().enumerate() {
        let number = int_field(s, "number");
        if number != i as i64 + 1 {
            return Err(refuse(
                "stage_sequence_order",
                format!(
                    "stage sequence stages must be numbered consecutively from 1: stage '{}' is numbered {number} at position {}",
                    str_field(s, "id"),
                    i + 1
                ),
            ));
        }
    }
    for e in arr(v, "endings") {
        let target = str_field(e, "target");
        if !node_exists(state, target) {
            return Err(refuse(
                "unknown_node",
                format!("stage sequence ending target references unknown node '{target}'"),
            ));
        }
    }
    Ok(())
}

// ---------- remaining group-3 forms ----------

fn validate_client_generator(v: &Value) -> Result<(), String> {
    let o = obj(v, "client_generator")?;
    closed(
        &o,
        &["id", "pool", "second_issue_denominator", "trait_grants"],
        "client_generator",
    )?;
    req_id(&o, "client_generator")?;
    req_int(&o, "second_issue_denominator", "client_generator")?;
    let pool = req_arr(&o, "pool", "client_generator")?;
    if pool.is_empty() {
        return Err(p("client_generator requires a non-empty issue pool"));
    }
    let mut ids = Vec::new();
    for i in &pool {
        let io = obj(i, "client issue")?;
        closed(&io, &["id", "requires_flag"], "client issue")?;
        ids.push(req_id(&io, "client issue")?);
        opt_str(&io, "requires_flag", "client issue")?;
    }
    unique(&ids, "client_generator pool")?;
    let mut traits = Vec::new();
    for t in opt_arr(&o, "trait_grants", "client_generator")? {
        let to = obj(&t, "trait grant")?;
        closed(&to, &["trait", "emotion"], "trait grant")?;
        traits.push(req_str(&to, "trait", "trait grant")?);
        opt_str(&to, "emotion", "trait grant")?;
    }
    unique(&traits, "client_generator trait_grants")?;
    Ok(())
}

fn decide_client_generator(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let denom = int_field(v, "second_issue_denominator");
    if denom < 1 {
        return Err(refuse(
            "client_generator_invalid",
            format!(
                "client generator second-issue denominator {denom} must be at least 1 (the second issue is a 1-in-N draw)"
            ),
        ));
    }
    for i in arr(v, "pool") {
        if let Some(f) = i.get("requires_flag").and_then(Value::as_str)
            && !flag_declared(state, f)
        {
            return Err(undeclared_flag(f));
        }
    }
    Ok(())
}

fn validate_settlement(v: &Value) -> Result<(), String> {
    let o = obj(v, "settlement")?;
    closed(
        &o,
        &[
            "id",
            "per_issue_skill_points",
            "reputation_fixed",
            "care_divisor",
            "careless_penalty",
        ],
        "settlement",
    )?;
    req_id(&o, "settlement")?;
    for k in [
        "per_issue_skill_points",
        "reputation_fixed",
        "care_divisor",
        "careless_penalty",
    ] {
        req_int(&o, k, "settlement")?;
    }
    Ok(())
}

fn decide_settlement(v: &Value) -> Result<(), Refusal> {
    // Settlement algebra of record: skill points = per-issue
    // points x issues fixed; reputation delta = fixed +
    // care / care_divisor - careless_penalty. The divisor is
    // the one field that can break the algebra, so it is the
    // gated one; the point/penalty fields may not be negative.
    if int_field(v, "care_divisor") < 1 {
        return Err(refuse(
            "settlement_divisor_invalid",
            "settlement care_divisor must be at least 1; the reputation algebra divides care by it",
        ));
    }
    for k in ["per_issue_skill_points", "careless_penalty"] {
        if int_field(v, k) < 0 {
            return Err(refuse(
                "settlement_value_invalid",
                format!("settlement carries a negative '{k}'"),
            ));
        }
    }
    Ok(())
}

fn validate_scene_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "scene_table")?;
    closed(&o, &["id", "chapters", "entries"], "scene_table")?;
    req_id(&o, "scene_table")?;
    let chapters = req_arr(&o, "chapters", "scene_table")?;
    if chapters.is_empty() {
        return Err(p("scene_table requires at least one chapter"));
    }
    let mut cids = Vec::new();
    for c in &chapters {
        let co = obj(c, "scene table chapter")?;
        closed(&co, &["id", "next"], "scene table chapter")?;
        cids.push(req_id(&co, "scene table chapter")?);
        opt_str(&co, "next", "scene table chapter")?;
    }
    unique(&cids, "scene_table chapters")?;
    let entries = req_arr(&o, "entries", "scene_table")?;
    if entries.is_empty() {
        return Err(p("scene_table requires at least one entry"));
    }
    let mut eids = Vec::new();
    for e in &entries {
        let eo = obj(e, "scene table entry")?;
        closed(&eo, &["id", "folder", "chapter"], "scene table entry")?;
        eids.push(req_id(&eo, "scene table entry")?);
        req_str(&eo, "folder", "scene table entry")?;
        req_str(&eo, "chapter", "scene table entry")?;
    }
    unique(&eids, "scene_table entries")?;
    Ok(())
}

fn decide_scene_table(v: &Value) -> Result<(), Refusal> {
    let chapters: Vec<&str> = arr(v, "chapters")
        .iter()
        .map(|c| str_field(c, "id"))
        .collect();
    for c in arr(v, "chapters") {
        if let Some(next) = c.get("next").and_then(Value::as_str)
            && !chapters.contains(&next)
        {
            return Err(refuse(
                "scene_chapter_unknown",
                format!(
                    "scene table chapter '{}' chains to undeclared chapter '{next}'",
                    str_field(c, "id")
                ),
            ));
        }
    }
    for e in arr(v, "entries") {
        let chapter = str_field(e, "chapter");
        if !chapters.contains(&chapter) {
            return Err(refuse(
                "scene_chapter_unknown",
                format!(
                    "scene table entry '{}' belongs to undeclared chapter '{chapter}'",
                    str_field(e, "id")
                ),
            ));
        }
    }
    Ok(())
}

fn validate_deduction_board(v: &Value) -> Result<(), String> {
    let o = obj(v, "deduction_board")?;
    closed(&o, &["id", "clues", "deductions"], "deduction_board")?;
    req_id(&o, "deduction_board")?;
    let clues = req_arr(&o, "clues", "deduction_board")?;
    if clues.is_empty() {
        return Err(p("deduction_board requires at least one clue"));
    }
    let mut cids = Vec::new();
    for c in &clues {
        let co = obj(c, "deduction clue")?;
        closed(&co, &["id", "label"], "deduction clue")?;
        cids.push(req_id(&co, "deduction clue")?);
        req_str(&co, "label", "deduction clue")?;
    }
    unique(&cids, "deduction_board clues")?;
    let deductions = req_arr(&o, "deductions", "deduction_board")?;
    if deductions.is_empty() {
        return Err(p("deduction_board requires at least one deduction"));
    }
    let mut dids = Vec::new();
    for d in &deductions {
        let do_ = obj(d, "deduction")?;
        closed(&do_, &["id", "requires", "conclusion"], "deduction")?;
        dids.push(req_id(&do_, "deduction")?);
        let req = str_list(
            do_.get("requires")
                .ok_or_else(|| p("deduction requires a 'requires' array"))?,
            "deduction requires",
        )?;
        if req.is_empty() {
            return Err(p("deduction requires at least one clue"));
        }
        unique(&req, "deduction requires")?;
        req_str(&do_, "conclusion", "deduction")?;
    }
    unique(&dids, "deduction_board deductions")?;
    Ok(())
}

fn decide_deduction_board(v: &Value) -> Result<(), Refusal> {
    let clues: Vec<&str> = arr(v, "clues").iter().map(|c| str_field(c, "id")).collect();
    for d in arr(v, "deductions") {
        for req in arr(d, "requires") {
            let req = req.as_str().unwrap_or("");
            if !clues.contains(&req) {
                return Err(refuse(
                    "deduction_clue_unknown",
                    format!(
                        "deduction '{}' requires clue '{req}', which is not a clue on this board",
                        str_field(d, "id")
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn validate_gauge_game(v: &Value) -> Result<(), String> {
    let o = obj(v, "gauge_game")?;
    closed(
        &o,
        &["id", "bands", "stamina_cost_per_cycle", "wrap_effect"],
        "gauge_game",
    )?;
    req_id(&o, "gauge_game")?;
    req_int(&o, "stamina_cost_per_cycle", "gauge_game")?;
    let wrap = req_str(&o, "wrap_effect", "gauge_game")?;
    if wrap != "counter_increment" {
        return Err(p(format!(
            "gauge_game wrap_effect must be counter_increment (a wrap increments the cycle counter): {wrap}"
        )));
    }
    let bands = req_arr(&o, "bands", "gauge_game")?;
    if bands.is_empty() {
        return Err(p("gauge_game requires at least one band"));
    }
    let mut ids = Vec::new();
    for b in &bands {
        let bo = obj(b, "gauge band")?;
        closed(&bo, &["id", "up_to", "value"], "gauge band")?;
        ids.push(req_id(&bo, "gauge band")?);
        req_int(&bo, "up_to", "gauge band")?;
        req_int(&bo, "value", "gauge band")?;
    }
    unique(&ids, "gauge_game bands")?;
    Ok(())
}

fn decide_gauge_game(v: &Value) -> Result<(), Refusal> {
    if int_field(v, "stamina_cost_per_cycle") < 0 {
        return Err(refuse(
            "gauge_value_invalid",
            "gauge game stamina_cost_per_cycle must be non-negative",
        ));
    }
    let mut prev: Option<i64> = None;
    for b in arr(v, "bands") {
        let up_to = int_field(b, "up_to");
        if int_field(b, "value") < 0 {
            return Err(refuse(
                "gauge_value_invalid",
                format!(
                    "gauge band '{}' carries a negative per-band value",
                    str_field(b, "id")
                ),
            ));
        }
        if let Some(pv) = prev
            && up_to <= pv
        {
            return Err(refuse(
                "gauge_band_order",
                format!(
                    "gauge band thresholds must be strictly increasing: band '{}' ends at {up_to}, not above {pv}",
                    str_field(b, "id")
                ),
            ));
        }
        prev = Some(up_to);
    }
    Ok(())
}

// ---------- group 4: reaction-item binding (cast document) ----------

fn validate_reaction_item(v: &Value) -> Result<(), String> {
    let o = obj(v, "reaction_item")?;
    closed(&o, &["id", "character", "item", "events"], "reaction_item")?;
    req_id(&o, "reaction_item")?;
    req_str(&o, "character", "reaction_item")?;
    req_str(&o, "item", "reaction_item")?;
    let events = str_list(
        o.get("events")
            .ok_or_else(|| p("reaction_item requires an 'events' array"))?,
        "reaction_item events",
    )?;
    if events.is_empty() {
        return Err(p(
            "reaction_item requires at least one timeline/UI event it fires on",
        ));
    }
    unique(&events, "reaction_item events")?;
    Ok(())
}

fn decide_reaction_item(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let character = str_field(v, "character");
    if !character_exists(state, character) {
        return Err(refuse(
            "unknown_character",
            format!("reaction item bound to unknown character '{character}'"),
        ));
    }
    Ok(())
}

// ---------- dispatch of the three phases ----------

/// Structural validation for one kind. Called by the tool layer
/// before the Op is built; failures are params errors.
pub fn validate(kind: &str, v: &Value) -> Result<(), String> {
    match kind {
        "difficulty_table" => validate_difficulty_table(v),
        "skill_table" => validate_skill_table(v),
        "combo_table" => validate_combo_table(v),
        "effect_table" => validate_effect_table(v),
        "battle_table" => validate_battle_table(v),
        "buff_table" => validate_buff_table(v),
        "enemy_table" => validate_enemy_table(v),
        "client_generator" => validate_client_generator(v),
        "settlement" => validate_settlement(v),
        "scene_table" => validate_scene_table(v),
        "deduction_board" => validate_deduction_board(v),
        "gauge_game" => validate_gauge_game(v),
        "timeline" => validate_timeline(v),
        "skill_tree" => validate_skill_tree(v),
        "quest" => validate_quest(v),
        "stage_sequence" => validate_stage_sequence(v),
        "reaction_item" => validate_reaction_item(v),
        _ => unreachable!("unknown typed-face kind"),
    }
}

/// Semantic decision for one kind, run by the gate.
pub fn decide(state: &ProjectState, kind: &str, v: &Value) -> Result<(), Refusal> {
    match kind {
        "difficulty_table" => decide_difficulty_table(v),
        "skill_table" => decide_skill_table(v),
        "combo_table" => decide_combo_table(state, v),
        "effect_table" => decide_effect_table(state, v),
        "battle_table" => decide_battle_table(v),
        "buff_table" => decide_buff_table(v),
        "enemy_table" => decide_enemy_table(v),
        "client_generator" => decide_client_generator(state, v),
        "settlement" => decide_settlement(v),
        "scene_table" => decide_scene_table(v),
        "deduction_board" => decide_deduction_board(v),
        "gauge_game" => decide_gauge_game(v),
        "timeline" => decide_timeline(v),
        "skill_tree" => decide_skill_tree(v),
        "quest" => decide_quest(state, v),
        "stage_sequence" => decide_stage_sequence(state, v),
        "reaction_item" => decide_reaction_item(state, v),
        _ => unreachable!("unknown typed-face kind"),
    }
}

/// Apply for one kind: upsert by id into the kind's array in
/// the kind's document.
pub fn apply(state: &mut ProjectState, kind: &str, v: Value) {
    let id = v
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let doc = state.doc_mut(doc_name(kind));
    let array = array_name(kind);
    match crate::model::find_by_id_mut(doc, array, &id) {
        Some(slot) => *slot = v,
        None => crate::model::arr_mut(doc, array).push(v),
    }
}
