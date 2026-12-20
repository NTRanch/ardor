//! Typed-form gates & galleries (group 3, extraction-adaptation
//! Lane E): five typed validators over authored gate payloads —
//! unlock gates, condition-gated galleries, sequential unlock
//! chains, character age gates, and per-character stage gates.
//! Mechanism only: every payload is caller-authored data;
//! nothing here carries any source title's content.
//!
//! The composition base is the **condition shape** shared by
//! M-02 / M-15 / M-43: a condition names one declared state
//! field — a flag declared with `declare_flag`, or a stat in a
//! declared stat block — plus an operator. A flag field takes
//! `is_true` / `is_false`; a stat field takes `at_least` /
//! `at_most` / `equals` with a numeric `value`. A condition
//! naming a field that is neither is refused
//! (`undeclared_state_field`); an operator that does not fit
//! the field's kind is refused (`condition_op_invalid`).
//!
//! Discipline, following `canon` and `tables`:
//! - `validate` is structural: required fields, types, closed
//!   key sets, closed vocabularies, bounded lists. Failures are
//!   params errors, raised before an Op is even built.
//! - `decide` is semantic: references must resolve (cast, graph
//!   nodes, declared flags / stats / unlock gates) and each
//!   form's ordering/range laws must hold. Failures are typed
//!   domain refusals through the gate, so a refused write
//!   leaves project state byte-identical.
//! - `apply` upserts the payload by id into its array in the
//!   systems document (the age gate normalises its record:
//!   effective birthdate / min_age / as_of are stored).
//!
//! Kinds (the `kind` strings are internal wiring):
//! unlock_gate, gallery, unlock_chain, age_gate, stage_gate.

use serde_json::{Map, Value};

use crate::gate::Refusal;
use crate::model::{arr, find_by_id, is_valid_id};
use crate::store::ProjectState;

const MAX_ITEMS: usize = 256;

/// The systems-document array a kind stores into.
pub fn array_name(kind: &str) -> &'static str {
    match kind {
        "unlock_gate" => "unlock_gates",
        "gallery" => "galleries",
        "unlock_chain" => "unlock_chains",
        "age_gate" => "age_gates",
        "stage_gate" => "stage_gates",
        _ => unreachable!("unknown typed-gate kind"),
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
        None => Ok(None),
        Some(_) => req_str(o, key, what).map(Some),
    }
}

fn req_arr(o: &Map<String, Value>, key: &str, what: &str) -> Result<Vec<Value>, String> {
    match o.get(key).and_then(Value::as_array) {
        Some(a) if a.len() <= MAX_ITEMS => Ok(a.clone()),
        Some(_) => Err(p(format!("{what} '{key}' exceeds {MAX_ITEMS} entries"))),
        None => Err(p(format!("{what} requires an array '{key}'"))),
    }
}

