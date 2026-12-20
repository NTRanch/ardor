//! Typed-form tables (group 3, extraction-adaptation Lane C):
//! eleven typed validators over authored table payloads —
//! timetables, stat blocks, schedules, minigames, threshold
//! events, run/wave economy forms, text tables, and card/chapter
//! forms. Mechanism only: every payload is caller-authored data;
//! nothing here carries any source title's content.
//!
//! Discipline, following `canon` (declare_canon_table):
//! - `validate` is structural: required fields, types, closed
//!   key sets, closed vocabularies, bounded lists. Failures are
//!   params errors, raised before an Op is even built.
//! - `decide` is semantic: references must resolve (cast, graph
//!   nodes, declared flags, declared stat blocks / card tables)
//!   and the form's ordering/range laws must hold. Failures are
//!   typed domain refusals through the gate, so a refused write
//!   leaves project state byte-identical.
//! - `apply` upserts the payload by id into its array in the
//!   systems document.
//!
//! Kinds (the `kind` strings are internal wiring):
//! timetable, stat_block, schedule, minigame, threshold_events,
//! run_config, wave_table, card_offer, text_table, card_table,
//! chapter_hand.

use serde_json::{Map, Value};

use crate::gate::Refusal;
use crate::model::{arr, find_by_id, is_valid_id};
use crate::store::ProjectState;

const MAX_ITEMS: usize = 256;

/// The systems-document array a kind stores into.
pub fn array_name(kind: &str) -> &'static str {
    match kind {
        "timetable" => "timetables",
        "stat_block" => "stat_blocks",
        "schedule" => "schedules",
        "minigame" => "minigames",
        "threshold_events" => "threshold_events",
        "run_config" => "run_configs",
        "wave_table" => "wave_tables",
        "card_offer" => "card_offers",
        "text_table" => "text_tables",
        "card_table" => "card_tables",
        "chapter_hand" => "chapter_hands",
        _ => unreachable!("unknown typed-table kind"),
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
        _ => Err(p(format!("{what} requires an 'id' that is a lowercase slug"))),
    }
}

fn req_str(o: &Map<String, Value>, key: &str, what: &str) -> Result<String, String> {
    match o.get(key).and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(p(format!("{what} requires a non-empty string '{key}'"))),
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
        None => Ok(Vec::new()),
        Some(_) => req_arr(o, key, what),
    }
}

fn req_num(o: &Map<String, Value>, key: &str, what: &str) -> Result<f64, String> {
    match o.get(key).and_then(Value::as_f64) {
        Some(n) if n.is_finite() => Ok(n),
        _ => Err(p(format!("{what} requires a finite number '{key}'"))),
    }
}

fn req_int(o: &Map<String, Value>, key: &str, what: &str) -> Result<i64, String> {
    match o.get(key).and_then(Value::as_i64) {
        Some(n) => Ok(n),
        _ => Err(p(format!("{what} requires an integer '{key}'"))),
    }
}

