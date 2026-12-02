//! Game-system pattern evaluators (group 18, AGW Phase-3
//! adaptation lane P3-3): four generalized, game-agnostic
//! pattern families harvested as *mechanisms only* from the
//! Adult Games Week 2026 census (origin_lane
//! agw-review-20261201). Nothing here carries any source game's
//! content, names, or data — each tool takes its whole game
//! configuration (species catalogue, tool recipes, race
//! segments, conversion recipes, minigame record) as arguments.
//!
//! Patterns:
//! - `photo_score_submission` — photography scoring + the
//!   encyclopaedia submission loop: shoot -> judged suitability
//!   -> catalogue completion. (Mechanism source: Sapphire
//!   Safari, census #17, batch-01 ADOPT.) Bloch: **sfw** —
//!   wildlife-photography scoring is a general mechanism.
//! - `exploration_economy_plan` — the exploration-economy
//!   gating loop: artifact-sell income converts into crafted
//!   traversal tools that gate new areas. (Mechanism source:
//!   Treasure of Nadia, census #5, batch-01 ADAPT.) Bloch:
//!   **sfw** — an exploration economy is a general mechanism.
//! - `race_run_sequence` — a vehicle contest authored as a
//!   timed choice sequence + shift-timing inputs inside a VN
//!   engine, with a betting side-economy. (Mechanism source:
//!   Race of Life - Act 1, census #13, batch-01 ADAPT.)
//!   Bloch: **nsfw** (harvested in the adult-VN lane; the
//!   betting economy is labelled with its lane).
//! - `conversion_plan` — two-phase resource conversion: phase-1
//!   (e.g. combat) loot is literally the phase-2 (management)
//!   input, converted by ordered recipes. (Mechanism source:
//!   Rebirth Pub, census #11, batch-01 ADAPT.) Bloch: **nsfw**.
//! - `minigame_autoclear` — the anti-grind rule from the same
//!   source: after one manual completion, a minigame may
//!   auto-clear paying out at the player's best previous
//!   record — never more, never less. Bloch: **nsfw**.
//!
//! All five are READ tools in the rig-instrument sense: pure,
//! deterministic, bounded (every list is capped), no store
//! state, no decide() gate, no writes. Same inputs -> same
//! outputs, byte for byte (the twin-run tests pin this).

use serde_json::{json, Map, Value};

use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

const MAX_ITEMS: usize = 64;
const MAX_MONEY: i64 = 1_000_000_000;

fn params(message: impl Into<String>) -> ToolFailure {
    ToolFailure::params(message)
}

fn obj(args: &Value) -> R<Map<String, Value>> {
    args.as_object()
        .cloned()
        .ok_or_else(|| params("arguments must be a JSON object"))
}

fn req_str(map: &Map<String, Value>, key: &str) -> R<String> {
    match map.get(key).and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(params(format!("missing or empty string argument: {key}"))),
    }
}

fn req_arr(map: &Map<String, Value>, key: &str) -> R<Vec<Value>> {
    match map.get(key).and_then(Value::as_array) {
        Some(a) if a.len() <= MAX_ITEMS => Ok(a.clone()),
        Some(_) => Err(params(format!(
            "argument {key} exceeds {MAX_ITEMS} entries"
        ))),
        None => Err(params(format!("missing or non-array argument: {key}"))),
    }
}

fn opt_arr(map: &Map<String, Value>, key: &str) -> R<Vec<Value>> {
    match map.get(key) {
        None => Ok(Vec::new()),
        Some(_) => req_arr(map, key),
    }
}

fn req_obj_field(v: &Value, what: &str) -> R<Map<String, Value>> {
    v.as_object()
        .cloned()
        .ok_or_else(|| params(format!("{what} must be a JSON object")))
}

fn field_str(o: &Map<String, Value>, key: &str, what: &str) -> R<String> {
    match o.get(key).and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(params(format!(
            "{what} requires a non-empty string '{key}'"
        ))),
    }
}

fn field_int(o: &Map<String, Value>, key: &str, what: &str) -> R<i64> {
    match o.get(key).and_then(Value::as_i64) {
        Some(n) if (0..=MAX_MONEY).contains(&n) => Ok(n),
        _ => Err(params(format!(
            "{what} requires an integer '{key}' in 0..={MAX_MONEY}"
        ))),
    }
}