fn req_num(o: &Map<String, Value>, key: &str, what: &str) -> Result<f64, String> {
    match o.get(key).and_then(Value::as_f64) {
        Some(n) if n.is_finite() => Ok(n),
        _ => Err(p(format!("{what} requires a finite number '{key}'"))),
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

fn stat_declared(state: &ProjectState, name: &str) -> bool {
    arr(state.doc("systems"), "stat_blocks").iter().any(|b| {
        arr(b, "stats")
            .iter()
            .any(|s| s.get("name").and_then(Value::as_str) == Some(name))
    })
}

fn unlock_gate_declared(state: &ProjectState, id: &str) -> bool {
    find_by_id(state.doc("systems"), "unlock_gates", id).is_some()
}

/// The kind of a declared state field: `flag` (declared flag),
/// `stat` (stat in a declared stat block), or neither.
enum FieldKind {
    Flag,
    Stat,
    Undeclared,
}

fn field_kind(state: &ProjectState, field: &str) -> FieldKind {
    if flag_declared(state, field) {
        FieldKind::Flag
    } else if stat_declared(state, field) {
        FieldKind::Stat
    } else {
        FieldKind::Undeclared
    }
}

// ---------- the shared condition shape (M-02 base) ----------

const FLAG_OPS: [&str; 2] = ["is_true", "is_false"];
const STAT_OPS: [&str; 3] = ["at_least", "at_most", "equals"];

fn validate_conditions(v: &Value, what: &str) -> Result<(), String> {
    for c in v.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let co = obj(c, what)?;
        closed(&co, &["field", "op", "value"], what)?;
        req_str(&co, "field", what)?;
        let op = req_str(&co, "op", what)?;
        if FLAG_OPS.contains(&op.as_str()) {
            if co.contains_key("value") {
                return Err(p(format!("{what} with op '{op}' takes no 'value'")));
            }
        } else if STAT_OPS.contains(&op.as_str()) {
            req_num(&co, "value", what)?;
        } else {
            return Err(p(format!(
                "{what} op must be one of is_true, is_false, at_least, at_most, equals: {op}"
            )));
        }
    }
    Ok(())
}

fn decide_conditions(state: &ProjectState, v: &Value, what: &str) -> Result<(), Refusal> {
    for c in v.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let field = c.get("field").and_then(Value::as_str).unwrap_or("");
        let op = c.get("op").and_then(Value::as_str).unwrap_or("");
        match field_kind(state, field) {
            FieldKind::Undeclared => {
                return Err(refuse(
                    "undeclared_state_field",
                    format!(
                        "{what} names state field '{field}', which is neither a declared flag nor a stat in a declared stat block"
                    ),
                ));
            }
            FieldKind::Flag if !FLAG_OPS.contains(&op) => {
                return Err(refuse(
                    "condition_op_invalid",
                    format!(
                        "{what} applies numeric op '{op}' to flag field '{field}'; flag fields take is_true / is_false"
                    ),
                ));
            }
            FieldKind::Stat if !STAT_OPS.contains(&op) => {
                return Err(refuse(
                    "condition_op_invalid",
                    format!(
                        "{what} applies flag op '{op}' to stat field '{field}'; stat fields take at_least / at_most / equals"
                    ),
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

// ---------- dates (M-37 real-date discipline) ----------

/// Parse a `YYYY-MM-DD` shape into (year, month, day). Shape
/// only; real-calendar validity is `real_date`.
fn parse_date_shape(s: &str) -> Option<(i64, u32, u32)> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let digits = |lo: usize, hi: usize| -> Option<i64> {
        let mut n: i64 = 0;
        for i in lo..hi {
            if !b[i].is_ascii_digit() {
                return None;
            }
            n = n * 10 + (b[i] - b'0') as i64;
        }
        Some(n)
    };
    Some((digits(0, 4)?, digits(5, 7)? as u32, digits(8, 10)? as u32))
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// A real calendar date: month 1..=12 and day within the month
/// (leap years honoured).
fn real_date(date: (i64, u32, u32)) -> bool {
    let (y, m, d) = date;
    (1..=12).contains(&m) && d >= 1 && d <= days_in_month(y, m)
}

/// Days from civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Civil date from days since the Unix epoch (Hinnant).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn format_date(date: (i64, u32, u32)) -> String {
    format!("{:04}-{:02}-{:02}", date.0, date.1, date.2)
}

fn today() -> (i64, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_from_days(secs.div_euclid(86_400))
}

/// Whole years of age at `as_of` for someone born on `birth`.
fn age_years(birth: (i64, u32, u32), as_of: (i64, u32, u32)) -> i64 {
    let mut years = as_of.0 - birth.0;
    if (as_of.1, as_of.2) < (birth.1, birth.2) {
        years -= 1;
    }
    years
}

/// `date` minus whole years, clamping Feb 29 to Feb 28.
fn minus_years(date: (i64, u32, u32), years: i64) -> (i64, u32, u32) {
    let (y, m, d) = (date.0 - years, date.1, date.2);
    (y, m, d.min(days_in_month(y, m)))
}

/// The age gate's effective values: (birthdate, min_age, as_of).
/// Birthdate defaults to as_of − 21 years (the M-37 default);
/// min_age defaults to 21. Callers run this only after
/// `decide` has accepted the payload.
fn age_gate_effective(v: &Value) -> ((i64, u32, u32), i64, (i64, u32, u32)) {
    let as_of = v
        .get("as_of")
        .and_then(Value::as_str)
        .and_then(parse_date_shape)
        .unwrap_or_else(today);
    let min_age = v.get("min_age").and_then(Value::as_i64).unwrap_or(21);
    let birth = v
        .get("birthdate")
        .and_then(Value::as_str)
        .and_then(parse_date_shape)
        .unwrap_or_else(|| minus_years(as_of, 21));
    (birth, min_age, as_of)
}

// ---------- per-form structural validation ----------

fn validate_unlock_gate(v: &Value) -> Result<(), String> {
    let o = obj(v, "unlock_gate")?;
    closed(&o, &["id", "subjects", "conditions"], "unlock_gate")?;
    req_id(&o, "unlock_gate")?;
    let subjects = str_list(
        o.get("subjects")
            .ok_or_else(|| p("unlock_gate requires a 'subjects' array"))?,
        "unlock_gate subjects",
    )?;
    if subjects.is_empty() {
        return Err(p(
            "unlock_gate requires at least one subject (closed membership)",
        ));
    }
    unique(&subjects, "unlock_gate subjects")?;
    let conditions = req_arr(&o, "conditions", "unlock_gate")?;
    if conditions.is_empty() {
        return Err(p("unlock_gate requires at least one condition"));
    }
    validate_conditions(&Value::Array(conditions), "unlock_gate condition")?;
    Ok(())
}

fn validate_gallery(v: &Value) -> Result<(), String> {
    let o = obj(v, "gallery")?;
    closed(&o, &["id", "entries", "gate"], "gallery")?;
    req_id(&o, "gallery")?;
    opt_str(&o, "gate", "gallery")?;
    let entries = req_arr(&o, "entries", "gallery")?;
    if entries.is_empty() {
        return Err(p("gallery requires at least one entry"));
    }
    let mut ids = Vec::new();
    for e in &entries {
        let eo = obj(e, "gallery entry")?;
        closed(&eo, &["id", "conditions"], "gallery entry")?;
        ids.push(req_id(&eo, "gallery entry")?);
        let conditions = req_arr(&eo, "conditions", "gallery entry")?;
        validate_conditions(&Value::Array(conditions), "gallery condition")?;
    }
    unique(&ids, "gallery entries")?;
    Ok(())
}

fn validate_unlock_chain(v: &Value) -> Result<(), String> {
    let o = obj(v, "unlock_chain")?;
    closed(&o, &["id", "lock_key", "stages", "gate"], "unlock_chain")?;
    req_id(&o, "unlock_chain")?;
    req_str(&o, "lock_key", "unlock_chain")?;
    opt_str(&o, "gate", "unlock_chain")?;
    let stages = req_arr(&o, "stages", "unlock_chain")?;
    if stages.len() < 2 {
        return Err(p(
            "unlock_chain requires at least two stages (a chain is sequential)",
        ));
    }
    let mut ids = Vec::new();
    for s in &stages {
        let so = obj(s, "unlock chain stage")?;
        closed(
            &so,
            &["id", "unlock_key", "destination"],
            "unlock chain stage",
        )?;
        ids.push(req_id(&so, "unlock chain stage")?);
        req_str(&so, "unlock_key", "unlock chain stage")?;
        opt_str(&so, "destination", "unlock chain stage")?;
    }
    unique(&ids, "unlock_chain stages")?;
    Ok(())
}

fn validate_age_gate(v: &Value) -> Result<(), String> {
    let o = obj(v, "age_gate")?;
    closed(
        &o,
        &["id", "character", "birthdate", "min_age", "as_of"],
        "age_gate",
    )?;
    req_id(&o, "age_gate")?;
    req_str(&o, "character", "age_gate")?;
    for key in ["birthdate", "as_of"] {
        if let Some(s) = opt_str(&o, key, "age_gate")?
            && parse_date_shape(&s).is_none()
        {
            return Err(p(format!(
                "age_gate '{key}' must be a date in YYYY-MM-DD form: {s}"
            )));
        }
    }
    if let Some(n) = o.get("min_age") {
        match n.as_i64() {
            Some(n) if (0..=120).contains(&n) => {}
            _ => return Err(p("age_gate 'min_age' must be an integer within 0..=120")),
        }
    }
    Ok(())
}

fn validate_stage_gate(v: &Value) -> Result<(), String> {
    let o = obj(v, "stage_gate")?;
    closed(
        &o,
        &["id", "character", "level_stat", "stages"],
        "stage_gate",
    )?;
    req_id(&o, "stage_gate")?;
    req_str(&o, "character", "stage_gate")?;
    req_str(&o, "level_stat", "stage_gate")?;
    let stages = req_arr(&o, "stages", "stage_gate")?;
    if stages.is_empty() {
        return Err(p("stage_gate requires at least one stage"));
    }
    for s in &stages {
        let so = obj(s, "stage gate stage")?;
        closed(&so, &["min_level", "stage"], "stage gate stage")?;
        req_num(&so, "min_level", "stage gate stage")?;
        req_str(&so, "stage", "stage gate stage")?;
    }
    Ok(())
}

/// Structural validation for one kind. Called by the tool layer
/// before the Op is built; failures are params errors.
pub fn validate(kind: &str, v: &Value) -> Result<(), String> {
    match kind {
        "unlock_gate" => validate_unlock_gate(v),
        "gallery" => validate_gallery(v),
        "unlock_chain" => validate_unlock_chain(v),
        "age_gate" => validate_age_gate(v),
        "stage_gate" => validate_stage_gate(v),
        _ => unreachable!("unknown typed-gate kind"),
    }
}

// ---------- per-form semantic decisions (domain refusals) ----------

fn decide_unlock_gate(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let conditions = v.get("conditions").cloned().unwrap_or(Value::Null);
    decide_conditions(state, &conditions, "unlock_gate condition")
}

fn decide_gallery(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    if let Some(gate) = v.get("gate").and_then(Value::as_str)
        && !unlock_gate_declared(state, gate)
    {
        return Err(refuse(
            "unknown_unlock_gate",
            format!("gallery composes unlock gate '{gate}', which is not declared"),
        ));
    }
    for e in arr(v, "entries") {
        let conditions = e.get("conditions").cloned().unwrap_or(Value::Null);
        decide_conditions(state, &conditions, "gallery condition")?;
    }
    Ok(())
}

fn decide_unlock_chain(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    if let Some(gate) = v.get("gate").and_then(Value::as_str)
        && !unlock_gate_declared(state, gate)
    {
        return Err(refuse(
            "unknown_unlock_gate",
            format!("unlock chain composes unlock gate '{gate}', which is not declared"),
        ));
    }
    // One shared lock key, then per-stage unlock keys in
    // sequence: every key must be a declared flag. A stage
    // whose key is missing breaks the chain at that link.
    let lock_key = v.get("lock_key").and_then(Value::as_str).unwrap_or("");
    if !flag_declared(state, lock_key) {
        return Err(refuse(
            "chain_key_missing",
            format!("unlock chain lock key '{lock_key}' is not a declared flag"),
        ));
    }
    for s in arr(v, "stages") {
        let id = s.get("id").and_then(Value::as_str).unwrap_or("");
        let key = s.get("unlock_key").and_then(Value::as_str).unwrap_or("");
        if !flag_declared(state, key) {
            return Err(refuse(
                "chain_key_missing",
                format!(
                    "unlock chain stage '{id}' names unlock key '{key}', which is not a declared flag — the chain is missing that key"
                ),
            ));
        }
        if let Some(dest) = s.get("destination").and_then(Value::as_str)
            && !node_exists(state, dest)
        {
            return Err(refuse(
                "unknown_node",
                format!("unlock chain stage '{id}' destination references unknown node '{dest}'"),
            ));
        }
    }
    Ok(())
}

fn decide_age_gate(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let character = v.get("character").and_then(Value::as_str).unwrap_or("");
    if !character_exists(state, character) {
        return Err(refuse(
            "unknown_character",
            format!("age gate for unknown character '{character}'"),
        ));
    }
    for key in ["birthdate", "as_of"] {
        if let Some(s) = v.get(key).and_then(Value::as_str) {
            let date = parse_date_shape(s).expect("shape validated");
            if !real_date(date) {
                return Err(refuse(
                    "birthdate_invalid",
                    format!("age gate '{key}' date '{s}' is not a real calendar date"),
                ));
            }
        }
    }
    let (birth, min_age, as_of) = age_gate_effective(v);
    // The floor is law, mirroring the project gate's discipline
    // at character level: no declaration may set it below 18.
    if min_age < 18 {
        return Err(refuse(
            "age_floor_below_minimum",
            format!("age gate min_age {min_age} is below the floor of 18"),
        ));
    }
    let age = age_years(birth, as_of);
    if age < min_age {
        return Err(refuse(
            "age_below_gate",
            format!(
                "character '{character}' is {age} at {}, below the gate's min_age {min_age}",
                format_date(as_of)
            ),
        ));
    }
    Ok(())
}

fn decide_stage_gate(state: &ProjectState, v: &Value) -> Result<(), Refusal> {
    let character = v.get("character").and_then(Value::as_str).unwrap_or("");
    if !character_exists(state, character) {
        return Err(refuse(
            "unknown_character",
            format!("stage gate for unknown character '{character}'"),
        ));
    }
    let level_stat = v.get("level_stat").and_then(Value::as_str).unwrap_or("");
    if !stat_declared(state, level_stat) {
        return Err(refuse(
            "unknown_stat",
            format!(
                "stage gate level variable '{level_stat}' is not a stat in any declared stat block"
            ),
        ));
    }
    let mut prev: Option<f64> = None;
    for s in arr(v, "stages") {
        let min_level = s.get("min_level").and_then(Value::as_f64).unwrap_or(0.0);
        if let Some(pv) = prev
            && min_level <= pv
        {
            return Err(refuse(
                "stage_order_invalid",
                format!(
                    "stage gate min_level values must be strictly increasing: {min_level} does not exceed {pv}"
                ),
            ));
        }
        prev = Some(min_level);
        let stage = s.get("stage").and_then(Value::as_str).unwrap_or("");
        if !node_exists(state, stage) {
            return Err(refuse(
                "unknown_node",
                format!("stage gate stage target references unknown node '{stage}'"),
            ));
        }
    }
    Ok(())
}

/// Semantic decision for one kind, run by the gate.
pub fn decide(state: &ProjectState, kind: &str, v: &Value) -> Result<(), Refusal> {
    match kind {
        "unlock_gate" => decide_unlock_gate(state, v),
        "gallery" => decide_gallery(state, v),
        "unlock_chain" => decide_unlock_chain(state, v),
        "age_gate" => decide_age_gate(state, v),
        "stage_gate" => decide_stage_gate(state, v),
        _ => unreachable!("unknown typed-gate kind"),
    }
}

/// Apply for one kind: upsert by id into the kind's array in
/// the systems document. The age gate stores its normalised
/// record (effective birthdate, min_age, and as_of).
pub fn apply(state: &mut ProjectState, kind: &str, v: Value) {
    let v = if kind == "age_gate" {
        let (birth, min_age, as_of) = age_gate_effective(&v);
        let mut o = v.as_object().cloned().unwrap_or_default();
        o.insert("birthdate".to_string(), Value::String(format_date(birth)));
        o.insert("min_age".to_string(), Value::from(min_age));
        o.insert("as_of".to_string(), Value::String(format_date(as_of)));
        Value::Object(o)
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