fn opt_num(o: &Map<String, Value>, key: &str, what: &str) -> Result<Option<f64>, String> {
    match o.get(key) {
        None => Ok(None),
        Some(_) => req_num(o, key, what).map(Some),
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

// ---------- semantic helpers (domain refusals) ----------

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

fn stat_declared(state: &ProjectState, name: &str) -> bool {
    arr(state.doc("systems"), "stat_blocks").iter().any(|b| {
        arr(b, "stats")
            .iter()
            .any(|s| s.get("name").and_then(Value::as_str) == Some(name))
    })
}

fn refuse(code: &'static str, message: impl Into<String>) -> Refusal {
    Refusal::new(code, message)
}

fn undeclared_flag(name: &str) -> Refusal {
    refuse(
        "undeclared_flag",
        format!("flag '{name}' is not declared in this project"),
    )
}

// ---------- per-form structural validation ----------

fn validate_timetable(v: &Value) -> Result<(), String> {
    let o = obj(v, "timetable")?;
    closed(&o, &["id", "entries"], "timetable")?;
    req_id(&o, "timetable")?;
    for e in req_arr(&o, "entries", "timetable")? {
        let eo = obj(&e, "timetable entry")?;
        closed(&eo, &["character", "scene", "slot"], "timetable entry")?;
        req_str(&eo, "character", "timetable entry")?;
        req_str(&eo, "scene", "timetable entry")?;
        req_str(&eo, "slot", "timetable entry")?;
    }
    Ok(())
}

fn validate_rule_block(v: &Value, what: &str, modes: &[&str]) -> Result<(), String> {
    let o = obj(v, what)?;
    closed(&o, &["mode", "amount"], what)?;
    let mode = req_str(&o, "mode", what)?;
    if !modes.contains(&mode.as_str()) {
        return Err(p(format!(
            "{what} mode must be one of {}: {mode}",
            modes.join(", ")
        )));
    }
    if let Some(n) = opt_num(&o, "amount", what)?
        && n < 0.0
    {
        return Err(p(format!("{what} amount must be >= 0")));
    }
    Ok(())
}

fn validate_stat_block(v: &Value) -> Result<(), String> {
    let o = obj(v, "stat_block")?;
    closed(&o, &["id", "stats", "traits", "cases"], "stat_block")?;
    req_id(&o, "stat_block")?;
    let stats = req_arr(&o, "stats", "stat_block")?;
    if stats.is_empty() {
        return Err(p("stat_block requires at least one stat"));
    }
    let mut names = Vec::new();
    for s in &stats {
        let so = obj(s, "stat")?;
        closed(
            &so,
            &["name", "kind", "min", "max", "growth", "restore", "percent"],
            "stat",
        )?;
        names.push(req_str(&so, "name", "stat")?);
        let kind = req_str(&so, "kind", "stat")?;
        if !["resource", "counter", "derived"].contains(&kind.as_str()) {
            return Err(p(format!(
                "stat kind must be resource, counter or derived: {kind}"
            )));
        }
        req_num(&so, "min", "stat")?;
        req_num(&so, "max", "stat")?;
        if let Some(g) = so.get("growth") {
            validate_rule_block(g, "stat growth", &["flat", "rate"])?;
        }
        if let Some(r) = so.get("restore") {
            validate_rule_block(r, "stat restore", &["full", "fraction", "flat"])?;
        }
        if let Some(pc) = so.get("percent") {
            // M-27 percent-multiplier extension (battle/1 §7):
            // a stat may carry its percent summands — the
            // upgrade-derived percent and the buff-derived
            // percent, both integers. Their total is derived
            // at apply time (Total = Upgraded + Buffed); the
            // rescale asymmetry of battle/1 §7 is a rule of the
            // consuming algebra, named there, not data here.
            let po = obj(pc, "stat percent")?;
            closed(&po, &["upgraded_percent", "buffed_percent"], "stat percent")?;
            for k in ["upgraded_percent", "buffed_percent"] {
                match po.get(k).and_then(Value::as_i64) {
                    Some(_) => {}
                    None => {
                        return Err(p(format!(
                            "stat percent requires an integer '{k}'"
                        )))
                    }
                }
            }
        }
    }
    unique(&names, "stat_block stats")?;
    for c in opt_arr(&o, "cases", "stat_block")? {
        // battle/1 statblock_cases rows, carried as an optional
        // case list on the block: {id, before, after_total_percent,
        // expected_current}; decided against the §7 algebra in
        // decide_stat_block.
        let co = obj(&c, "stat_block case")?;
        closed(
            &co,
            &["id", "before", "after_total_percent", "expected_current"],
            "stat_block case",
        )?;
        req_id(&co, "stat_block case")?;
        let before = obj(
            co.get("before")
                .ok_or_else(|| p("stat_block case requires a 'before' object"))?,
            "stat_block case before",
        )?;
        closed(&before, &["base_max", "current", "total_percent"], "stat_block case before")?;
        for map_key in ["base_max", "current", "total_percent"] {
            let m = obj(
                before
                    .get(map_key)
                    .ok_or_else(|| p(format!("stat_block case before requires '{map_key}'")))?,
                "stat_block case resource map",
            )?;
            closed(&m, &["hp", "sp", "discipline"], "stat_block case resource map")?;
            for r in ["hp", "sp", "discipline"] {
                match m.get(r).and_then(Value::as_i64) {
                    Some(_) => {}
                    None => return Err(p(format!("stat_block case resource map requires an integer '{r}'"))),
                }
            }
        }
        for map_key in ["after_total_percent", "expected_current"] {
            let m = obj(
                co.get(map_key)
                    .ok_or_else(|| p(format!("stat_block case requires '{map_key}'")))?,
                "stat_block case resource map",
            )?;
            closed(&m, &["hp", "sp", "discipline"], "stat_block case resource map")?;
            for r in ["hp", "sp", "discipline"] {
                match m.get(r).and_then(Value::as_i64) {
                    Some(_) => {}
                    None => return Err(p(format!("stat_block case resource map requires an integer '{r}'"))),
                }
            }
        }
    }
    if let Some(t) = o.get("traits") {
        let traits = str_list(t, "stat_block traits")?;
        unique(&traits, "stat_block traits")?;
    }
    Ok(())
}

fn validate_schedule(v: &Value) -> Result<(), String> {
    let o = obj(v, "schedule")?;
    closed(
        &o,
        &["id", "calendar", "entries", "one_shot_events", "location_gates"],
        "schedule",
    )?;
    req_id(&o, "schedule")?;
    let cal = o
        .get("calendar")
        .ok_or_else(|| p("schedule requires a 'calendar' object"))?;
    obj(cal, "schedule calendar")?;
    for e in opt_arr(&o, "entries", "schedule")? {
        let eo = obj(&e, "schedule entry")?;
        req_str(&eo, "slot", "schedule entry")?;
    }
    let mut shot_ids = Vec::new();
    for e in opt_arr(&o, "one_shot_events", "schedule")? {
        let eo = obj(&e, "one-shot event")?;
        closed(&eo, &["id", "when", "target", "consumable"], "one-shot event")?;
        shot_ids.push(req_id(&eo, "one-shot event")?);
        req_str(&eo, "when", "one-shot event")?;
        req_str(&eo, "target", "one-shot event")?;
        // One-shot discipline: a scheduled one-shot event is
        // consumable by definition; the field, when present,
        // must say so.
        if let Some(c) = eo.get("consumable")
            && c.as_bool() != Some(true)
        {
            return Err(p(
                "one-shot event 'consumable' must be true when present (one-shot events are consumable)",
            ));
        }
    }
    unique(&shot_ids, "schedule one_shot_events")?;
    for g in opt_arr(&o, "location_gates", "schedule")? {
        let go = obj(&g, "location gate")?;
        closed(&go, &["location", "requires_flag"], "location gate")?;
        req_str(&go, "location", "location gate")?;
        req_str(&go, "requires_flag", "location gate")?;
    }
    Ok(())
}

fn validate_effects(v: &Value, what: &str) -> Result<(), String> {
    for e in v.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let eo = obj(e, what)?;
        closed(&eo, &["kind", "target", "amount"], what)?;
        let kind = req_str(&eo, "kind", what)?;
        if !["flag", "stat", "note"].contains(&kind.as_str()) {
            return Err(p(format!(
                "{what} kind must be flag, stat or note: {kind}"
            )));
        }
        req_str(&eo, "target", what)?;
        opt_num(&eo, "amount", what)?;
    }
    Ok(())
}

fn validate_minigame(v: &Value) -> Result<(), String> {
    let o = obj(v, "minigame")?;
    closed(&o, &["id", "outcomes"], "minigame")?;
    req_id(&o, "minigame")?;
    let outcomes = o
        .get("outcomes")
        .ok_or_else(|| p("minigame requires an 'outcomes' object"))?;
    let oo = obj(outcomes, "minigame outcomes")?;
    closed(&oo, &["win", "fail"], "minigame outcomes")?;
    for side in ["win", "fail"] {
        let s = oo
            .get(side)
            .ok_or_else(|| p(format!("minigame outcomes require '{side}'")))?;
        let so = obj(s, "minigame outcome")?;
        closed(&so, &["effects"], "minigame outcome")?;
        let effects = so
            .get("effects")
            .ok_or_else(|| p("minigame outcome requires an 'effects' array"))?;
        if !effects.is_array() {
            return Err(p("minigame outcome 'effects' must be an array"));
        }
        validate_effects(effects, "minigame effect")?;
    }
    Ok(())
}

fn validate_threshold_events(v: &Value) -> Result<(), String> {
    let o = obj(v, "threshold_events")?;
    closed(&o, &["id", "meter", "thresholds"], "threshold_events")?;
    req_id(&o, "threshold_events")?;
    req_str(&o, "meter", "threshold_events")?;
    let thresholds = req_arr(&o, "thresholds", "threshold_events")?;
    if thresholds.is_empty() {
        return Err(p("threshold_events requires at least one threshold"));
    }
    for t in &thresholds {
        let to = obj(t, "threshold")?;
        closed(&to, &["at", "event"], "threshold")?;
        req_num(&to, "at", "threshold")?;
        req_str(&to, "event", "threshold")?;
    }
    Ok(())
}

fn validate_run_config(v: &Value) -> Result<(), String> {
    let o = obj(v, "run_config")?;
    closed(
        &o,
        &[
            "id",
            "base_budget",
            "growth_rate",
            "unit_cap",
            "defeat_rate",
            "placement_step",
            "refund_rate",
            "defection_rate",
            "defection_cap",
        ],
        "run_config",
    )?;
    req_id(&o, "run_config")?;
    req_num(&o, "base_budget", "run_config")?;
    req_num(&o, "growth_rate", "run_config")?;
    req_int(&o, "unit_cap", "run_config")?;
    req_num(&o, "defeat_rate", "run_config")?;
    req_num(&o, "placement_step", "run_config")?;
    req_num(&o, "refund_rate", "run_config")?;
    req_num(&o, "defection_rate", "run_config")?;
    req_int(&o, "defection_cap", "run_config")?;
    Ok(())
}

fn validate_wave_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "wave_table")?;
    closed(&o, &["id", "tiers"], "wave_table")?;
    req_id(&o, "wave_table")?;
    let tiers = req_arr(&o, "tiers", "wave_table")?;
    if tiers.is_empty() {
        return Err(p("wave_table requires at least one tier"));
    }
    for t in &tiers {
        let to = obj(t, "wave tier")?;
        closed(
            &to,
            &["from_wave", "to_wave", "hp_bonus", "attack_bonus"],
            "wave tier",
        )?;
        req_int(&to, "from_wave", "wave tier")?;
        req_int(&to, "to_wave", "wave tier")?;
        opt_num(&to, "hp_bonus", "wave tier")?;
        opt_num(&to, "attack_bonus", "wave tier")?;
    }
    Ok(())
}