fn opt_int(o: &Map<String, Value>, key: &str, default: i64, what: &str) -> R<i64> {
    match o.get(key) {
        None => Ok(default),
        Some(_) => field_int(o, key, what),
    }
}

fn field_frac(o: &Map<String, Value>, key: &str, what: &str) -> R<f64> {
    match o.get(key).and_then(Value::as_f64) {
        Some(x) if (0.0..=1.0).contains(&x) => Ok(x),
        _ => Err(params(format!(
            "{what} requires a number '{key}' in 0.0..=1.0"
        ))),
    }
}

fn field_bool(o: &Map<String, Value>, key: &str, what: &str) -> R<bool> {
    match o.get(key).and_then(Value::as_bool) {
        Some(b) => Ok(b),
        _ => Err(params(format!("{what} requires a boolean '{key}'"))),
    }
}

fn str_list(v: Option<&Value>, what: &str) -> R<Vec<String>> {
    match v {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) if a.len() <= MAX_ITEMS => {
            let mut out = Vec::new();
            for item in a {
                match item.as_str() {
                    Some(s) if !s.is_empty() => out.push(s.to_string()),
                    _ => return Err(params(format!("{what} entries must be non-empty strings"))),
                }
            }
            Ok(out)
        }
        Some(_) => Err(params(format!("{what} must be an array of strings"))),
    }
}

fn qty_map(v: &Value, what: &str) -> R<Vec<(String, i64)>> {
    let o = req_obj_field(v, what)?;
    if o.len() > MAX_ITEMS {
        return Err(params(format!("{what} exceeds {MAX_ITEMS} entries")));
    }
    let mut out = Vec::new();
    for (k, val) in &o {
        match val.as_i64() {
            Some(n) if (0..=MAX_MONEY).contains(&n) => out.push((k.clone(), n)),
            _ => {
                return Err(params(format!(
                    "{what} quantity for '{k}' must be an integer in 0..={MAX_MONEY}"
                )));
            }
        }
    }
    out.sort();
    Ok(out)
}

// ---------- 1. photography scoring + encyclopaedia loop ----------

/// Score one shot and fold it into the catalogue. The score is
/// round(100 * (0.35*sharpness + 0.25*subject_fraction +
/// 0.25*distance_score + 0.15 when the behaviour is natural)),
/// minus 25 if occluded, clamped to 0..=100. Suitable iff a
/// subject is present and score >= min_score (default 60). A
/// suitable shot of an uncatalogued species catalogues it;
/// completion is recomputed mechanically.
pub fn photo_score_submission(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let shot = req_obj_field(
        map.get("shot")
            .ok_or_else(|| params("missing argument: shot"))?,
        "shot",
    )?;
    let species = field_str(&shot, "species", "shot")?;
    let _behaviour = field_str(&shot, "behaviour", "shot")?;
    let sharpness = field_frac(&shot, "sharpness", "shot")?;
    let subject_fraction = field_frac(&shot, "subject_fraction", "shot")?;
    let distance_score = field_frac(&shot, "distance_score", "shot")?;
    let natural = field_bool(&shot, "behaviour_natural", "shot")?;
    let occluded = field_bool(&shot, "occluded", "shot")?;
    let subject_present = field_bool(&shot, "subject_present", "shot")?;
    let min_score = opt_int(&map, "min_score", 60, "arguments")?;
    if min_score > 100 {
        return Err(params("min_score must be in 0..=100"));
    }
    let catalogue = str_list(map.get("catalogue_species"), "catalogue_species")?;
    if catalogue.is_empty() {
        return Err(params("catalogue_species must name at least one species"));
    }
    let submitted = str_list(map.get("submitted_species"), "submitted_species")?;
    if !catalogue.contains(&species) {
        return Err(ToolFailure::domain(
            "unknown_species",
            format!("shot species '{species}' is not in the catalogue"),
        ));
    }
    let raw = 100.0
        * (0.35 * sharpness
            + 0.25 * subject_fraction
            + 0.25 * distance_score
            + if natural { 0.15 } else { 0.0 });
    let mut score = raw.round() as i64;
    if occluded {
        score -= 25;
    }
    score = score.clamp(0, 100);
    let mut reasons: Vec<String> = Vec::new();
    if !subject_present {
        reasons.push("no subject in frame".to_string());
    }
    if occluded {
        reasons.push("subject occluded (-25)".to_string());
    }
    if score < min_score {
        reasons.push(format!(
            "score {score} below suitability threshold {min_score}"
        ));
    }
    let suitable = subject_present && score >= min_score;
    let already = submitted.contains(&species);
    let newly = suitable && !already;
    let mut after: Vec<String> = submitted.clone();
    if newly {
        after.push(species.clone());
    }
    after.sort();
    after.dedup();
    let total = catalogue.len() as i64;
    let done = after.iter().filter(|s| catalogue.contains(s)).count() as i64;
    Ok(json!({
        "pattern": "photography-scoring-encyclopaedia/1",
        "origin_lane": "agw-review-20261201",
        "content_label": "sfw",
        "species": species,
        "score": score,
        "suitable": suitable,
        "reasons": reasons,
        "newly_catalogued": newly,
        "catalogue": {
            "total_species": total,
            "catalogued_before": submitted.iter().filter(|s| catalogue.contains(s)).count(),
            "catalogued_after": done,
            "completion_pct": if total == 0 { 0 } else { done * 100 / total },
            "complete": done == total,
        },
    }))
}