fn validate_card_offer(v: &Value) -> Result<(), String> {
    let o = obj(v, "card_offer")?;
    closed(
        &o,
        &["id", "every_k_waves", "offered", "choose_n", "skip_pays"],
        "card_offer",
    )?;
    req_id(&o, "card_offer")?;
    req_int(&o, "every_k_waves", "card_offer")?;
    req_int(&o, "offered", "card_offer")?;
    req_int(&o, "choose_n", "card_offer")?;
    req_num(&o, "skip_pays", "card_offer")?;
    Ok(())
}

fn validate_text_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "text_table")?;
    closed(&o, &["id", "languages", "fallback", "rows"], "text_table")?;
    req_id(&o, "text_table")?;
    let languages = str_list(
        o.get("languages")
            .ok_or_else(|| p("text_table requires a 'languages' array"))?,
        "text_table languages",
    )?;
    if languages.is_empty() {
        return Err(p("text_table requires at least one language"));
    }
    unique(&languages, "text_table languages")?;
    let fallback = str_list(
        o.get("fallback")
            .ok_or_else(|| p("text_table requires a 'fallback' array"))?,
        "text_table fallback",
    )?;
    if fallback.is_empty() {
        return Err(p("text_table fallback must name at least one language"));
    }
    unique(&fallback, "text_table fallback")?;
    for lang in &fallback {
        if !languages.contains(lang) {
            return Err(p(format!(
                "text_table fallback language '{lang}' is not in languages"
            )));
        }
    }
    let mut keys = Vec::new();
    for r in req_arr(&o, "rows", "text_table")? {
        let ro = obj(&r, "text row")?;
        closed(&ro, &["key", "cells"], "text row")?;
        keys.push(req_str(&ro, "key", "text row")?);
        let cells = ro
            .get("cells")
            .ok_or_else(|| p("text row requires a 'cells' object"))?;
        let co = obj(cells, "text row cells")?;
        for (lang, text) in &co {
            if !languages.contains(lang) {
                return Err(p(format!(
                    "text row cell language '{lang}' is not in languages"
                )));
            }
            if !text.is_string() {
                return Err(p(format!(
                    "text row cell '{lang}' must be a string"
                )));
            }
        }
    }
    unique(&keys, "text_table rows")?;
    Ok(())
}