// ---------- 2. exploration-economy gating loop ----------

/// Sell the artifact haul, then greedily craft traversal tools
/// (deterministic: passes in ascending tool-id order, each pass
/// buys every affordable tool whose prerequisites are owned,
/// until a pass buys nothing). Areas unlock when every required
/// tool is owned. Income converts into *capability*, and the
/// plan names exactly which areas stay locked and why.
pub fn exploration_economy_plan(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let currency = opt_int(&map, "currency", 0, "arguments")?;
    let artifacts = opt_arr(&map, "artifacts")?;
    let mut income: i64 = 0;
    for a in &artifacts {
        let ao = req_obj_field(a, "artifact")?;
        field_str(&ao, "id", "artifact")?;
        income = income
            .checked_add(field_int(&ao, "value", "artifact")?)
            .ok_or_else(|| params("artifact income overflow"))?;
    }
    let tools = req_arr(&map, "tools")?;
    let mut tool_defs: Vec<(String, i64, Vec<String>)> = Vec::new();
    for t in &tools {
        let to = req_obj_field(t, "tool")?;
        let id = field_str(&to, "id", "tool")?;
        let cost = field_int(&to, "cost", "tool")?;
        let requires = str_list(to.get("requires"), "tool.requires")?;
        if tool_defs.iter().any(|(x, _, _)| *x == id) {
            return Err(params(format!("duplicate tool id: {id}")));
        }
        tool_defs.push((id, cost, requires));
    }
    tool_defs.sort();
    let areas = opt_arr(&map, "areas")?;
    let mut area_defs: Vec<(String, Vec<String>)> = Vec::new();
    for a in &areas {
        let ao = req_obj_field(a, "area")?;
        let id = field_str(&ao, "id", "area")?;
        let requires = str_list(ao.get("requires_tools"), "area.requires_tools")?;
        area_defs.push((id, requires));
    }
    area_defs.sort();
    let mut funds = currency
        .checked_add(income)
        .ok_or_else(|| params("funds overflow"))?;
    let funds_start = funds;
    let mut owned: Vec<String> = Vec::new();
    let mut order: Vec<String> = Vec::new();
    loop {
        let mut bought = false;
        for (id, cost, requires) in &tool_defs {
            if owned.contains(id) {
                continue;
            }
            if requires.iter().all(|r| owned.contains(r)) && *cost <= funds {
                funds -= cost;
                owned.push(id.clone());
                order.push(id.clone());
                bought = true;
            }
        }
        if !bought {
            break;
        }
    }
    owned.sort();
    let mut unlocked: Vec<String> = Vec::new();
    let mut locked: Vec<Value> = Vec::new();
    for (id, requires) in &area_defs {
        let missing: Vec<String> = requires
            .iter()
            .filter(|r| !owned.contains(r))
            .cloned()
            .collect();
        if missing.is_empty() {
            unlocked.push(id.clone());
        } else {
            locked.push(json!({"area": id, "missing_tools": missing}));
        }
    }
    let uncrafted: Vec<String> = tool_defs
        .iter()
        .map(|(id, _, _)| id.clone())
        .filter(|id| !owned.contains(id))
        .collect();
    Ok(json!({
        "pattern": "exploration-economy-gating/1",
        "origin_lane": "agw-review-20261201",
        "content_label": "sfw",
        "funds_start": funds_start,
        "artifact_income": income,
        "funds_end": funds,
        "purchase_order": order,
        "owned_tools": owned,
        "uncrafted_tools": uncrafted,
        "unlocked_areas": unlocked,
        "locked_areas": locked,
    }))
}

// ---------- 3. race as timed choice sequence + betting ----------

/// Resolve one authored race: per segment, a decision is worth
/// 50 points iff it is correct AND inside the decision window;
/// a shift is worth up to 50 points, full inside the tolerance
/// around the ideal shift point, decaying linearly to 0 at
/// twice the tolerance. The winner is the highest total (ties
/// broken by entrant id, deterministically). An optional bet
/// pays stake * odds_bp / 10000 when the backed entrant wins.
pub fn race_run_sequence(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let segments = req_arr(&map, "segments")?;
    if segments.is_empty() {
        return Err(params("segments must name at least one segment"));
    }
    let inputs = req_arr(&map, "inputs")?;
    let mut input_by_segment: Vec<(String, i64, bool, i64)> = Vec::new();
    for i in &inputs {
        let io = req_obj_field(i, "input")?;
        input_by_segment.push((
            field_str(&io, "segment", "input")?,
            field_int(&io, "response_ms", "input")?,
            field_bool(&io, "decision_correct", "input")?,
            field_int(&io, "shift_ms", "input")?,
        ));
    }
    let mut breakdown: Vec<Value> = Vec::new();
    let mut total: i64 = 0;
    for s in &segments {
        let so = req_obj_field(s, "segment")?;
        let id = field_str(&so, "id", "segment")?;
        let window = field_int(&so, "decision_window_ms", "segment")?;
        let ideal = field_int(&so, "shift_ideal_ms", "segment")?;
        let tol = field_int(&so, "shift_tolerance_ms", "segment")?;
        if tol == 0 {
            return Err(params(format!(
                "segment {id}: shift_tolerance_ms must be > 0"
            )));
        }
        let found = input_by_segment.iter().find(|(seg, _, _, _)| *seg == id);
        let (decision_points, shift_points) = match found {
            None => (0, 0),
            Some((_, response, correct, shift)) => {
                let d = if *correct && *response <= window {
                    50
                } else {
                    0
                };
                let err = (shift - ideal).abs();
                let sh = if err <= tol {
                    50
                } else if err >= 2 * tol {
                    0
                } else {
                    50 * (2 * tol - err) / tol
                };
                (d, sh)
            }
        };
        total += decision_points + shift_points;
        breakdown.push(json!({
            "segment": id,
            "decision_points": decision_points,
            "shift_points": shift_points,
            "points": decision_points + shift_points,
            "input_present": found.is_some(),
        }));
    }
    let rivals = opt_arr(&map, "rivals")?;
    let mut standings: Vec<(String, i64)> = vec![("player".to_string(), total)];
    for r in &rivals {
        let ro = req_obj_field(r, "rival")?;
        standings.push((
            field_str(&ro, "id", "rival")?,
            field_int(&ro, "score", "rival")?,
        ));
    }
    standings.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let winner = standings[0].0.clone();
    let position = standings
        .iter()
        .position(|(id, _)| id == "player")
        .map(|p| p + 1)
        .unwrap_or(0);
    let bet = match map.get("bet") {
        None => Value::Null,
        Some(b) => {
            let bo = req_obj_field(b, "bet")?;
            let entrant = field_str(&bo, "entrant", "bet")?;
            let stake = field_int(&bo, "stake", "bet")?;
            let odds_bp = field_int(&bo, "odds_bp", "bet")?;
            let won = entrant == winner;
            let payout = if won { stake * odds_bp / 10_000 } else { 0 };
            json!({
                "entrant": entrant,
                "stake": stake,
                "odds_bp": odds_bp,
                "won": won,
                "payout": payout,
                "net": payout - stake,
            })
        }
    };
    Ok(json!({
        "pattern": "race-timed-choice-sequence/1",
        "origin_lane": "agw-review-20261201",
        "content_label": "nsfw",
        "total_score": total,
        "segments": breakdown,
        "standings": standings.iter().map(|(id, s)| json!({"entrant": id, "score": s})).collect::<Vec<_>>(),
        "winner": winner,
        "player_position": position,
        "bet": bet,
    }))
}

// ---------- 4a. two-phase resource conversion ----------