/// Fallback gaps of a validated text table: per row, the
/// declared languages (beyond the primary) with no cell. The
/// primary language is languages[fallback[0]] by the form's
/// definition; its absence is a decide() refusal, not a gap.
pub fn text_fallback_gaps(v: &Value) -> Vec<Value> {
    let mut gaps = Vec::new();
    let languages: Vec<String> = v
        .get("languages")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if let Some(rows) = v.get("rows").and_then(Value::as_array) {
        for row in rows {
            let key = row.get("key").and_then(Value::as_str).unwrap_or("");
            let cells = row.get("cells").and_then(Value::as_object);
            let missing: Vec<String> = languages
                .iter()
                .filter(|lang| {
                    cells
                        .map(|c| !c.contains_key(*lang))
                        .unwrap_or(true)
                })
                .cloned()
                .collect();
            if !missing.is_empty() {
                gaps.push(serde_json::json!({"key": key, "missing": missing}));
            }
        }
    }
    gaps
}

fn validate_card_table(v: &Value) -> Result<(), String> {
    let o = obj(v, "card_table")?;
    closed(&o, &["id", "tiers", "cards"], "card_table")?;
    req_id(&o, "card_table")?;
    let tiers = str_list(
        o.get("tiers")
            .ok_or_else(|| p("card_table requires a 'tiers' array"))?,
        "card_table tiers",
    )?;
    if tiers.is_empty() {
        return Err(p("card_table requires at least one rarity tier"));
    }
    unique(&tiers, "card_table tiers")?;
    let mut ids = Vec::new();
    for c in req_arr(&o, "cards", "card_table")? {
        let co = obj(&c, "card")?;
        closed(
            &co,
            &["id", "points", "rarity", "type", "scene_binding"],
            "card",
        )?;
        ids.push(req_id(&co, "card")?);
        req_num(&co, "points", "card")?;
        req_str(&co, "rarity", "card")?;
        req_str(&co, "type", "card")?;
        req_str(&co, "scene_binding", "card")?;
    }
    unique(&ids, "card_table cards")?;
    Ok(())
}

fn validate_chapter_hand(v: &Value) -> Result<(), String> {
    let o = obj(v, "chapter_hand")?;
    closed(
        &o,
        &["id", "card_table", "cards", "gate_flag", "played"],
        "chapter_hand",
    )?;
    req_id(&o, "chapter_hand")?;
    req_str(&o, "card_table", "chapter_hand")?;
    let cards = str_list(
        o.get("cards")
            .ok_or_else(|| p("chapter_hand requires a 'cards' array"))?,
        "chapter_hand cards",
    )?;
    if cards.is_empty() {
        return Err(p("chapter_hand requires at least one card"));
    }
    unique(&cards, "chapter_hand cards")?;
    req_str(&o, "gate_flag", "chapter_hand")?;
    if let Some(played) = o.get("played") {
        let played = str_list(played, "chapter_hand played")?;
        unique(&played, "chapter_hand played")?;
    }
    Ok(())
}

/// Structural validation for one kind. Called by the tool layer
/// before the Op is built; failures are params errors.
pub fn validate(kind: &str, v: &Value) -> Result<(), String> {
    match kind {
        "timetable" => validate_timetable(v),
        "stat_block" => validate_stat_block(v),
        "schedule" => validate_schedule(v),
        "minigame" => validate_minigame(v),
        "threshold_events" => validate_threshold_events(v),
        "run_config" => validate_run_config(v),
        "wave_table" => validate_wave_table(v),
        "card_offer" => validate_card_offer(v),
        "text_table" => validate_text_table(v),
        "card_table" => validate_card_table(v),
        "chapter_hand" => validate_chapter_hand(v),
        _ => unreachable!("unknown typed-table kind"),
    }
}

// ---------- per-form semantic decisions (domain refusals) ----------

fn decide_timetable(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    for e in arr(v, "entries") {
        let character = e.get("character").and_then(Value::as_str).unwrap_or("");
        if !character_exists(state, character) {
            return Err(refuse(
                "unknown_character",
                format!("timetable references unknown character '{character}'"),
            ));
        }
        let scene = e.get("scene").and_then(Value::as_str).unwrap_or("");
        if !node_exists(state, scene) {
            return Err(refuse(
                "unknown_node",
                format!("timetable references unknown scene node '{scene}'"),
            ));
        }
    }
    Ok(())
}