/// Apply conversion recipes in authored order against the
/// phase-1 inventory: each recipe runs as many full times as
/// its inputs allow, consumes them, and adds its outputs —
/// which may feed later recipes (the chain is the point).
/// `price` on a recipe prices one full run's output bundle.
pub fn conversion_plan(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let inv_raw = map
        .get("inventory")
        .ok_or_else(|| params("missing argument: inventory"))?;
    let mut inventory: Vec<(String, i64)> = qty_map(inv_raw, "inventory")?;
    let recipes = req_arr(&map, "recipes")?;
    let mut runs_out: Vec<Value> = Vec::new();
    let mut revenue: i64 = 0;
    for r in &recipes {
        let ro = req_obj_field(r, "recipe")?;
        let id = field_str(&ro, "id", "recipe")?;
        let requires = qty_map(
            ro.get("requires")
                .ok_or_else(|| params(format!("recipe {id} requires 'requires'")))?,
            "recipe.requires",
        )?;
        let yields = qty_map(
            ro.get("yields")
                .ok_or_else(|| params(format!("recipe {id} requires 'yields'")))?,
            "recipe.yields",
        )?;
        if requires.is_empty() {
            return Err(params(format!("recipe {id}: requires must not be empty")));
        }
        let price = opt_int(&ro, "price", 0, "recipe")?;
        let mut runs = i64::MAX;
        for (item, need) in &requires {
            if *need == 0 {
                continue;
            }
            let have = inventory
                .iter()
                .find(|(k, _)| k == item)
                .map(|(_, q)| *q)
                .unwrap_or(0);
            runs = runs.min(have / need);
        }
        if runs == i64::MAX {
            runs = 0;
        }
        for (item, need) in &requires {
            if let Some(slot) = inventory.iter_mut().find(|(k, _)| k == item) {
                slot.1 -= need * runs;
            }
        }
        let mut produced: Vec<(String, i64)> = Vec::new();
        for (item, qty) in &yields {
            let made = qty * runs;
            match inventory.iter_mut().find(|(k, _)| k == item) {
                Some(slot) => slot.1 += made,
                None => inventory.push((item.clone(), made)),
            }
            produced.push((item.clone(), made));
        }
        revenue += price * runs;
        runs_out.push(json!({
            "recipe": id,
            "runs": runs,
            "produced": produced.iter().map(|(k, q)| json!({"item": k, "qty": q})).collect::<Vec<_>>(),
            "revenue": price * runs,
        }));
    }
    inventory.retain(|(_, q)| *q > 0);
    inventory.sort();
    Ok(json!({
        "pattern": "two-phase-resource-conversion/1",
        "origin_lane": "agw-review-20261201",
        "content_label": "nsfw",
        "recipes": runs_out,
        "remaining_inventory": inventory.iter().map(|(k, q)| json!({"item": k, "qty": q})).collect::<Vec<_>>(),
        "total_revenue": revenue,
    }))
}

// ---------- 4b. minigame auto-clear at best record ----------

/// The anti-grind rule: a minigame that has been completed
/// manually at least once may auto-clear, paying out at the
/// player's best previous record (best_record * rate, capped
/// when a cap is given). A later worse manual run never lowers
/// the payout basis; an unplayed minigame cannot auto-clear.
pub fn minigame_autoclear(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let minigame = req_str(&map, "minigame")?;
    let manual_plays = field_int(&map, "manual_plays", "arguments")?;
    let best_record = field_int(&map, "best_record", "arguments")?;
    let rate = opt_int(&map, "rate", 1, "arguments")?;
    let cap = opt_int(&map, "cap", 0, "arguments")?;
    if manual_plays == 0 {
        return Ok(json!({
            "pattern": "minigame-autoclear-best-record/1",
            "origin_lane": "agw-review-20261201",
            "content_label": "nsfw",
            "minigame": minigame,
            "available": false,
            "reason": "no manual completion on record; auto-clear unlocks after one manual play",
            "payout": 0,
        }));
    }
    let raw = best_record * rate;
    let (payout, capped) = if cap > 0 && raw > cap {
        (cap, true)
    } else {
        (raw, false)
    };
    Ok(json!({
        "pattern": "minigame-autoclear-best-record/1",
        "origin_lane": "agw-review-20261201",
        "content_label": "nsfw",
        "minigame": minigame,
        "available": true,
        "basis_best_record": best_record,
        "rate": rate,
        "capped": capped,
        "payout": payout,
    }))
}