fn case_int(v: &Value, map: &str, resource: &str) -> i64 {
    v.get(map)
        .and_then(|m| m.get(resource))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

/// The battle/1 §7 transition algebra over one case row:
/// actual max = floor(base_max x (100 + total) / 100); on a
/// total increase the current scales by the delta factor for
/// HP and SP only — RULE-RESCALE-ASYMMETRY: the discipline
/// current does NOT scale on increase. Every current clamps
/// to [0, actual_max] after the change.
fn decide_stat_block_cases(v: &Value) -> Result<(), Refusal> {
    for c in arr(v, "cases") {
        let before = c.get("before").cloned().unwrap_or(Value::Null);
        for resource in ["hp", "sp", "discipline"] {
            let base = case_int(&before, "base_max", resource);
            let old_total = case_int(&before, "total_percent", resource);
            let new_total = case_int(c, "after_total_percent", resource);
            let current = case_int(&before, "current", resource);
            let old_max = base * (100 + old_total) / 100;
            let new_max = base * (100 + new_total) / 100;
            let mut computed = current;
            if new_total > old_total && resource != "discipline" && old_max > 0 {
                computed = current * new_max / old_max;
            }
            computed = computed.clamp(0, new_max.max(0));
            let expected = case_int(c, "expected_current", resource);
            if expected != computed {
                if resource == "discipline" && new_total > old_total {
                    return Err(refuse(
                        "rescale_discipline_scaled",
                        format!(
                            "stat_block case '{}' scales the discipline current on a total increase ({} -> {expected}); RULE-RESCALE-ASYMMETRY (battle/1 §7): discipline does not rescale",
                            c.get("id").and_then(Value::as_str).unwrap_or(""),
                            current
                        ),
                    ));
                }
                return Err(refuse(
                    "stat_transition_mismatch",
                    format!(
                        "stat_block case '{}' expects {resource} current {expected} but the battle/1 §7 algebra gives {computed}",
                        c.get("id").and_then(Value::as_str).unwrap_or("")
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn decide_stat_block(v: &Value) -> Result<(), Refusal> {
    decide_stat_block_cases(v)?;
    for s in arr(v, "stats") {
        let name = s.get("name").and_then(Value::as_str).unwrap_or("");
        let min = s.get("min").and_then(Value::as_f64).unwrap_or(0.0);
        let max = s.get("max").and_then(Value::as_f64).unwrap_or(0.0);
        if min > max {
            return Err(refuse(
                "stat_range_invalid",
                format!("stat '{name}' has min {min} greater than max {max}"),
            ));
        }
    }
    Ok(())
}

fn decide_schedule(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    for e in arr(v, "one_shot_events") {
        let target = e.get("target").and_then(Value::as_str).unwrap_or("");
        if !node_exists(state, target) {
            return Err(refuse(
                "unknown_node",
                format!("one-shot event references unknown node '{target}'"),
            ));
        }
    }
    for g in arr(v, "location_gates") {
        let flag = g.get("requires_flag").and_then(Value::as_str).unwrap_or("");
        if !flag_declared(state, flag) {
            return Err(undeclared_flag(flag));
        }
    }
    Ok(())
}

fn decide_minigame(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    if let Some(outcomes) = v.get("outcomes").and_then(Value::as_object) {
        for side in ["win", "fail"] {
            if let Some(effects) = outcomes
                .get(side)
                .and_then(|s| s.get("effects"))
                .and_then(Value::as_array)
            {
                for e in effects {
                    let kind = e.get("kind").and_then(Value::as_str).unwrap_or("");
                    let target = e.get("target").and_then(Value::as_str).unwrap_or("");
                    match kind {
                        "flag" if !flag_declared(state, target) => {
                            return Err(undeclared_flag(target));
                        }
                        "stat" if !stat_declared(state, target) => {
                            return Err(refuse(
                                "unknown_stat",
                                format!(
                                    "minigame effect references stat '{target}', which no declared stat block carries"
                                ),
                            ));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(())
}

fn decide_threshold_events(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let meter = v.get("meter").and_then(Value::as_str).unwrap_or("");
    if !stat_declared(state, meter) {
        return Err(refuse(
            "unknown_stat",
            format!(
                "threshold meter '{meter}' is not a stat in any declared stat block"
            ),
        ));
    }
    let mut prev: Option<f64> = None;
    for t in arr(v, "thresholds") {
        let at = t.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        if let Some(p) = prev
            && at <= p
        {
            return Err(refuse(
                "threshold_order_invalid",
                format!(
                    "thresholds must be strictly increasing: {at} does not exceed {p}"
                ),
            ));
        }
        prev = Some(at);
    }
    Ok(())
}

fn decide_run_config(v: &Value) -> Result<(), Refusal> {
    let o = v.as_object().expect("validated object");
    let get = |k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    if get("base_budget") < 0.0 {
        return Err(refuse(
            "run_rate_out_of_range",
            "run_config base_budget must be >= 0",
        ));
    }
    if !(0.0..=10.0).contains(&get("growth_rate")) {
        return Err(refuse(
            "run_rate_out_of_range",
            "run_config growth_rate must be within 0..=10",
        ));
    }
    for key in ["defeat_rate", "refund_rate", "defection_rate"] {
        if !(0.0..=1.0).contains(&get(key)) {
            return Err(refuse(
                "run_rate_out_of_range",
                format!("run_config {key} must be within 0.0..=1.0"),
            ));
        }
    }
    if get("placement_step") < 0.0 {
        return Err(refuse(
            "run_rate_out_of_range",
            "run_config placement_step must be >= 0",
        ));
    }
    if o.get("unit_cap").and_then(Value::as_i64).unwrap_or(0) < 1 {
        return Err(refuse(
            "run_rate_out_of_range",
            "run_config unit_cap must be >= 1",
        ));
    }
    if o.get("defection_cap").and_then(Value::as_i64).unwrap_or(0) < 0 {
        return Err(refuse(
            "run_rate_out_of_range",
            "run_config defection_cap must be >= 0",
        ));
    }
    Ok(())
}

fn decide_wave_table(v: &Value) -> Result<(), Refusal> {
    let mut prev_to: Option<i64> = None;
    for t in arr(v, "tiers") {
        let from = t.get("from_wave").and_then(Value::as_i64).unwrap_or(0);
        let to = t.get("to_wave").and_then(Value::as_i64).unwrap_or(0);
        if from < 1 || to < from {
            return Err(refuse(
                "wave_interval_invalid",
                format!(
                    "wave tier interval {from}..={to} is empty or starts before wave 1"
                ),
            ));
        }
        if let Some(p) = prev_to
            && from <= p
        {
            return Err(refuse(
                "wave_interval_invalid",
                format!(
                    "wave tiers must be ordered and non-overlapping: tier starting at {from} overlaps or follows a tier ending at {p}"
                ),
            ));
        }
        prev_to = Some(to);
    }
    Ok(())
}

fn decide_card_offer(v: &Value) -> Result<(), Refusal> {
    let o = v.as_object().expect("validated object");
    let geti = |k: &str| o.get(k).and_then(Value::as_i64).unwrap_or(0);
    if geti("every_k_waves") < 1 || geti("offered") < 1 {
        return Err(refuse(
            "card_offer_invalid",
            "card_offer every_k_waves and offered must each be >= 1",
        ));
    }
    if geti("choose_n") < 1 || geti("choose_n") > geti("offered") {
        return Err(refuse(
            "card_offer_invalid",
            format!(
                "card_offer choose_n {} must be within 1..=offered {}",
                geti("choose_n"),
                geti("offered")
            ),
        ));
    }
    if o.get("skip_pays").and_then(Value::as_f64).unwrap_or(0.0) < 0.0 {
        return Err(refuse(
            "card_offer_invalid",
            "card_offer skip_pays must be >= 0",
        ));
    }
    Ok(())
}

fn decide_text_table(v: &Value) -> Result<(), Refusal> {
    let primary = v
        .get("fallback")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    for row in arr(v, "rows") {
        let key = row.get("key").and_then(Value::as_str).unwrap_or("");
        let has_primary = row
            .get("cells")
            .and_then(Value::as_object)
            .map(|c| c.get(&primary).and_then(Value::as_str).is_some())
            .unwrap_or(false);
        if !has_primary {
            return Err(refuse(
                "text_primary_missing",
                format!(
                    "text row '{key}' has no cell in the primary language '{primary}'"
                ),
            ));
        }
    }
    Ok(())
}

fn decide_card_table(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let tiers: Vec<String> = v
        .get("tiers")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    for c in arr(v, "cards") {
        let id = c.get("id").and_then(Value::as_str).unwrap_or("");
        let rarity = c.get("rarity").and_then(Value::as_str).unwrap_or("");
        if !tiers.iter().any(|t| t == rarity) {
            return Err(refuse(
                "card_rarity_unknown",
                format!("card '{id}' rarity '{rarity}' is not one of the table's tiers"),
            ));
        }
        let points = c.get("points").and_then(Value::as_f64).unwrap_or(0.0);
        if points < 0.0 {
            return Err(refuse(
                "card_points_invalid",
                format!("card '{id}' points must be >= 0, got {points}"),
            ));
        }
        let binding = c.get("scene_binding").and_then(Value::as_str).unwrap_or("");
        if !node_exists(state, binding) {
            return Err(refuse(
                "unknown_node",
                format!("card '{id}' scene_binding references unknown node '{binding}'"),
            ));
        }
    }
    Ok(())
}

fn decide_chapter_hand(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let table_id = v.get("card_table").and_then(Value::as_str).unwrap_or("");
    let Some(table) = find_by_id(state.doc("systems"), "card_tables", table_id) else {
        return Err(refuse(
            "unknown_card_table",
            format!("chapter hand references undeclared card table '{table_id}'"),
        ));
    };
    let table_cards: Vec<String> = arr(table, "cards")
        .iter()
        .filter_map(|c| c.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    for card in arr(v, "cards") {
        let id = card.as_str().unwrap_or("");
        if !table_cards.iter().any(|c| c == id) {
            return Err(refuse(
                "card_not_in_table",
                format!("chapter hand card '{id}' is not in card table '{table_id}'"),
            ));
        }
    }
    let flag = v.get("gate_flag").and_then(Value::as_str).unwrap_or("");
    if !flag_declared(state, flag) {
        return Err(undeclared_flag(flag));
    }
    if let Some(played) = v.get("played").and_then(Value::as_array) {
        for entry in played {
            let id = entry.as_str().unwrap_or("");
            let in_hand = arr(v, "cards").iter().any(|c| c.as_str() == Some(id));
            if !in_hand {
                return Err(refuse(
                    "card_not_in_hand",
                    format!("chapter hand played entry '{id}' is not one of the hand's cards"),
                ));
            }
        }
    }
    Ok(())
}

/// Semantic decision for one kind, run by the gate.
pub fn decide(state: &ProjectState, kind: &str, v: &Value) -> Result<(), Refusal> {
    match kind {
        "timetable" => decide_timetable(state, v),
        "stat_block" => decide_stat_block(v),
        "schedule" => decide_schedule(state, v),
        "minigame" => decide_minigame(state, v),
        "threshold_events" => decide_threshold_events(state, v),
        "run_config" => decide_run_config(v),
        "wave_table" => decide_wave_table(v),
        "card_offer" => decide_card_offer(v),
        "text_table" => decide_text_table(v),
        "card_table" => decide_card_table(state, v),
        "chapter_hand" => decide_chapter_hand(state, v),
        _ => unreachable!("unknown typed-table kind"),
    }
}

/// Apply for one kind: upsert by id into the kind's array in
/// the systems document.
pub fn apply(state: &mut ProjectState, kind: &str, v: Value) {
    // M-27 extension: a stat block stores each percent-carrying
    // stat's derived total beside its summands —
    // total_percent = upgraded_percent + buffed_percent
    // (battle/1 §7 Total rule), computed here so no consumer
    // re-derives it differently.
    let v = if kind == "stat_block" {
        let mut v = v;
        if let Some(stats) = v.get_mut("stats").and_then(Value::as_array_mut) {
            for s in stats.iter_mut() {
                let total = s.get("percent").and_then(|pc| {
                    let up = pc.get("upgraded_percent").and_then(Value::as_i64)?;
                    let buffed = pc.get("buffed_percent").and_then(Value::as_i64)?;
                    Some(up + buffed)
                });
                if let (Some(t), Some(so)) = (total, s.as_object_mut()) {
                    so.insert("total_percent".to_string(), Value::from(t));
                }
            }
        }
        v
    } else {
        v
    };
    let id = v
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let doc = state.doc_mut("systems");
    let array = array_name(kind);
    match crate::model::find_by_id_mut(doc, array, &id) {
        Some(slot) => *slot = v,
        None => crate::model::arr_mut(doc, array).push(v),
    }
}
