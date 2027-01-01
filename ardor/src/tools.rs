//! Tool handlers: argument validation (params failures, the
//! fleet's `-32602` shape) on the outside, the decide() gate
//! (domain failures as typed `isError` payloads) on the inside.
//! Read tools never touch the gate; every write builds an
//! [`Op`], runs `decide`, then `apply`, then the store's atomic
//! save — in that order, always.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{Map, Value, json};

use crate::accounts::{self, AccountOp};
use crate::channels;
use crate::checks2d;
use crate::colour;
use crate::gate::{self, Op, Refusal};
use crate::model::{arr, find_by_id, is_valid_id};
use crate::playtest;
use crate::store::{ProjectState, Store, StoreError};
use crate::vn;

/// A tool failure: params failures become protocol errors;
/// domain failures become `isError` content with a stable code.
pub struct ToolFailure {
    pub is_params: bool,
    pub code: String,
    pub message: String,
}

impl ToolFailure {
    pub fn params(message: impl Into<String>) -> ToolFailure {
        ToolFailure {
            is_params: true,
            code: "invalid_params".to_string(),
            message: message.into(),
        }
    }

    pub fn domain(code: impl Into<String>, message: impl Into<String>) -> ToolFailure {
        ToolFailure {
            is_params: false,
            code: code.into(),
            message: message.into(),
        }
    }
}

impl From<Refusal> for ToolFailure {
    fn from(r: Refusal) -> ToolFailure {
        ToolFailure::domain(r.code, r.message)
    }
}

impl From<StoreError> for ToolFailure {
    fn from(e: StoreError) -> ToolFailure {
        ToolFailure::domain(e.code, e.message)
    }
}

type R<T> = Result<T, ToolFailure>;

// ---------- argument helpers ----------

fn strict_object(args: &Value, allowed: &[&str]) -> R<Map<String, Value>> {
    let Some(object) = args.as_object() else {
        return Err(ToolFailure::params("arguments must be a JSON object"));
    };
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(ToolFailure::params(format!("unknown argument: {key}")));
        }
    }
    Ok(object.clone())
}

/// The argument object, cloned. Key validation has already
/// happened in `dispatch`, against the tool's contract in
/// `contracts` -- the same schema the server advertises -- so
/// handlers only extract typed values from the object.
fn args_object(args: &Value) -> R<Map<String, Value>> {
    match args.as_object() {
        Some(object) => Ok(object.clone()),
        None => Err(ToolFailure::params("arguments must be a JSON object")),
    }
}

fn req_str(map: &Map<String, Value>, key: &str) -> R<String> {
    match map.get(key).and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(ToolFailure::params(format!(
            "missing or empty string argument: {key}"
        ))),
    }
}

fn opt_str(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(Value::as_str).map(str::to_string)
}

fn req_id(map: &Map<String, Value>, key: &str) -> R<String> {
    let value = req_str(map, key)?;
    if !is_valid_id(&value) {
        return Err(ToolFailure::params(format!(
            "argument {key} must be a lowercase slug (a-z, 0-9, '_' or '-', max 64 chars): {value}"
        )));
    }
    Ok(value)
}

fn req_enum(map: &Map<String, Value>, key: &str, allowed: &[&str]) -> R<String> {
    let value = req_str(map, key)?;
    if allowed.contains(&value.as_str()) {
        Ok(value)
    } else {
        Err(ToolFailure::params(format!(
            "argument {key} must be one of {}: {value}",
            allowed.join(", ")
        )))
    }
}

fn req_obj(map: &Map<String, Value>, key: &str) -> R<Value> {
    match map.get(key) {
        Some(v) if v.is_object() => Ok(v.clone()),
        _ => Err(ToolFailure::params(format!(
            "missing or non-object argument: {key}"
        ))),
    }
}

fn opt_obj(map: &Map<String, Value>, key: &str) -> Option<Value> {
    map.get(key).filter(|v| v.is_object()).cloned()
}

fn req_payload_id(payload: &Value, what: &str) -> R<String> {
    match payload.get("id").and_then(Value::as_str) {
        Some(id) if is_valid_id(id) => Ok(id.to_string()),
        _ => Err(ToolFailure::params(format!(
            "{what} requires an 'id' that is a lowercase slug"
        ))),
    }
}

fn load_project(store: &Store, map: &Map<String, Value>) -> R<(String, ProjectState)> {
    let slug = req_id(map, "project")?;
    let state = store.load(&slug)?;
    Ok((slug, state))
}

/// The write path, in order: load accounts (the handoff gate
/// consults them), decide, apply, save. A refusal returns before
/// any mutation or save, leaving state byte-identical.
fn gated_write(store: &Store, state: &mut ProjectState, op: Op) -> R<()> {
    let accounts = store.load_accounts()?;
    if matches!(
        &op,
        Op::RecordDefaultRuling { .. }
            | Op::RecordClearanceSheet { .. }
            | Op::RecordDenylist { .. }
    ) {
        store.verify_seed(state)?;
    }
    gate::decide(state, &accounts, &op)?;
    let docs = gate::apply(state, op);
    store.save(state, &docs)?;
    Ok(())
}

fn gated_account_write(store: &Store, op: AccountOp) -> R<Value> {
    let mut accounts = store.load_accounts()?;
    accounts::decide_account(&accounts, &op)?;
    let stored = accounts::apply_account(&mut accounts, op);
    store.save_accounts(&accounts)?;
    Ok(stored)
}

// ---------- group 1: project scaffolding ----------

fn create_project(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let name = req_str(&map, "name")?;
    let slug = match opt_str(&map, "slug") {
        Some(s) => {
            if !is_valid_id(&s) {
                return Err(ToolFailure::params(
                    "slug must be a lowercase slug (a-z, 0-9, '_' or '-')",
                ));
            }
            s
        }
        None => slugify(&name),
    };
    if slug.is_empty() || !is_valid_id(&slug) {
        return Err(ToolFailure::params(
            "could not derive a valid slug from the name; pass slug explicitly",
        ));
    }
    if store.project_exists(&slug) {
        return Err(ToolFailure::domain(
            "project_exists",
            format!("a project named {slug} already exists"),
        ));
    }
    let rating = match opt_str(&map, "rating") {
        Some(r) if r == "adult" || r == "mature" || r == "all_ages" => r,
        Some(r) => {
            return Err(ToolFailure::params(format!(
                "rating must be adult, mature or all_ages: {r}"
            )));
        }
        None => "adult".to_string(),
    };
    let targets = map
        .get("channel_targets")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let Some(channels) = targets.as_array() else {
        return Err(ToolFailure::params("channel_targets must be an array"));
    };
    let mut seen = std::collections::BTreeSet::new();
    for target in channels {
        let Some(id) = target.as_str() else {
            return Err(ToolFailure::params("channel target must be a string"));
        };
        if crate::channels::find_channel(id).is_none() || !seen.insert(id) {
            return Err(ToolFailure::params("unknown or duplicate channel target"));
        }
    }
    let meta = json!({
        "name": name,
        "channel_targets": targets,
        "engine": opt_str(&map, "engine").unwrap_or_else(|| "undecided".to_string()),
        "rating": rating,
        "age_gate": opt_str(&map, "age_gate").unwrap_or_default(),
        "content_tags": map.get("content_tags").cloned().unwrap_or_else(|| json!([])),
        "start_node": null
    });
    let mut state = Store::blank_state(&slug);
    gated_write(store, &mut state, Op::CreateProject { meta })?;
    Ok(json!({
        "project": slug,
        "created": true,
        "meta": state.meta(),
        "safety_surfaces": gate::SAFETY_SURFACES,
        "note": "safety surfaces were scaffolded enabled and ungated; they cannot be disabled or progression-gated"
    }))
}

fn get_genesis_state(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_, state) = load_project(store, &map)?;
    store.verify_seed(&state)?;
    Ok(crate::genesis::get_state(&state))
}

fn record_default_ruling(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_, mut state) = load_project(store, &map)?;
    let rulings = serde_json::from_value(map.get("rulings").cloned().unwrap_or(Value::Null))
        .map_err(|_| {
            ToolFailure::params(
                "rulings must be an array of {item,state: confirmed|re-ruled,value}",
            )
        })?;
    let ruling_ref = req_str(&map, "ruling_ref")?;
    gated_write(
        store,
        &mut state,
        Op::RecordDefaultRuling {
            rulings,
            ruling_ref,
        },
    )?;
    Ok(crate::genesis::get_state(&state))
}

fn record_clearance_sheet(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_, mut state) = load_project(store, &map)?;
    let sheet =
        serde_json::from_value(map.get("sheet").cloned().unwrap_or(Value::Null)).map_err(|_| {
            ToolFailure::params("sheet must follow ardor-genesis-sheet 1.0 clearance schema")
        })?;
    let ruling_ref = req_str(&map, "ruling_ref")?;
    let adopt = match map.get("adopt") {
        None => false,
        Some(Value::Bool(b)) => *b,
        _ => return Err(ToolFailure::params("adopt must be boolean")),
    };
    gated_write(
        store,
        &mut state,
        Op::RecordClearanceSheet {
            sheet,
            ruling_ref,
            adopt,
        },
    )?;
    Ok(crate::genesis::get_state(&state))
}

fn record_denylist(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_, mut state) = load_project(store, &map)?;
    let terms = serde_json::from_value(map.get("terms").cloned().unwrap_or(Value::Null))
        .map_err(|_| ToolFailure::params("terms must be an array of strings"))?;
    let ruling_ref = req_str(&map, "ruling_ref")?;
    gated_write(store, &mut state, Op::RecordDenylist { terms, ruling_ref })?;
    Ok(crate::genesis::get_state(&state))
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(64).collect()
}

fn get_project(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (slug, state) = load_project(store, &map)?;
    let count = |doc: &str, key: &str| arr(state.doc(doc), key).len();
    Ok(json!({
        "project": slug,
        "meta": state.meta(),
        "counts": {
            "characters": count("cast", "characters"),
            "canon_rules": count("canon", "rules"),
            "flags": count("graph", "flags"),
            "nodes": count("graph", "nodes"),
            "systems": count("systems", "systems"),
            "arcs": count("story", "arcs"),
            "levels": count("levels", "levels"),
            "assets": count("assets", "assets"),
            "chains": count("chains", "chains"),
            "playtest_runs": count("qa", "runs"),
            "defects": count("qa", "defects"),
            "handoffs": count("releases", "handoffs")
        },
        "safety_audit_ok": gate::safety_audit(&state)["ok"]
    }))
}

fn list_projects(store: &mut Store, args: &Value) -> R<Value> {
    let _ = args_object(args)?;
    let mut projects = Vec::new();
    for slug in store.list_projects() {
        if let Ok(state) = store.load(&slug) {
            projects.push(json!({
                "slug": slug,
                "name": state.meta().get("name"),
                "engine": state.meta().get("engine"),
                "rating": state.meta().get("rating")
            }));
        }
    }
    Ok(json!({"projects": projects, "count": projects.len()}))
}

fn update_project_meta(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    if let Some(r) = opt_str(&map, "rating")
        && !["adult", "mature", "all_ages"].contains(&r.as_str())
    {
        return Err(ToolFailure::params(format!(
            "rating must be adult, mature or all_ages: {r}"
        )));
    }
    let mut patch = Map::new();
    for key in [
        "name",
        "engine",
        "rating",
        "age_gate",
        "content_tags",
        "start_node",
    ] {
        if let Some(v) = map.get(key) {
            patch.insert(key.to_string(), v.clone());
        }
    }
    if patch.is_empty() {
        return Err(ToolFailure::params("nothing to update"));
    }
    gated_write(
        store,
        &mut state,
        Op::UpdateProjectMeta {
            patch: Value::Object(patch),
        },
    )?;
    Ok(json!({"project": state.slug, "meta": state.meta()}))
}

// ---------- group 2: cast and canon ----------

fn upsert_character(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let character = req_obj(&map, "character")?;
    req_payload_id(&character, "character")?;
    if character.get("name").and_then(Value::as_str).is_none() {
        return Err(ToolFailure::params("character requires a 'name'"));
    }
    let amendment = opt_obj(&map, "amendment");
    gated_write(
        store,
        &mut state,
        Op::UpsertCharacter {
            character: character.clone(),
            amendment,
        },
    )?;
    let id = character["id"].as_str().unwrap_or("");
    let stored = find_by_id(state.doc("cast"), "characters", id).cloned();
    Ok(json!({"project": state.slug, "character": stored}))
}

fn get_character(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let id = req_id(&map, "character")?;
    match find_by_id(state.doc("cast"), "characters", &id) {
        Some(c) => Ok(json!({"project": state.slug, "character": c})),
        None => Err(ToolFailure::domain(
            "unknown_character",
            format!("no character '{id}' in this project"),
        )),
    }
}

fn list_characters(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(json!({
        "project": state.slug,
        "characters": state.doc("cast")["characters"],
        "history": state.doc("cast")["history"]
    }))
}

fn add_canon_rule(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let rule = req_obj(&map, "rule")?;
    req_payload_id(&rule, "canon rule")?;
    let kind = rule.get("kind").and_then(Value::as_str).unwrap_or("");
    if !["lock", "fact", "note"].contains(&kind) {
        return Err(ToolFailure::params(
            "canon rule kind must be lock, fact or note",
        ));
    }
    if kind == "lock" {
        let fields = rule.get("fields").and_then(Value::as_array);
        if fields.is_none() || fields.is_some_and(|f| f.is_empty()) {
            return Err(ToolFailure::params(
                "a lock rule requires a non-empty 'fields' array",
            ));
        }
    }
    if kind == "fact" && (rule.get("field").is_none() || rule.get("value").is_none()) {
        return Err(ToolFailure::params(
            "a fact rule requires 'field' and 'value'",
        ));
    }
    gated_write(store, &mut state, Op::AddCanonRule { rule })?;
    Ok(json!({
        "project": state.slug,
        "rules": state.doc("canon")["rules"]
    }))
}

fn list_canon(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(json!({"project": state.slug, "rules": state.doc("canon")["rules"]}))
}

fn check_canon(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let proposal = req_obj(&map, "proposal")?;
    let accounts = store.load_accounts()?;
    let op_name = proposal.get("op").and_then(Value::as_str).unwrap_or("");
    let op = match op_name {
        "upsert_character" => Op::UpsertCharacter {
            character: proposal.get("character").cloned().unwrap_or(Value::Null),
            amendment: proposal.get("amendment").cloned(),
        },
        "upsert_scene" => Op::UpsertScene {
            node: proposal.get("node").cloned().unwrap_or(Value::Null),
        },
        "upsert_dialogue" => Op::UpsertDialogue {
            node: proposal.get("node").cloned().unwrap_or(Value::Null),
        },
        "upsert_level" => Op::UpsertLevel {
            level: proposal.get("level").cloned().unwrap_or(Value::Null),
        },
        other => {
            return Err(ToolFailure::params(format!(
                "proposal.op must be upsert_character, upsert_scene, upsert_dialogue or upsert_level: {other}"
            )));
        }
    };
    match gate::decide(&state, &accounts, &op) {
        Ok(()) => Ok(json!({"verdict": "allowed", "op": op_name})),
        Err(r) => Ok(json!({
            "verdict": "refused",
            "op": op_name,
            "code": r.code,
            "message": r.message
        })),
    }
}

fn declare_canon_table(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let table = req_obj(&map, "table")?;
    crate::canon::validate_table(&table).map_err(ToolFailure::params)?;
    let amendment = opt_obj(&map, "amendment");
    let id = table["id"].as_str().unwrap_or("").to_string();
    gated_write(
        store,
        &mut state,
        Op::DeclareCanonTable { table, amendment },
    )?;
    Ok(json!({
        "project": state.slug,
        "table": find_by_id(state.doc("canon"), "tables", &id),
        "history": state.doc("canon")["table_history"]
    }))
}

fn declare_cast_pair(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let pair = req_obj(&map, "pair")?;
    crate::canon::validate_pair(&pair).map_err(ToolFailure::params)?;
    let id = pair["id"].as_str().unwrap_or("").to_string();
    gated_write(store, &mut state, Op::DeclareCastPair { pair })?;
    Ok(json!({
        "project": state.slug,
        "pair": find_by_id(state.doc("canon"), "cast_pairs", &id)
    }))
}

fn run_canon_census(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    gated_write(store, &mut state, Op::RecordCanonCensus)?;
    let run = arr(state.doc("census"), "runs").last().cloned();
    let mut out = crate::canon::get_state(&state);
    out["run"] = json!(run);
    Ok(out)
}

fn get_canon_census(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(crate::canon::get_state(&state))
}

// ---------- group 3: scenes and systems ----------

fn declare_flag(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let flag = req_obj(&map, "flag")?;
    let name = flag.get("name").and_then(Value::as_str).unwrap_or("");
    if !is_valid_id(name) {
        return Err(ToolFailure::params(
            "flag requires a 'name' that is a lowercase slug",
        ));
    }
    let kind = flag.get("kind").and_then(Value::as_str).unwrap_or("");
    if !["story", "relationship", "progression", "system"].contains(&kind) {
        return Err(ToolFailure::params(
            "flag kind must be story, relationship, progression or system",
        ));
    }
    gated_write(store, &mut state, Op::DeclareFlag { flag })?;
    Ok(json!({"project": state.slug, "flags": state.doc("graph")["flags"]}))
}

fn upsert_node(store: &mut Store, args: &Value, dialogue: bool) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let mut node = req_obj(&map, "node")?;
    req_payload_id(&node, "node")?;
    let want = if dialogue { "dialogue" } else { "scene" };
    if let Some(kind) = node.get("kind").and_then(Value::as_str)
        && kind != want
    {
        return Err(ToolFailure::params(format!(
            "node kind is '{kind}'; use the matching upsert tool for it"
        )));
    }
    node.as_object_mut()
        .expect("object")
        .insert("kind".to_string(), json!(want));
    let op = if dialogue {
        Op::UpsertDialogue { node: node.clone() }
    } else {
        Op::UpsertScene { node: node.clone() }
    };
    gated_write(store, &mut state, op)?;
    let id = node["id"].as_str().unwrap_or("");
    let stored = find_by_id(state.doc("graph"), "nodes", id).cloned();
    Ok(json!({"project": state.slug, "node": stored}))
}

fn get_node(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let id = req_id(&map, "node")?;
    match find_by_id(state.doc("graph"), "nodes", &id) {
        Some(n) => Ok(json!({"project": state.slug, "node": n})),
        None => Err(ToolFailure::domain(
            "unknown_node",
            format!("no node '{id}' in this project's graph"),
        )),
    }
}

fn list_nodes(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let kind = opt_str(&map, "kind");
    let nodes: Vec<Value> = arr(state.doc("graph"), "nodes")
        .iter()
        .filter(|n| kind.is_none() || n.get("kind").and_then(Value::as_str) == kind.as_deref())
        .cloned()
        .collect();
    Ok(json!({"project": state.slug, "nodes": nodes, "count": nodes.len()}))
}

fn upsert_system(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let system = req_obj(&map, "system")?;
    req_payload_id(&system, "system")?;
    let kind = system.get("kind").and_then(Value::as_str).unwrap_or("");
    if ![
        "schedule",
        "economy",
        "state_machine",
        "minigame",
        "progression",
    ]
    .contains(&kind)
    {
        return Err(ToolFailure::params(
            "system kind must be schedule, economy, state_machine, minigame or progression",
        ));
    }
    gated_write(
        store,
        &mut state,
        Op::UpsertSystem {
            system: system.clone(),
        },
    )?;
    let id = system["id"].as_str().unwrap_or("");
    let stored = find_by_id(state.doc("systems"), "systems", id).cloned();
    Ok(json!({"project": state.slug, "system": stored}))
}

fn list_systems(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(json!({
        "project": state.slug,
        "systems": state.doc("systems")["systems"]
    }))
}

fn upsert_conversation_graph(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let graph_id = req_id(&map, "graph_id")?;
    let channel = req_enum(&map, "channel", &crate::convgraph::CHANNELS)?;
    let document = req_obj(&map, "graph")?;
    // A re-upsert whose canonical form equals the stored
    // document's is a no-op success (reported, not hidden).
    let canonical = crate::convgraph::canonical_dumps(&document);
    let noop = find_by_id(state.doc("graph"), "conversation_graphs", &graph_id)
        .and_then(|e| e.get("document"))
        .is_some_and(|d| crate::convgraph::canonical_dumps(d) == canonical);
    gated_write(
        store,
        &mut state,
        Op::UpsertConversationGraph {
            graph_id: graph_id.clone(),
            channel: channel.clone(),
            document,
        },
    )?;
    Ok(json!({
        "project": state.slug,
        "graph_id": graph_id,
        "channel": channel,
        "stored": true,
        "noop": noop,
    }))
}

fn validate_conversation_graph(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let candidate = map.get("graph").filter(|v| v.is_object()).cloned();
    let graph_id = opt_str(&map, "graph_id");
    if candidate.is_some() && graph_id.is_some() {
        return Err(ToolFailure::params(
            "pass either graph_id (validate the stored graph) or graph (validate a candidate), not both",
        ));
    }
    let document = match (candidate, graph_id) {
        (Some(g), None) => g,
        (None, Some(id)) => {
            let Some(entry) = find_by_id(state.doc("graph"), "conversation_graphs", &id) else {
                return Err(ToolFailure::domain(
                    "unknown_conversation_graph",
                    format!("no conversation graph '{id}' is stored in this project"),
                ));
            };
            entry.get("document").cloned().unwrap_or(Value::Null)
        }
        _ => {
            return Err(ToolFailure::params(
                "validate_conversation_graph requires graph_id or graph",
            ));
        }
    };
    let refusals: Vec<Value> = crate::convgraph::validate(&document)
        .iter()
        .map(|r| json!({"code": r.code, "detail": r.detail}))
        .collect();
    Ok(json!({
        "project": state.slug,
        "valid": refusals.is_empty(),
        "refusals": refusals,
    }))
}

fn register_scene_command(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let command = req_obj(&map, "command")?;
    let id = req_payload_id(&command, "scene command")?;
    if command
        .get("description")
        .and_then(Value::as_str)
        .is_none_or(|d| d.is_empty())
    {
        return Err(ToolFailure::params(
            "scene command requires a non-empty 'description'",
        ));
    }
    if !command.get("args_shape").is_some_and(Value::is_object) {
        return Err(ToolFailure::params(
            "scene command requires an 'args_shape' object (the argument shape, as data)",
        ));
    }
    let noop = find_by_id(state.doc("graph"), "scene_commands", &id).is_some_and(|existing| {
        crate::model::canonical(existing) == crate::model::canonical(&command)
    });
    gated_write(
        store,
        &mut state,
        Op::RegisterSceneCommand {
            command: command.clone(),
        },
    )?;
    let stored = find_by_id(state.doc("graph"), "scene_commands", &id).cloned();
    Ok(json!({"project": state.slug, "command": stored, "noop": noop}))
}

fn declare_conditional_dialogue(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let dialogue = req_obj(&map, "dialogue")?;
    let id = req_payload_id(&dialogue, "conditional dialogue")?;
    if dialogue
        .get("character")
        .and_then(Value::as_str)
        .is_none_or(|c| c.is_empty())
    {
        return Err(ToolFailure::params(
            "conditional dialogue requires a 'character' id",
        ));
    }
    let kinds = dialogue.get("state_kinds").and_then(Value::as_array);
    match kinds {
        Some(list)
            if !list.is_empty()
                && list
                    .iter()
                    .all(|k| k.as_str().is_some_and(|s| !s.is_empty()))
                && {
                    let mut seen = std::collections::HashSet::new();
                    list.iter().all(|k| seen.insert(k.as_str().unwrap_or("")))
                } => {}
        _ => {
            return Err(ToolFailure::params(
                "conditional dialogue requires 'state_kinds': a non-empty array of unique non-empty strings (the declared set is config and travels with the record)",
            ));
        }
    }
    let Some(entries) = dialogue.get("entries").and_then(Value::as_array) else {
        return Err(ToolFailure::params(
            "conditional dialogue requires an 'entries' array",
        ));
    };
    for entry in entries {
        if !entry.is_object()
            || entry.get("state_kind").and_then(Value::as_str).is_none()
            || entry.get("repeat_count").and_then(Value::as_i64).is_none()
            || entry.get("probability").and_then(Value::as_f64).is_none()
        {
            return Err(ToolFailure::params(
                "each entry requires state_kind (string), repeat_count (integer) and probability (number)",
            ));
        }
    }
    gated_write(
        store,
        &mut state,
        Op::DeclareConditionalDialogue {
            dialogue: dialogue.clone(),
        },
    )?;
    let stored = find_by_id(state.doc("graph"), "conditional_dialogues", &id).cloned();
    Ok(json!({"project": state.slug, "dialogue": stored}))
}

// ---------- group 3: typed-form tables (Lane C) ----------

/// One typed-form table write, shared by the eleven forms:
/// structural validation (params) in `tables::validate`, then
/// the gate's semantic decision, then apply + save through
/// `gated_write` — a refusal leaves state byte-identical.
fn typed_table(store: &mut Store, args: &Value, kind: &str, payload_key: &str) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let payload = req_obj(&map, payload_key)?;
    crate::tables::validate(kind, &payload).map_err(ToolFailure::params)?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let op = match kind {
        "timetable" => Op::UpsertTimetable {
            timetable: payload.clone(),
        },
        "stat_block" => Op::DeclareStatBlock {
            stat_block: payload.clone(),
        },
        "schedule" => Op::UpsertSchedule {
            schedule: payload.clone(),
        },
        "minigame" => Op::DeclareMinigame {
            minigame: payload.clone(),
        },
        "threshold_events" => Op::DeclareThresholdEvents {
            threshold_events: payload.clone(),
        },
        "run_config" => Op::DeclareRunConfig {
            run_config: payload.clone(),
        },
        "wave_table" => Op::DeclareWaveTable {
            wave_table: payload.clone(),
        },
        "card_offer" => Op::DeclareCardOffer {
            card_offer: payload.clone(),
        },
        "text_table" => Op::DeclareTextTable {
            text_table: payload.clone(),
        },
        "card_table" => Op::DeclareCardTable {
            card_table: payload.clone(),
        },
        "chapter_hand" => Op::DeclareChapterHand {
            chapter_hand: payload.clone(),
        },
        _ => unreachable!("unknown typed-table kind"),
    };
    gated_write(store, &mut state, op)?;
    let stored = find_by_id(state.doc("systems"), crate::tables::array_name(kind), &id).cloned();
    let mut out = Map::new();
    out.insert("project".to_string(), json!(state.slug));
    out.insert(kind.to_string(), json!(stored));
    if kind == "text_table" {
        out.insert(
            "fallback_gaps".to_string(),
            json!(crate::tables::text_fallback_gaps(&payload)),
        );
    }
    Ok(Value::Object(out))
}

fn upsert_timetable(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "timetable", "timetable")
}

fn declare_stat_block(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "stat_block", "stat_block")
}

fn upsert_schedule(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "schedule", "schedule")
}

fn declare_minigame(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "minigame", "minigame")
}

fn declare_threshold_events(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "threshold_events", "threshold_events")
}

fn declare_run_config(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "run_config", "run_config")
}

fn declare_wave_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "wave_table", "wave_table")
}

fn declare_card_offer(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "card_offer", "card_offer")
}

fn declare_text_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "text_table", "text_table")
}

fn declare_card_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "card_table", "card_table")
}

fn declare_chapter_hand(store: &mut Store, args: &Value) -> R<Value> {
    typed_table(store, args, "chapter_hand", "chapter_hand")
}

// ---------- group 3: typed-form gates & galleries (Lane E) ----------

/// One typed-form gate write, shared by the five forms:
/// structural validation (params) in `gates::validate`, then
/// the gate's semantic decision, then apply + save through
/// `gated_write` — a refusal leaves state byte-identical.
fn gated_form(store: &mut Store, args: &Value, kind: &str, payload_key: &str) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let payload = req_obj(&map, payload_key)?;
    crate::gates::validate(kind, &payload).map_err(ToolFailure::params)?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let op = match kind {
        "unlock_gate" => Op::DeclareUnlockGate {
            unlock_gate: payload.clone(),
        },
        "gallery" => Op::DeclareGallery {
            gallery: payload.clone(),
        },
        "unlock_chain" => Op::DeclareUnlockChain {
            unlock_chain: payload.clone(),
        },
        "age_gate" => Op::DeclareAgeGate {
            age_gate: payload.clone(),
        },
        "stage_gate" => Op::DeclareStageGate {
            stage_gate: payload.clone(),
        },
        _ => unreachable!("unknown typed-gate kind"),
    };
    gated_write(store, &mut state, op)?;
    let stored = find_by_id(state.doc("systems"), crate::gates::array_name(kind), &id).cloned();
    let mut out = Map::new();
    out.insert("project".to_string(), json!(state.slug));
    out.insert(kind.to_string(), json!(stored));
    Ok(Value::Object(out))
}

fn declare_unlock_gate(store: &mut Store, args: &Value) -> R<Value> {
    gated_form(store, args, "unlock_gate", "unlock_gate")
}

fn declare_gallery(store: &mut Store, args: &Value) -> R<Value> {
    gated_form(store, args, "gallery", "gallery")
}

fn declare_unlock_chain(store: &mut Store, args: &Value) -> R<Value> {
    gated_form(store, args, "unlock_chain", "unlock_chain")
}

fn declare_age_gate(store: &mut Store, args: &Value) -> R<Value> {
    gated_form(store, args, "age_gate", "age_gate")
}

fn declare_stage_gate(store: &mut Store, args: &Value) -> R<Value> {
    gated_form(store, args, "stage_gate", "stage_gate")
}

// ---------- typed-form faces (Lane F) ----------

/// One typed-form face write, shared by the seventeen Lane F
/// forms: structural validation (params) in `faces::validate`,
/// then the gate's semantic decision, then apply + save through
/// `gated_write` — a refusal leaves state byte-identical. The
/// stored record is read back from the form's own document
/// (systems, story, or cast, per `faces::doc_name`).
fn typed_face(store: &mut Store, args: &Value, kind: &str, payload_key: &str) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let payload = req_obj(&map, payload_key)?;
    crate::faces::validate(kind, &payload).map_err(ToolFailure::params)?;
    let id = payload["id"].as_str().unwrap_or("").to_string();
    let op = match kind {
        "difficulty_table" => Op::DeclareDifficultyTable {
            difficulty_table: payload.clone(),
        },
        "skill_table" => Op::DeclareSkillTable {
            skill_table: payload.clone(),
        },
        "combo_table" => Op::DeclareComboTable {
            combo_table: payload.clone(),
        },
        "effect_table" => Op::DeclareEffectTable {
            effect_table: payload.clone(),
        },
        "battle_table" => Op::DeclareBattleTable {
            battle_table: payload.clone(),
        },
        "buff_table" => Op::DeclareBuffTable {
            buff_table: payload.clone(),
        },
        "enemy_table" => Op::DeclareEnemyTable {
            enemy_table: payload.clone(),
        },
        "client_generator" => Op::DeclareClientGenerator {
            client_generator: payload.clone(),
        },
        "settlement" => Op::DeclareSettlement {
            settlement: payload.clone(),
        },
        "scene_table" => Op::DeclareSceneTable {
            scene_table: payload.clone(),
        },
        "deduction_board" => Op::DeclareDeductionBoard {
            deduction_board: payload.clone(),
        },
        "gauge_game" => Op::DeclareGaugeGame {
            gauge_game: payload.clone(),
        },
        "timeline" => Op::DeclareTimeline {
            timeline: payload.clone(),
        },
        "skill_tree" => Op::DeclareSkillTree {
            skill_tree: payload.clone(),
        },
        "quest" => Op::UpsertQuest {
            quest: payload.clone(),
        },
        "stage_sequence" => Op::DeclareStageSequence {
            stage_sequence: payload.clone(),
        },
        "reaction_item" => Op::BindReactionItem {
            reaction_item: payload.clone(),
        },
        _ => unreachable!("unknown typed-face kind"),
    };
    gated_write(store, &mut state, op)?;
    let stored = find_by_id(
        state.doc(crate::faces::doc_name(kind)),
        crate::faces::array_name(kind),
        &id,
    )
    .cloned();
    let mut out = Map::new();
    out.insert("project".to_string(), json!(state.slug));
    out.insert(kind.to_string(), json!(stored));
    Ok(Value::Object(out))
}

fn declare_difficulty_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "difficulty_table", "difficulty_table")
}

fn declare_skill_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "skill_table", "skill_table")
}

fn declare_combo_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "combo_table", "combo_table")
}

fn declare_effect_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "effect_table", "effect_table")
}

fn declare_battle_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "battle_table", "battle_table")
}

fn declare_buff_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "buff_table", "buff_table")
}

fn declare_enemy_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "enemy_table", "enemy_table")
}

fn declare_client_generator(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "client_generator", "client_generator")
}

fn declare_settlement(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "settlement", "settlement")
}

fn declare_scene_table(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "scene_table", "scene_table")
}

fn declare_deduction_board(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "deduction_board", "deduction_board")
}

fn declare_gauge_game(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "gauge_game", "gauge_game")
}

fn declare_timeline(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "timeline", "timeline")
}

fn declare_skill_tree(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "skill_tree", "skill_tree")
}

fn upsert_quest(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "quest", "quest")
}

fn declare_stage_sequence(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "stage_sequence", "stage_sequence")
}

fn bind_reaction_item(store: &mut Store, args: &Value) -> R<Value> {
    typed_face(store, args, "reaction_item", "reaction_item")
}

// ---------- group 4: reaction profiles (dialogue lives in group 3) ----------

fn set_reaction_profile(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let character_id = req_id(&map, "character")?;
    let profile = req_obj(&map, "profile")?;
    gated_write(
        store,
        &mut state,
        Op::SetReactionProfile {
            character_id: character_id.clone(),
            profile,
        },
    )?;
    let stored = find_by_id(state.doc("cast"), "characters", &character_id).cloned();
    Ok(json!({"project": state.slug, "character": stored}))
}

fn preview_reaction(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let id = req_id(&map, "character")?;
    let context = req_obj(&map, "context")?;
    let Some(character) = find_by_id(state.doc("cast"), "characters", &id) else {
        return Err(ToolFailure::domain(
            "unknown_character",
            format!("no character '{id}' in this project"),
        ));
    };
    let Some(profile) = character.get("reaction_profile").filter(|p| p.is_object()) else {
        return Err(ToolFailure::domain(
            "no_reaction_profile",
            format!("character '{id}' has no reaction profile; set one with set_reaction_profile"),
        ));
    };
    let preview = playtest::preview_reaction(profile, &context);
    Ok(json!({
        "project": state.slug,
        "character": id,
        "context": context,
        "preview": preview
    }))
}

// ---------- group 5: story, plot, levels ----------

fn upsert_arc(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let arc = req_obj(&map, "arc")?;
    req_payload_id(&arc, "arc")?;
    gated_write(store, &mut state, Op::UpsertArc { arc: arc.clone() })?;
    let id = arc["id"].as_str().unwrap_or("");
    let stored = find_by_id(state.doc("story"), "arcs", id).cloned();
    Ok(json!({"project": state.slug, "arc": stored}))
}

fn validate_story(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let graph = state.doc("graph");
    let mut issues: Vec<Value> = Vec::new();
    // Beats must reference real nodes.
    for arc in arr(state.doc("story"), "arcs") {
        for beat in arr(arc, "beats") {
            if let Some(node) = beat.get("node").and_then(Value::as_str)
                && find_by_id(graph, "nodes", node).is_none()
            {
                issues.push(json!({
                    "kind": "beat_references_unknown_node",
                    "arc": arc.get("id"),
                    "beat": beat.get("id"),
                    "node": node
                }));
            }
        }
    }
    // Reachability from the start node.
    let start = state
        .meta()
        .get("start_node")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut reachable: Vec<String> = Vec::new();
    if start.is_empty() {
        issues.push(json!({"kind": "no_start_node", "detail": "project has no start node"}));
    } else {
        let mut stack = vec![start.to_string()];
        while let Some(id) = stack.pop() {
            if reachable.contains(&id) || id == gate::TERMINAL {
                continue;
            }
            reachable.push(id.clone());
            if let Some(node) = find_by_id(graph, "nodes", &id) {
                if let Some(next) = node.get("next").and_then(Value::as_str) {
                    stack.push(next.to_string());
                }
                for choice in arr(node, "choices") {
                    if let Some(next) = choice.get("next").and_then(Value::as_str) {
                        stack.push(next.to_string());
                    }
                }
            }
        }
    }
    let unreachable: Vec<String> = arr(graph, "nodes")
        .iter()
        .filter_map(|n| n.get("id").and_then(Value::as_str))
        .filter(|id| !reachable.iter().any(|r| r == id))
        .map(str::to_string)
        .collect();
    for id in &unreachable {
        issues.push(json!({"kind": "unreachable_node", "node": id}));
    }
    // Endings: arcs flagged as endings + terminal-reaching nodes.
    let endings: Vec<Value> = arr(state.doc("story"), "arcs")
        .iter()
        .filter(|a| a.get("ending").and_then(Value::as_bool) == Some(true))
        .map(|a| json!({"arc": a.get("id"), "title": a.get("title")}))
        .collect();
    Ok(json!({
        "project": state.slug,
        "ok": issues.is_empty(),
        "issues": issues,
        "reachable_nodes": reachable.len(),
        "unreachable_nodes": unreachable,
        "endings": endings
    }))
}

fn upsert_level(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let level = req_obj(&map, "level")?;
    req_payload_id(&level, "level")?;
    gated_write(
        store,
        &mut state,
        Op::UpsertLevel {
            level: level.clone(),
        },
    )?;
    let id = level["id"].as_str().unwrap_or("");
    let stored = find_by_id(state.doc("levels"), "levels", id).cloned();
    Ok(json!({"project": state.slug, "level": stored}))
}

fn list_levels(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(json!({
        "project": state.slug,
        "levels": state.doc("levels")["levels"]
    }))
}

fn generate_playtest_tool(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    if state
        .meta()
        .get("start_node")
        .and_then(Value::as_str)
        .is_none()
    {
        return Err(ToolFailure::domain(
            "no_start_node",
            "the project has no start node; author a scene and set start_node first",
        ));
    }
    let seed = map.get("seed").and_then(Value::as_u64).unwrap_or(1);
    let max_steps = map
        .get("max_steps")
        .and_then(Value::as_u64)
        .map_or(crate::model::PLAYTEST_DEFAULT_STEPS, |n| n as usize);
    Ok(playtest::generate_playtest(&state, seed, max_steps))
}

// ---------- group 6: content and safety systems ----------

fn get_safety(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(json!({
        "project": state.slug,
        "rating": state.meta().get("rating"),
        "age_gate": state.meta().get("age_gate"),
        "content_tags": state.meta().get("content_tags"),
        "surfaces": state.doc("safety")["surfaces"],
        "audit": gate::safety_audit(&state)
    }))
}

fn set_safety_surface(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let surface = req_enum(&map, "surface", &gate::SAFETY_SURFACES)?;
    let config = req_obj(&map, "config")?;
    gated_write(store, &mut state, Op::SetSafetySurface { surface, config })?;
    Ok(json!({
        "project": state.slug,
        "surfaces": state.doc("safety")["surfaces"],
        "audit": gate::safety_audit(&state)
    }))
}

fn audit_safety(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(json!({
        "project": state.slug,
        "audit": gate::safety_audit(&state)
    }))
}

// ---------- group 22: sprite-motion registry (DESIGN §7) ----------

/// `sprite_register`: persist one DESIGN §7 sprite-motion
/// manifest entry on the project spine (the `sprites`
/// document), through the decide() gate. The manifest is the
/// cross-lane §7 artefact verbatim — {kind, character_id,
/// rig_hash, art_hashes, frozen_clip_hashes, content_label,
/// provenance}; the gate judges it (see
/// `gate::check_sprite_manifest`). Ardor is the NSFW lane: the
/// only label admitted is `nsfw`; an `sfw` entry's registry
/// home is the meister store. The record is born `candidate`
/// with this lane's stamp.
fn sprite_register(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let manifest = req_obj(&map, "manifest")?;
    let character_id = manifest
        .get("character_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    gated_write(store, &mut state, Op::RegisterSpriteMotion { manifest })?;
    Ok(json!({
        "project": state.slug,
        "character_id": character_id,
        "status": "candidate",
    }))
}

/// `sprite_get`: read one character's sprite-motion
/// registration back from the spine — the manifest exactly as
/// registered, with its record status.
fn sprite_get(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let character_id = req_id(&map, "character_id")?;
    match gate::find_sprite_registration(&state, &character_id) {
        Some(record) => Ok(json!({
            "project": state.slug,
            "character_id": character_id,
            "status": record["status"].as_str().unwrap_or(""),
            "manifest": record["manifest"].clone(),
        })),
        None => Err(ToolFailure::domain(
            "not_found",
            format!("no sprite-motion registration for {character_id} in this project"),
        )),
    }
}

// ---------- group 7: asset routing and provenance ----------

fn register_asset(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let asset = req_obj(&map, "asset")?;
    req_payload_id(&asset, "asset")?;
    let kind = asset.get("kind").and_then(Value::as_str).unwrap_or("");
    if ![
        "sprite",
        "model3d",
        "audio",
        "haptic",
        "text",
        "build",
        "other",
        "blueprint_image",
    ]
    .contains(&kind)
    {
        return Err(ToolFailure::params(
            "asset kind must be sprite, model3d, audio, haptic, text, build, other or blueprint_image",
        ));
    }
    if kind == "blueprint_image" {
        // M-34: a blueprint image is the picture-is-the-save
        // asset kind; its declared shape is the palette-group
        // list of character/1 §4 — each group exactly
        // {name, base, shade_1, shade_2} with canonical
        // #RRGGBB uppercase hexes, pairwise distinct within a
        // group, group names unique. The shape rides as the
        // asset's own payload; no other kind carries it.
        let groups = asset
            .get("palette_groups")
            .and_then(Value::as_array)
            .filter(|g| !g.is_empty())
            .ok_or_else(|| {
                ToolFailure::params(
                    "blueprint_image assets require a non-empty 'palette_groups' array (character/1 palette-group shape)",
                )
            })?;
        let canonical_hex = |s: &str| {
            s.len() == 7
                && s.starts_with('#')
                && s[1..]
                    .chars()
                    .all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c))
        };
        let mut names = std::collections::BTreeSet::new();
        for g in groups {
            let go = g
                .as_object()
                .ok_or_else(|| ToolFailure::params("palette group must be an object"))?;
            if go.len() != 4
                || !["name", "base", "shade_1", "shade_2"]
                    .iter()
                    .all(|k| go.contains_key(*k))
            {
                return Err(ToolFailure::params(
                    "palette group carries exactly the fields name, base, shade_1, shade_2",
                ));
            }
            let name = go["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| ToolFailure::params("palette group requires a non-empty 'name'"))?;
            if !names.insert(name.to_string()) {
                return Err(ToolFailure::params(format!(
                    "palette group name '{name}' is duplicated"
                )));
            }
            let mut hexes = std::collections::BTreeSet::new();
            for k in ["base", "shade_1", "shade_2"] {
                let h = go[k].as_str().unwrap_or("");
                if !canonical_hex(h) {
                    return Err(ToolFailure::params(format!(
                        "palette group '{name}' field '{k}' must be a canonical #RRGGBB uppercase hex: {h}"
                    )));
                }
                if !hexes.insert(h.to_string()) {
                    return Err(ToolFailure::params(format!(
                        "palette group '{name}' hexes must be pairwise distinct"
                    )));
                }
            }
        }
    }
    let route = asset.get("route_to").and_then(Value::as_str).unwrap_or("");
    if !["lumen", "torori", "ache", "neemu", "local", "unassigned"].contains(&route) {
        return Err(ToolFailure::params(
            "asset route_to must name its specialist owner: lumen, torori, ache, neemu, local or unassigned",
        ));
    }
    gated_write(
        store,
        &mut state,
        Op::RegisterAsset {
            asset: asset.clone(),
        },
    )?;
    let id = asset["id"].as_str().unwrap_or("");
    let stored = find_by_id(state.doc("assets"), "assets", id).cloned();
    Ok(json!({"project": state.slug, "asset": stored}))
}

fn list_assets(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(json!({
        "project": state.slug,
        "assets": state.doc("assets")["assets"],
        "handoffs": state.doc("assets")["handoffs"]
    }))
}

fn record_asset_handoff(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let asset_id = req_id(&map, "asset")?;
    let target = req_str(&map, "target")?;
    let specialists = ["lumen", "torori", "ache", "neemu", "slipway"];
    if !specialists.contains(&target.as_str()) && channels::find_channel(&target).is_none() {
        return Err(ToolFailure::params(format!(
            "handoff target must be a specialist ({}) or a registry channel id: {target}",
            specialists.join(", ")
        )));
    }
    gated_write(
        store,
        &mut state,
        Op::RecordAssetHandoff {
            asset_id: asset_id.clone(),
            target,
        },
    )?;
    Ok(json!({
        "project": state.slug,
        "handoffs": state.doc("assets")["handoffs"]
    }))
}

fn register_chain(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let chain = req_obj(&map, "chain")?;
    crate::chains::validate_chain(&chain).map_err(ToolFailure::params)?;
    gated_write(
        store,
        &mut state,
        Op::RegisterChain {
            chain: chain.clone(),
        },
    )?;
    let id = chain["id"].as_str().unwrap_or("");
    let stored = crate::chains::find_chain(&state, id).cloned();
    Ok(json!({"project": state.slug, "chain": stored}))
}

fn list_chains(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(crate::chains::list_state(&state))
}

fn get_chain(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let id = req_id(&map, "chain")?;
    crate::chains::get_state(&state, &id).ok_or_else(|| {
        ToolFailure::domain("unknown_chain", format!("no keeper chain named '{id}'"))
    })
}

fn run_chain_validation(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let id = req_id(&map, "chain")?;
    gated_write(
        store,
        &mut state,
        Op::RecordChainValidation {
            chain_id: id.clone(),
        },
    )?;
    let view = crate::chains::get_state(&state, &id).expect("gate checked the chain exists");
    let latest = view["runs"]
        .as_array()
        .and_then(|runs| runs.last().cloned());
    Ok(json!({
        "project": state.slug,
        "chain": id,
        "validation": view["validation"],
        "run": latest
    }))
}

fn intake_session_record(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let id = req_id(&map, "chain")?;
    let record = req_obj(&map, "record")?;
    let conditioning = req_obj(&map, "conditioning")?;
    if crate::model::canonical(&record).len() > 1_048_576 {
        return Err(ToolFailure::params(
            "record exceeds the 1 MiB bound for a session record",
        ));
    }
    gated_write(
        store,
        &mut state,
        Op::IntakeSessionRecord {
            chain_id: id.clone(),
            record,
            conditioning,
        },
    )?;
    crate::chains::get_state(&state, &id).ok_or_else(|| {
        ToolFailure::domain("unknown_chain", format!("no keeper chain named '{id}'"))
    })
}

fn activate_chain(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let id = req_id(&map, "chain")?;
    let mut custody_refusals: Vec<String> = Vec::new();
    if let Some(items) = map.get("custody_refusals") {
        let Some(items) = items.as_array() else {
            return Err(ToolFailure::params(
                "custody_refusals must be an array of verbatim refusal strings",
            ));
        };
        for item in items {
            match item.as_str() {
                Some(s) if !s.trim().is_empty() && s.len() <= 4000 => {
                    custody_refusals.push(s.to_string());
                }
                _ => {
                    return Err(ToolFailure::params(
                        "custody_refusals entries must be nonblank strings of at most 4000 bytes",
                    ));
                }
            }
        }
    }
    gated_write(
        store,
        &mut state,
        Op::ActivateChain {
            chain_id: id.clone(),
            custody_refusals,
        },
    )?;
    let view = crate::chains::get_state(&state, &id).ok_or_else(|| {
        ToolFailure::domain("unknown_chain", format!("no keeper chain named '{id}'"))
    })?;
    let run = view["runs"]
        .as_array()
        .and_then(|runs| runs.last())
        .cloned()
        .unwrap_or(Value::Null);
    Ok(json!({
        "activated": true,
        "chain": view["chain"],
        "run": run,
        "gate": crate::chains::VERSION,
    }))
}

fn record_custody_refusal(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let id = req_id(&map, "chain")?;
    let refusal = req_str(&map, "refusal")?;
    if refusal.len() > 4000 {
        return Err(ToolFailure::params("refusal must be at most 4000 bytes"));
    }
    gated_write(
        store,
        &mut state,
        Op::RecordCustodyRefusal {
            chain_id: id.clone(),
            refusal,
        },
    )?;
    crate::chains::get_state(&state, &id).ok_or_else(|| {
        ToolFailure::domain("unknown_chain", format!("no keeper chain named '{id}'"))
    })
}

// ---------- group 7b: portrait-lock registry ----------

fn register_portrait(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let portrait = req_obj(&map, "portrait")?;
    let id = req_payload_id(&portrait, "portrait")?;
    let character = match portrait.get("character").and_then(Value::as_str) {
        Some(c) if is_valid_id(c) => c.to_string(),
        _ => {
            return Err(ToolFailure::params(
                "portrait requires a 'character' that is a lowercase slug",
            ));
        }
    };
    let path = match portrait.get("path").and_then(Value::as_str) {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => return Err(ToolFailure::params("portrait requires a 'path'")),
    };
    if !std::path::Path::new(&path).is_absolute() {
        return Err(ToolFailure::params(
            "portrait path must be absolute; the registry records frames of record, not relative guesses",
        ));
    }
    let set = match portrait.get("set").and_then(Value::as_str) {
        Some(s) if is_valid_id(s) => s.to_string(),
        _ => {
            return Err(ToolFailure::params(
                "portrait requires a 'set' that is a lowercase slug",
            ));
        }
    };
    let status = match portrait.get("status").and_then(Value::as_str) {
        None => "candidate".to_string(),
        Some(s) if crate::portraits::REGISTER_STATUSES.contains(&s) => s.to_string(),
        Some("locked") => {
            return Err(ToolFailure::params(
                "a frame is not registered locked; lock_portrait records the lock with its ruling",
            ));
        }
        Some("superseded") => {
            return Err(ToolFailure::params(
                "superseded is a chain outcome, not a registration status",
            ));
        }
        Some(other) => {
            return Err(ToolFailure::params(format!(
                "portrait status must be candidate, working-set or defective: {other}"
            )));
        }
    };
    let mut supersedes: Vec<Value> = Vec::new();
    if let Some(items) = portrait.get("supersedes") {
        let Some(items) = items.as_array() else {
            return Err(ToolFailure::params(
                "portrait supersedes must be an array of portrait ids",
            ));
        };
        for item in items {
            match item.as_str() {
                Some(s) if is_valid_id(s) => supersedes.push(json!(s)),
                _ => {
                    return Err(ToolFailure::params(
                        "portrait supersedes entries must be lowercase slug ids",
                    ));
                }
            }
        }
    }
    let ruling = match portrait.get("ruling") {
        None | Some(Value::Null) => Value::Null,
        Some(r) if r.is_object() => r.clone(),
        Some(_) => {
            return Err(ToolFailure::params(
                "portrait ruling must be an object with date and quote",
            ));
        }
    };
    let note = match portrait.get("note") {
        None | Some(Value::Null) => Value::Null,
        Some(n) if n.is_string() => n.clone(),
        Some(_) => return Err(ToolFailure::params("portrait note must be a string")),
    };
    let origin_lane = match portrait.get("origin_lane").and_then(Value::as_str) {
        None => "ntranch",
        Some(l) if gate::ORIGIN_LANES.contains(&l) => l,
        Some(other) => {
            return Err(ToolFailure::params(format!(
                "origin_lane must be ntranch or qompassai: {other}"
            )));
        }
    };
    let content_label = match portrait.get("content_label").and_then(Value::as_str) {
        None => "sfw",
        Some(l) if gate::CONTENT_LABELS.contains(&l) => l,
        Some(other) => {
            return Err(ToolFailure::params(format!(
                "content_label must be sfw or nsfw: {other}"
            )));
        }
    };
    // The pin is recomputed from the frame's bytes here — never
    // taken from the caller — so a registered sha256 is a
    // measurement, not a claim.
    let Some(sha256) = crate::portraits::sha256_file(std::path::Path::new(&path)) else {
        return Err(ToolFailure::domain(
            "frame_unreadable",
            format!(
                "cannot read the frame at {path}; a portrait pin is recomputed from the frame's bytes, so an unreadable frame cannot be registered"
            ),
        ));
    };
    let asset = json!({
        "id": id,
        "kind": "sprite",
        "sha256": sha256,
        "provenance": {"source": path},
        "origin_lane": origin_lane,
        "content_label": content_label,
        "route_to": "local"
    });
    let entry = json!({
        "id": id,
        "character": character,
        "set": set,
        "path": path,
        "sha256": sha256,
        "status": status,
        "supersedes": supersedes,
        "superseded_by": null,
        "ruling": ruling,
        "note": note
    });
    gated_write(store, &mut state, Op::RegisterPortrait { entry, asset })?;
    Ok(json!({
        "project": state.slug,
        "portrait": find_by_id(state.doc("portraits"), "entries", &id).cloned(),
        "asset": find_by_id(state.doc("assets"), "assets", &id).cloned()
    }))
}

fn lock_portrait(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let character = req_id(&map, "character")?;
    // The ruling is required by the gate, not by params shape: a
    // missing ruling is the gate's typed `ruling_required`
    // refusal, so it is passed through (empty when absent)
    // rather than rejected here as a shape error.
    let ruling = opt_obj(&map, "ruling").unwrap_or_else(|| json!({}));
    let entry_id = match (opt_str(&map, "portrait"), opt_str(&map, "path")) {
        (Some(id), None) => {
            if !is_valid_id(&id) {
                return Err(ToolFailure::params("portrait must be a lowercase slug id"));
            }
            id
        }
        (None, Some(path)) => {
            match arr(state.doc("portraits"), "entries")
                .iter()
                .find(|e| e.get("path").and_then(Value::as_str) == Some(path.as_str()))
            {
                Some(e) => e["id"].as_str().unwrap_or("").to_string(),
                None => {
                    return Err(ToolFailure::domain(
                        "unknown_portrait",
                        format!("no registered portrait at {path}"),
                    ));
                }
            }
        }
        _ => {
            return Err(ToolFailure::params(
                "lock_portrait takes exactly one of 'portrait' (id) or 'path'",
            ));
        }
    };
    gated_write(
        store,
        &mut state,
        Op::LockPortrait {
            character,
            entry_id: entry_id.clone(),
            ruling,
        },
    )?;
    Ok(json!({
        "project": state.slug,
        "portrait": find_by_id(state.doc("portraits"), "entries", &entry_id).cloned()
    }))
}

fn get_portrait_lock(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    match (opt_str(&map, "character"), opt_str(&map, "path")) {
        (Some(character), None) => {
            if !crate::portraits::character_exists(&state, &character)
                && !crate::portraits::has_entries(&state, &character)
            {
                return Err(ToolFailure::domain(
                    "unknown_character",
                    format!("no character '{character}' in this project"),
                ));
            }
            Ok(crate::portraits::get_view(&state, &character))
        }
        (None, Some(path)) => Ok(crate::portraits::verdict_for_path(&state, &path)),
        _ => Err(ToolFailure::params(
            "get_portrait_lock takes exactly one of 'character' or 'path'",
        )),
    }
}

fn list_portrait_locks(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(crate::portraits::list_view(&state))
}

fn list_portrait_history(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let character = req_id(&map, "character")?;
    if !crate::portraits::character_exists(&state, &character)
        && !crate::portraits::has_entries(&state, &character)
    {
        return Err(ToolFailure::domain(
            "unknown_character",
            format!("no character '{character}' in this project"),
        ));
    }
    Ok(crate::portraits::history_view(&state, &character))
}

// ---------- group 8: playtest and QA ----------

fn run_playtest(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let seed = map.get("seed").and_then(Value::as_u64).unwrap_or(1);
    let max_steps = map
        .get("max_steps")
        .and_then(Value::as_u64)
        .map_or(crate::model::PLAYTEST_DEFAULT_STEPS, |n| n as usize);
    let generated = playtest::generate_playtest(&state, seed, max_steps);
    let seq = arr(state.doc("qa"), "runs").len() + 1;
    let run = json!({
        "id": format!("run-{seq}"),
        "seed": seed,
        "max_steps": max_steps,
        "start": generated["start"],
        "steps_count": generated["steps_count"],
        "truncated": generated["truncated"],
        "stop_reason": generated["stop_reason"],
        "hash": generated["hash"]
    });
    gated_write(
        store,
        &mut state,
        Op::RecordPlaytestRun { run: run.clone() },
    )?;
    Ok(json!({"project": state.slug, "run": run}))
}

fn verify_replay(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let run_id = req_str(&map, "run")?;
    let Some(run) = arr(state.doc("qa"), "runs")
        .iter()
        .find(|r| r.get("id").and_then(Value::as_str) == Some(run_id.as_str()))
    else {
        return Err(ToolFailure::domain(
            "unknown_run",
            format!("no recorded playtest run '{run_id}'"),
        ));
    };
    let seed = run.get("seed").and_then(Value::as_u64).unwrap_or(1);
    let max_steps = run
        .get("max_steps")
        .and_then(Value::as_u64)
        .map_or(crate::model::PLAYTEST_DEFAULT_STEPS, |n| n as usize);
    let regenerated = playtest::generate_playtest(&state, seed, max_steps);
    let recorded_hash = run.get("hash").cloned().unwrap_or(Value::Null);
    let current_hash = regenerated["hash"].clone();
    Ok(json!({
        "project": state.slug,
        "run": run_id,
        "match": recorded_hash == current_hash,
        "recorded_hash": recorded_hash,
        "current_hash": current_hash,
        "note": if recorded_hash == current_hash {
            "the authored graph still replays byte-identically"
        } else {
            "the graph changed since the run was recorded (or the run was recorded against other state)"
        }
    }))
}

fn add_screenshot_spec(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let spec = req_obj(&map, "spec")?;
    req_payload_id(&spec, "screenshot spec")?;
    if spec.get("node").and_then(Value::as_str).is_none() {
        return Err(ToolFailure::params("a screenshot spec requires a 'node'"));
    }
    gated_write(store, &mut state, Op::AddScreenshotSpec { spec })?;
    Ok(json!({
        "project": state.slug,
        "screenshot_specs": state.doc("qa")["screenshot_specs"]
    }))
}

fn record_defect(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let defect = req_obj(&map, "defect")?;
    req_payload_id(&defect, "defect")?;
    if defect.get("title").and_then(Value::as_str).is_none() {
        return Err(ToolFailure::params("a defect requires a 'title'"));
    }
    let severity = defect.get("severity").and_then(Value::as_str).unwrap_or("");
    if !["low", "medium", "high", "critical"].contains(&severity) {
        return Err(ToolFailure::params(
            "defect severity must be low, medium, high or critical",
        ));
    }
    gated_write(store, &mut state, Op::RecordDefect { defect })?;
    Ok(json!({
        "project": state.slug,
        "defects": state.doc("qa")["defects"]
    }))
}

fn list_defects(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let status = opt_str(&map, "status");
    let defects: Vec<Value> = arr(state.doc("qa"), "defects")
        .iter()
        .filter(|d| {
            status.is_none()
                || d.get("status").and_then(Value::as_str) == status.as_deref()
                || (status.as_deref() == Some("open") && d.get("status").is_none())
        })
        .cloned()
        .collect();
    Ok(json!({"project": state.slug, "defects": defects, "count": defects.len()}))
}

// ---------- group 9: channel registry + release handoff ----------

fn list_channels(_store: &mut Store, args: &Value) -> R<Value> {
    let _ = args_object(args)?;
    let registry = channels::registry_json();
    let verified = channels::CHANNELS
        .iter()
        .filter(|c| c.verification_status == "verified")
        .count();
    let mut sections = serde_json::Map::new();
    for name in channels::SECTIONS {
        let count = channels::CHANNELS
            .iter()
            .filter(|c| c.section == name)
            .count();
        sections.insert(name.to_string(), json!(count));
    }
    Ok(json!({
        "channels": registry,
        "count": channels::CHANNELS.len(),
        "verified": verified,
        "flagged": channels::CHANNELS.len() - verified,
        "sections": sections,
        "note": "flagged channels failed live verification at build time; the gate refuses handoffs to them. Sections (D-128 annex): assets_sfw / services_sfw are SFW-only channels, never adult channels; services channels take commissions, not releases"
    }))
}

fn get_channel(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "channel")?;
    match channels::find_channel(&id) {
        Some(c) => Ok(channels::channel_json(c)),
        None => Err(ToolFailure::domain(
            "unknown_channel",
            format!("'{id}' is not in the channel-target registry"),
        )),
    }
}

fn prepare_handoff(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, mut state) = load_project(store, &map)?;
    let channel = req_id(&map, "channel")?;
    let Some(artifacts) = map.get("artifacts").and_then(Value::as_array) else {
        return Err(ToolFailure::params(
            "artifacts must be an array of {name, sha256, kind}",
        ));
    };
    for artifact in artifacts {
        if !artifact.is_object()
            || artifact.get("name").and_then(Value::as_str).is_none()
            || artifact.get("sha256").and_then(Value::as_str).is_none()
        {
            return Err(ToolFailure::params(
                "each artifact requires name and sha256 (the gate verifies the digest)",
            ));
        }
    }
    gated_write(
        store,
        &mut state,
        Op::PrepareHandoff {
            channel,
            artifacts: artifacts.clone(),
        },
    )?;
    let handoffs = state.doc("releases")["handoffs"].clone();
    let latest = arr(state.doc("releases"), "handoffs").last().cloned();
    Ok(json!({
        "project": state.slug,
        "handoff": latest,
        "handoffs": handoffs
    }))
}

fn list_handoffs(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    Ok(json!({
        "project": state.slug,
        "handoffs": state.doc("releases")["handoffs"]
    }))
}

/// The in-tree kit directory: `web/kit` at the repository
/// root. This crate lives in the repository's `ardor/`
/// directory, so the root is one level up from the manifest
/// dir. The server is built from the tree it serves, so the
/// build tree is the anchor; the `kit` argument overrides.
fn default_web_kit_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web/kit")
}

/// Group 9: package a web bundle (estate-web-bundle/1) for
/// a project from its authored inputs — validate, then
/// drive the in-tree packager (web/kit/package-game.mjs,
/// the estate WebGPU kit folded into this tree; Owner
/// ruling 2026-12-27) and relay its manifest. An output
/// build: the project record is not modified.
fn web_package(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (slug, _state) = load_project(store, &map)?;
    let glb = req_str(&map, "glb")?;
    let game = req_str(&map, "game")?;
    let out = req_str(&map, "out")?;
    let kit = opt_str(&map, "kit")
        .map(PathBuf::from)
        .unwrap_or_else(default_web_kit_dir);
    let packager = kit.join("package-game.mjs");
    if !packager.is_file() {
        return Err(ToolFailure::domain(
            "web_kit_missing",
            format!(
                "no packager at {} (the in-tree web/kit is absent, or the kit override names another directory)",
                packager.display()
            ),
        ));
    }
    let game_dir = PathBuf::from(&game);
    for (label, path) in [
        ("glb", PathBuf::from(&glb)),
        ("game.js", game_dir.join("game.js")),
        ("level.json", game_dir.join("level.json")),
    ] {
        if !path.is_file() {
            return Err(ToolFailure::domain(
                "web_input_missing",
                format!("{label} input does not exist: {}", path.display()),
            ));
        }
    }
    let mut argv: Vec<String> = vec![
        packager.to_string_lossy().into_owned(),
        "--glb".to_string(),
        glb,
        "--game".to_string(),
        game_dir.join("game.js").to_string_lossy().into_owned(),
        "--level".to_string(),
        game_dir.join("level.json").to_string_lossy().into_owned(),
        "--out".to_string(),
        out.clone(),
    ];
    if let Some(title) = opt_str(&map, "title") {
        argv.push("--title".to_string());
        argv.push(title);
    }
    if map.get("force").and_then(Value::as_bool).unwrap_or(false) {
        argv.push("--force".to_string());
    }
    let output = Command::new("node")
        .args(&argv)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            ToolFailure::domain("web_package_failed", format!("node failed to start: {e}"))
        })?;
    if !output.status.success() {
        return Err(ToolFailure::domain(
            "web_package_failed",
            format!(
                "packager exited {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    let manifest: Value = serde_json::from_slice(&output.stdout).map_err(|e| {
        ToolFailure::domain(
            "web_manifest_invalid",
            format!("packager stdout is not its manifest JSON: {e}"),
        )
    })?;
    Ok(json!({
        "project": slug,
        "bundle": out,
        "manifest": manifest
    }))
}

// ---------- group 10: channel credentials and sessions ----------

fn register_channel_account(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let record = req_obj(&map, "record")?;
    for key in ["channel", "account", "credential_kind", "store_ref"] {
        if record.get(key).is_none() {
            return Err(ToolFailure::params(format!(
                "account record requires '{key}' (channel, account identity, credential kind, store reference)"
            )));
        }
    }
    let stored = gated_account_write(store, AccountOp::RegisterAccount { record })?;
    let accounts = store.load_accounts()?;
    let _ = &accounts;
    Ok(json!({
        "account": accounts::account_status(&stored, None),
        "note": "reference registered; the value itself never entered Ardor — it lives in the named estate store"
    }))
}

fn list_channel_accounts(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let accounts = store.load_accounts()?;
    let channel = opt_str(&map, "channel");
    let now = opt_str(&map, "now");
    let statuses: Vec<Value> = arr(&accounts, "accounts")
        .iter()
        .filter(|a| {
            channel.is_none() || a.get("channel").and_then(Value::as_str) == channel.as_deref()
        })
        .map(|a| accounts::account_status(a, now.as_deref()))
        .collect();
    Ok(json!({"accounts": statuses, "count": statuses.len()}))
}

fn get_channel_account(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let channel_id = req_id(&map, "channel")?;
    let now = opt_str(&map, "now");
    let Some(channel) = channels::find_channel(&channel_id) else {
        return Err(ToolFailure::domain(
            "unknown_channel",
            format!("'{channel_id}' is not in the channel-target registry"),
        ));
    };
    let accounts = store.load_accounts()?;
    let statuses: Vec<Value> = arr(&accounts, "accounts")
        .iter()
        .filter(|a| a.get("channel").and_then(Value::as_str) == Some(channel_id.as_str()))
        .map(|a| accounts::account_status(a, now.as_deref()))
        .collect();
    Ok(json!({
        "channel": channels::channel_json(channel),
        "accounts": statuses,
        "count": statuses.len()
    }))
}

fn record_auth_verification(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let account_id = req_str(&map, "account_id")?;
    let result = req_enum(&map, "result", &["verified", "failed"])?;
    let method = req_str(&map, "method")?;
    let verified_at = req_str(&map, "verified_at")?;
    let detail = opt_str(&map, "detail");
    let stored = gated_account_write(
        store,
        AccountOp::RecordVerification {
            account_id,
            result,
            method,
            verified_at,
            detail,
        },
    )?;
    Ok(json!({
        "account": accounts::account_status(&stored, None),
        "note": "attestation recorded; the probe ran on the value holder's side — Ardor never saw the credential"
    }))
}

fn credential_status(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let accounts = store.load_accounts()?;
    let channel = opt_str(&map, "channel");
    let now = opt_str(&map, "now");
    // Per-channel rollup over the whole registry, so missing auth
    // is visible, not just present auth.
    let mut rows = Vec::new();
    for c in channels::CHANNELS {
        if let Some(want) = &channel
            && c.id != want
        {
            continue;
        }
        let records: Vec<Value> = arr(&accounts, "accounts")
            .iter()
            .filter(|a| a.get("channel").and_then(Value::as_str) == Some(c.id))
            .map(|a| accounts::account_status(a, now.as_deref()))
            .collect();
        let best = if records
            .iter()
            .any(|r| r["status"].as_str() == Some("verified"))
        {
            "verified"
        } else if records.is_empty() {
            "missing"
        } else if records
            .iter()
            .any(|r| r["status"].as_str() == Some("expired"))
        {
            "expired"
        } else {
            "unverified"
        };
        rows.push(json!({
            "channel": c.id,
            "auth_kind": channels::auth_for(c.id).map(|a| a.kind),
            "status": best,
            "accounts": records
        }));
    }
    Ok(json!({"channels": rows, "count": rows.len()}))
}

fn probe_channel_auth(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let channel_id = req_id(&map, "channel")?;
    let Some(channel) = channels::find_channel(&channel_id) else {
        return Err(ToolFailure::domain(
            "unknown_channel",
            format!("'{channel_id}' is not in the channel-target registry"),
        ));
    };
    let auth = channels::auth_for(&channel_id);
    let accounts = store.load_accounts()?;
    let statuses: Vec<Value> = arr(&accounts, "accounts")
        .iter()
        .filter(|a| a.get("channel").and_then(Value::as_str) == Some(channel_id.as_str()))
        .map(|a| accounts::account_status(a, None))
        .collect();
    Ok(json!({
        "channel": channel.id,
        "credential_kind": auth.map(|a| a.kind),
        "probe": auth.map(|a| a.probe),
        "auth_note": auth.map(|a| a.note),
        "accounts": statuses,
        "how_it_works": "Ardor holds no credential value, so the probe runs on the value holder's side (primo pass / Secure Vault flow); record its outcome with record_auth_verification"
    }))
}

fn publish_preflight(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_slug, state) = load_project(store, &map)?;
    let channel = req_id(&map, "channel")?;
    let now = opt_str(&map, "now");
    let accounts = store.load_accounts()?;
    Ok(accounts::publish_preflight(
        &state,
        &accounts,
        &channel,
        now.as_deref(),
    ))
}

// ---------- group 11: colour measurement (M-2) ----------
//
// Read tools: they measure image files on the server host and
// never touch the store or the gate. Geometry (regions, iris and
// pupil centres) is per-game CONFIG — inline arguments, a presets
// document passed as `config`, or a built-in `preset` — never
// code. The mechanisms live in crate::colour.

fn parse_centre_arg(v: &Value, what: &str) -> R<(i64, i64)> {
    let err = || ToolFailure::params(format!("{what} must be a [x, y] pair of integers"));
    let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(err)?;
    match (a[0].as_i64(), a[1].as_i64()) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err(err()),
    }
}

fn parse_centres_arg(v: &Value, key: &str) -> R<Vec<(i64, i64)>> {
    let arr = v.as_array().ok_or_else(|| {
        ToolFailure::params(format!("argument {key} must be an array of [x, y] pairs"))
    })?;
    if arr.len() > 64 {
        return Err(ToolFailure::params(format!(
            "argument {key} is capped at 64 centres"
        )));
    }
    arr.iter().map(|c| parse_centre_arg(c, key)).collect()
}

fn parse_regions_arg(v: &Value) -> R<Vec<colour::Region>> {
    let arr = v.as_array().ok_or_else(|| {
        ToolFailure::params("argument regions must be an array of {name, at, size?}")
    })?;
    if arr.len() > 64 {
        return Err(ToolFailure::params(
            "argument regions is capped at 64 entries",
        ));
    }
    let mut regions = Vec::new();
    for item in arr {
        let obj = item.as_object().ok_or_else(|| {
            ToolFailure::params("each region must be an object {name, at, size?}")
        })?;
        for key in obj.keys() {
            if !["name", "at", "size"].contains(&key.as_str()) {
                return Err(ToolFailure::params(format!("unknown region field: {key}")));
            }
        }
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ToolFailure::params("each region needs a non-empty name"))?
            .to_string();
        let at = obj
            .get("at")
            .ok_or_else(|| ToolFailure::params(format!("region {name} needs an at [x, y]")))?;
        let (x, y) = parse_centre_arg(at, "region at")?;
        let size = match obj.get("size") {
            None => 48,
            Some(s) => s
                .as_u64()
                .filter(|s| (1..=1024).contains(s))
                .ok_or_else(|| {
                    ToolFailure::params(format!(
                        "region {name} size must be an integer in 1..=1024"
                    ))
                })? as u32,
        };
        regions.push(colour::Region { name, x, y, size });
    }
    Ok(regions)
}

/// A strict sub-object (thresholds / rule / iris_rule): unknown
/// fields are params errors, as at the top level.
fn strict_sub_object(
    map: &Map<String, Value>,
    key: &str,
    allowed: &[&str],
) -> R<Option<Map<String, Value>>> {
    match map.get(key) {
        None => Ok(None),
        Some(v) => {
            let obj = v
                .as_object()
                .ok_or_else(|| ToolFailure::params(format!("argument {key} must be an object")))?;
            for k in obj.keys() {
                if !allowed.contains(&k.as_str()) {
                    return Err(ToolFailure::params(format!("unknown {key} field: {k}")));
                }
            }
            Ok(Some(obj.clone()))
        }
    }
}

fn parse_thresholds(map: &Map<String, Value>) -> R<colour::DriftThresholds> {
    let mut t = colour::DriftThresholds::default();
    let Some(obj) =
        strict_sub_object(map, "thresholds", &["warn_hue_deg", "warn_sat", "warn_val"])?
    else {
        return Ok(t);
    };
    for (key, slot) in [
        ("warn_hue_deg", &mut t.warn_hue_deg),
        ("warn_sat", &mut t.warn_sat),
        ("warn_val", &mut t.warn_val),
    ] {
        match obj.get(key) {
            None => {}
            Some(Value::Null) => *slot = None,
            Some(v) => {
                let n = v.as_f64().filter(|n| *n >= 0.0).ok_or_else(|| {
                    ToolFailure::params(format!(
                        "thresholds.{key} must be a non-negative number or null"
                    ))
                })?;
                *slot = Some(n);
            }
        }
    }
    Ok(t)
}

fn parse_pupil_rule(map: &Map<String, Value>) -> R<colour::PupilRule> {
    let mut rule = colour::PupilRule::default();
    let Some(obj) = strict_sub_object(
        map,
        "rule",
        &[
            "disc_radius",
            "dark_v_max",
            "dark_fraction_max",
            "mean_median_val_min",
        ],
    )?
    else {
        return Ok(rule);
    };
    if let Some(v) = obj.get("disc_radius") {
        rule.disc_radius = v
            .as_i64()
            .filter(|n| (1..=512).contains(n))
            .ok_or_else(|| ToolFailure::params("rule.disc_radius must be an integer in 1..=512"))?;
    }
    for (key, slot) in [
        ("dark_v_max", &mut rule.dark_v_max),
        ("dark_fraction_max", &mut rule.dark_fraction_max),
        ("mean_median_val_min", &mut rule.mean_median_val_min),
    ] {
        if let Some(v) = obj.get(key) {
            *slot = v
                .as_f64()
                .filter(|n| (0.0..=1.0).contains(n))
                .ok_or_else(|| {
                    ToolFailure::params(format!("rule.{key} must be a number in 0..=1"))
                })?;
        }
    }
    Ok(rule)
}

fn parse_iris_rule(map: &Map<String, Value>) -> R<colour::IrisRule> {
    let mut rule = colour::IrisRule::default();
    let Some(obj) = strict_sub_object(
        map,
        "iris_rule",
        &["r_in", "r_out", "v_min", "v_max", "min_pixels"],
    )?
    else {
        return Ok(rule);
    };
    for (key, slot) in [
        ("r_in", &mut rule.r_in),
        ("r_out", &mut rule.r_out),
        ("v_min", &mut rule.v_min),
        ("v_max", &mut rule.v_max),
    ] {
        if let Some(v) = obj.get(key) {
            *slot = v
                .as_f64()
                .ok_or_else(|| ToolFailure::params(format!("iris_rule.{key} must be a number")))?;
        }
    }
    if let Some(v) = obj.get("min_pixels") {
        rule.min_pixels = v
            .as_u64()
            .filter(|n| (1..=100_000).contains(n))
            .ok_or_else(|| {
                ToolFailure::params("iris_rule.min_pixels must be an integer in 1..=100000")
            })? as usize;
    }
    if !(0.0 <= rule.r_in && rule.r_in < rule.r_out && rule.r_out <= 512.0) {
        return Err(ToolFailure::params(
            "iris_rule needs 0 <= r_in < r_out <= 512",
        ));
    }
    if !(0.0 <= rule.v_min && rule.v_min < rule.v_max && rule.v_max <= 1.0) {
        return Err(ToolFailure::params(
            "iris_rule needs 0 <= v_min < v_max <= 1",
        ));
    }
    Ok(rule)
}

/// Resolve the call's measurement geometry: inline pieces win per
/// kind; a `config` document or built-in `preset` + `character`
/// fills the rest. Without either, the geometry is purely inline.
fn resolve_geometry(map: &Map<String, Value>) -> R<colour::Geometry> {
    let inline_regions = match map.get("regions") {
        Some(v) => Some(parse_regions_arg(v)?),
        None => None,
    };
    let inline_iris = match map.get("iris_centres") {
        Some(v) => Some(parse_centres_arg(v, "iris_centres")?),
        None => None,
    };
    let inline_pupil = match map.get("pupil_centres") {
        Some(v) => Some(parse_centres_arg(v, "pupil_centres")?),
        None => None,
    };
    let preset = opt_str(map, "preset");
    let config = map.get("config").cloned();
    let character = opt_str(map, "character");
    if preset.is_none() && config.is_none() {
        if character.is_some() {
            return Err(ToolFailure::params(
                "character requires a preset or config to resolve against",
            ));
        }
        return Ok(colour::Geometry {
            regions: inline_regions.unwrap_or_default(),
            iris_centres: inline_iris.unwrap_or_default(),
            pupil_centres: inline_pupil.unwrap_or_default(),
            source: "inline".to_string(),
            character: None,
            patch_set: None,
            iris_set: None,
            pupil_set: None,
        });
    }
    let character =
        character.ok_or_else(|| ToolFailure::params("character is required with preset/config"))?;
    let (doc, source) = if let Some(cfg) = config {
        (
            colour::parse_preset_doc(&cfg).map_err(ToolFailure::params)?,
            "config".to_string(),
        )
    } else {
        let name = preset.expect("preset checked above");
        match colour::builtin_preset(&name) {
            Some(Ok(doc)) => (doc, format!("preset:{name}")),
            Some(Err(e)) => return Err(ToolFailure::domain("colour_error", e)),
            None => {
                return Err(ToolFailure::params(format!(
                    "unknown preset: {name} (built-in presets: {})",
                    colour::builtin_preset_names().join(", ")
                )));
            }
        }
    };
    let mut geom = colour::geometry_from_presets(
        &doc,
        source,
        &character,
        opt_str(map, "patch_set").as_deref(),
        opt_str(map, "iris_set").as_deref(),
        opt_str(map, "pupil_set").as_deref(),
    )
    .map_err(ToolFailure::params)?;
    if let Some(r) = inline_regions {
        geom.regions = r;
    }
    if let Some(i) = inline_iris {
        geom.iris_centres = i;
    }
    if let Some(p) = inline_pupil {
        geom.pupil_centres = p;
    }
    Ok(geom)
}

fn colour_sample(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let image = req_str(&map, "image")?;
    let geom = resolve_geometry(&map)?;
    let iris_rule = parse_iris_rule(&map)?;
    let img = colour::load_rgb(&image).map_err(|e| ToolFailure::domain("colour_error", e))?;
    Ok(colour::sample(&img, &image, &geom, &iris_rule))
}

fn colour_drift(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let base = req_str(&map, "base")?;
    let candidate = req_str(&map, "candidate")?;
    let geom = resolve_geometry(&map)?;
    let iris_rule = parse_iris_rule(&map)?;
    let thresholds = parse_thresholds(&map)?;
    let base_img = colour::load_rgb(&base).map_err(|e| ToolFailure::domain("colour_error", e))?;
    let cand_img =
        colour::load_rgb(&candidate).map_err(|e| ToolFailure::domain("colour_error", e))?;
    Ok(colour::drift(
        &base_img,
        &base,
        &cand_img,
        &candidate,
        &geom,
        &iris_rule,
        &thresholds,
    ))
}

fn colour_lock(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let base = req_str(&map, "base")?;
    let candidate = req_str(&map, "candidate")?;
    let output = req_str(&map, "output")?;
    let geom = resolve_geometry(&map)?;
    let base_img = colour::load_rgb(&base).map_err(|e| ToolFailure::domain("colour_error", e))?;
    let cand_img =
        colour::load_rgb(&candidate).map_err(|e| ToolFailure::domain("colour_error", e))?;
    let (corrected, mut report) = colour::colour_lock(&base_img, &cand_img, &geom);
    corrected
        .save(&output)
        .map_err(|e| ToolFailure::domain("colour_error", format!("cannot write {output}: {e}")))?;
    report["base"] = json!(base);
    report["candidate"] = json!(candidate);
    report["output"] = json!(output);
    Ok(report)
}

fn paint_check_edit_locality(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let base_path = req_str(&map, "base")?;
    let variant_path = req_str(&map, "variant")?;
    let mask_path = req_str(&map, "mask")?;
    let base =
        checks2d::load_png_rgba(&base_path).map_err(|e| ToolFailure::domain("check_refused", e))?;
    let variant = checks2d::load_png_rgba(&variant_path)
        .map_err(|e| ToolFailure::domain("check_refused", e))?;
    let mask =
        checks2d::load_png_rgba(&mask_path).map_err(|e| ToolFailure::domain("check_refused", e))?;
    if (variant.width, variant.height) != (base.width, base.height)
        || (mask.width, mask.height) != (base.width, base.height)
    {
        return Err(ToolFailure::domain(
            "check_refused",
            "base, variant and mask must share dimensions",
        ));
    }
    let report = checks2d::edit_locality(
        base.width,
        base.height,
        &base.rgba,
        &variant.rgba,
        &mask.rgba,
    )
    .map_err(|e| ToolFailure::domain("check_refused", e))?;
    Ok(json!({
        "tool": "ardor-checks2d",
        "mode": "edit_locality",
        "base": base_path,
        "variant": variant_path,
        "mask": mask_path,
        "changed_inside": report.changed_inside,
        "changed_outside": report.changed_outside,
        "outside_points": points_json(&report.outside_points),
        "outside_truncated": report.outside_truncated,
        "verdict": if report.pass { "PASS" } else { "FAIL" },
    }))
}

fn pupil_screen(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let image = req_str(&map, "image")?;
    let geom = resolve_geometry(&map)?;
    if geom.pupil_centres.is_empty() {
        return Err(ToolFailure::params(
            "no pupil centres resolved: pass pupil_centres, or preset/config with a character",
        ));
    }
    let rule = parse_pupil_rule(&map)?;
    let img = colour::load_rgb(&image).map_err(|e| ToolFailure::domain("colour_error", e))?;
    colour::pupil(&img, &image, &geom, &rule).map_err(|e| ToolFailure::domain("colour_error", e))
}

// ---------- group 12: sheet building + clip verification ----------
// Media file tools (M-3/M-4 of the game-lessons-to-MCP mapping):
// they read and write files the caller names, never project
// state, so they do not touch the decide() gate — the
// generate_playtest pattern: compute over files, report.

fn opt_u32(map: &Map<String, Value>, key: &str) -> Option<u32> {
    map.get(key).and_then(Value::as_u64).map(|n| n as u32)
}

fn opt_i64_arg(map: &Map<String, Value>, key: &str) -> Option<i64> {
    map.get(key).and_then(Value::as_i64)
}

fn req_paths(map: &Map<String, Value>) -> R<Vec<String>> {
    let Some(items) = map.get("paths").and_then(Value::as_array) else {
        return Err(ToolFailure::params("missing or non-array argument: paths"));
    };
    if items.is_empty() {
        return Err(ToolFailure::params(
            "argument paths must name at least one file or directory",
        ));
    }
    items
        .iter()
        .map(|v| match v.as_str() {
            Some(s) if !s.is_empty() => Ok(s.to_string()),
            _ => Err(ToolFailure::params(
                "argument paths must be non-empty strings",
            )),
        })
        .collect()
}

// Sprite pipeline sync (group 25): thin handlers over
// `spritesync` — the domain module owns the check, the
// registry, and every refusal code.

fn sprite_set_check(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let source_dir = req_str(&map, "source_dir")?;
    Ok(crate::spritesync::check(std::path::Path::new(&source_dir)))
}

fn sprite_set_register(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let project_dir = req_str(&map, "project_dir")?;
    let source_dir = req_str(&map, "source_dir")?;
    crate::spritesync::register(
        std::path::Path::new(&project_dir),
        std::path::Path::new(&source_dir),
    )
    .map_err(|e| ToolFailure::domain(e.code, e.message))
}

fn sprite_set_resync(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let project_dir = req_str(&map, "project_dir")?;
    let set_id = req_str(&map, "set_id")?;
    if !crate::spritesync::valid_set_id(&set_id) {
        return Err(ToolFailure::params(format!(
            "argument set_id must be a valid set id (1-64 chars of [A-Za-z0-9._-], not dot-leading): {set_id}"
        )));
    }
    crate::spritesync::resync(std::path::Path::new(&project_dir), &set_id)
        .map_err(|e| ToolFailure::domain(e.code, e.message))
}

fn sheet_build(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let mode = req_enum(&map, "mode", &["row", "cast"])?;
    let out = req_str(&map, "out")?;
    let preset_name = opt_str(&map, "preset").unwrap_or_else(|| "moondeep".to_string());
    let preset = crate::sheet::preset_by_name(&preset_name).ok_or_else(|| {
        ToolFailure::params(format!(
            "unknown sheet preset: {preset_name} (known: {})",
            crate::sheet::preset_names().join(", ")
        ))
    })?;
    let Some(panel_items) = map.get("panels").and_then(Value::as_array) else {
        return Err(ToolFailure::params("missing or non-array argument: panels"));
    };
    let mut panels = Vec::with_capacity(panel_items.len());
    for (i, item) in panel_items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            return Err(ToolFailure::params(format!(
                "panels[{i}] must be an object"
            )));
        };
        for key in obj.keys() {
            if !["path", "class", "label"].contains(&key.as_str()) {
                return Err(ToolFailure::params(format!(
                    "panels[{i}]: unknown key: {key}"
                )));
            }
        }
        let get = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
        panels.push(crate::sheet::PanelInput {
            path: get("path").unwrap_or_default(),
            class: get("class").unwrap_or_default(),
            label: get("label").unwrap_or_default(),
        });
    }
    let request = crate::sheet::SheetRequest {
        mode,
        panels,
        out_name: out,
        out_dir: opt_str(&map, "dir").unwrap_or_else(|| ".".to_string()),
        preset,
        cols: opt_u32(&map, "cols"),
        scale: opt_u32(&map, "scale"),
        pad: opt_i64_arg(&map, "pad"),
        gap: opt_i64_arg(&map, "gap"),
        band: opt_i64_arg(&map, "band"),
        font_size: opt_i64_arg(&map, "font_size"),
        sidecar: map.get("sidecar").and_then(Value::as_bool).unwrap_or(false),
    };
    crate::sheet::build_sheet(&request).map_err(|e| ToolFailure::domain("sheet_refused", e.0))
}

/// Parse an `[r, g, b]` / `[r, g, b, a]` channel array
/// (alpha defaults to 255).
fn parse_rgba(value: &Value, what: &str) -> R<[u8; 4]> {
    let Some(parts) = value.as_array() else {
        return Err(ToolFailure::params(format!(
            "{what} must be [r, g, b] or [r, g, b, a]"
        )));
    };
    if parts.len() != 3 && parts.len() != 4 {
        return Err(ToolFailure::params(format!(
            "{what} must be [r, g, b] or [r, g, b, a]"
        )));
    }
    let mut rgba = [0u8; 4];
    rgba[3] = 255;
    for (i, part) in parts.iter().enumerate() {
        match part.as_u64() {
            Some(n) if n <= 255 => rgba[i] = n as u8,
            _ => {
                return Err(ToolFailure::params(format!(
                    "{what} channels must be integers in 0..=255"
                )));
            }
        }
    }
    Ok(rgba)
}

fn paint_fill(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let line_path = req_str(&map, "line")?;
    let out_path = req_str(&map, "out")?;
    let barrier = match map.get("barrier_max_luminance") {
        None => 128u8,
        Some(v) => match v.as_u64() {
            Some(n) if n <= 255 => n as u8,
            _ => {
                return Err(ToolFailure::params(
                    "barrier_max_luminance must be an integer in 0..=255",
                ));
            }
        },
    };
    let mut palette: std::collections::BTreeMap<String, [u8; 4]> =
        std::collections::BTreeMap::new();
    if let Some(p) = map.get("palette") {
        let Some(obj) = p.as_object() else {
            return Err(ToolFailure::params(
                "palette must be an object mapping style names to [r, g, b] or [r, g, b, a]",
            ));
        };
        for (name, value) in obj {
            palette.insert(
                name.clone(),
                parse_rgba(value, &format!("palette style {name}"))?,
            );
        }
    }
    let Some(points) = map.get("points").and_then(Value::as_array) else {
        return Err(ToolFailure::params(
            "points must be a non-empty array of {x, y, style|color}",
        ));
    };
    if points.is_empty() {
        return Err(ToolFailure::params(
            "points must be a non-empty array of {x, y, style|color}",
        ));
    }
    let mut seeds: Vec<crate::fill::FillSeed> = Vec::with_capacity(points.len());
    for (i, point) in points.iter().enumerate() {
        let Some(obj) = point.as_object() else {
            return Err(ToolFailure::params(format!(
                "points[{i}] must be an object"
            )));
        };
        for key in obj.keys() {
            if !["x", "y", "style", "color"].contains(&key.as_str()) {
                return Err(ToolFailure::params(format!(
                    "points[{i}]: unknown argument: {key}"
                )));
            }
        }
        let coord = |key: &str| -> R<u32> {
            match obj.get(key).and_then(Value::as_u64) {
                Some(n) if n <= u64::from(u32::MAX) => Ok(n as u32),
                _ => Err(ToolFailure::params(format!(
                    "points[{i}].{key} must be a non-negative integer"
                ))),
            }
        };
        let style = match obj.get("style") {
            None => None,
            Some(v) => match v.as_str() {
                Some(s) if !s.is_empty() => Some(s.to_string()),
                _ => {
                    return Err(ToolFailure::params(format!(
                        "points[{i}].style must be a non-empty string"
                    )));
                }
            },
        };
        let color = match obj.get("color") {
            None => None,
            Some(v) => Some(parse_rgba(v, &format!("points[{i}].color"))?),
        };
        if style.is_some() == color.is_some() {
            return Err(ToolFailure::params(format!(
                "points[{i}] must carry exactly one of style / color"
            )));
        }
        seeds.push(crate::fill::FillSeed {
            x: coord("x")?,
            y: coord("y")?,
            style,
            color,
        });
    }
    let line_bytes = std::fs::read(&line_path).map_err(|e| {
        ToolFailure::domain(
            "fill_refused",
            format!("cannot read line image {line_path}: {e}"),
        )
    })?;
    let line = crate::pngcodec::decode_png_rgba(&line_bytes).map_err(|e| {
        ToolFailure::domain(
            "fill_refused",
            format!("cannot decode line image {line_path}: {e}"),
        )
    })?;
    let base = match opt_str(&map, "base") {
        None => None,
        Some(base_path) => {
            let bytes = std::fs::read(&base_path).map_err(|e| {
                ToolFailure::domain(
                    "fill_refused",
                    format!("cannot read base image {base_path}: {e}"),
                )
            })?;
            let decoded = crate::pngcodec::decode_png_rgba(&bytes).map_err(|e| {
                ToolFailure::domain(
                    "fill_refused",
                    format!("cannot decode base image {base_path}: {e}"),
                )
            })?;
            if decoded.width != line.width || decoded.height != line.height {
                return Err(ToolFailure::domain(
                    "fill_refused",
                    format!(
                        "base image {base_path} is {}x{} but the line image is {}x{}",
                        decoded.width, decoded.height, line.width, line.height
                    ),
                ));
            }
            Some(decoded)
        }
    };
    let (canvas, outcomes) = crate::fill::fill_image(
        line.width,
        line.height,
        &line.rgba,
        base.as_ref().map(|b| b.rgba.as_slice()),
        &seeds,
        &palette,
        barrier,
    );
    let png = crate::pngcodec::encode_png_rgba(line.width, line.height, &canvas);
    std::fs::write(&out_path, &png).map_err(|e| {
        ToolFailure::domain(
            "fill_refused",
            format!("cannot write output {out_path}: {e}"),
        )
    })?;
    use sha2::Digest;
    let out_sha256 = format!("{:x}", sha2::Sha256::digest(&png));
    let fills: Vec<Value> = outcomes
        .iter()
        .map(|o| {
            json!({
                "seed": {"x": o.seed.0, "y": o.seed.1},
                "style": o.style,
                "color": o.color.map(|c| json!(c)),
                "status": o.status.as_str(),
                "filled_px": o.filled_px,
                "bbox": o.bbox.map(|b| json!({"x": b.x, "y": b.y, "width": b.width, "height": b.height})),
                "gap_points": o.gap_points.iter().map(|&(x, y)| json!([x, y])).collect::<Vec<_>>(),
                "gap_points_truncated": o.gap_points_truncated,
                "escape_points": o.escape_points.iter().map(|&(x, y)| json!([x, y])).collect::<Vec<_>>(),
                "escape_point_count": o.escape_point_count,
                "escape_points_truncated": o.escape_points_truncated,
            })
        })
        .collect();
    let count =
        |status: crate::fill::SeedStatus| outcomes.iter().filter(|o| o.status == status).count();
    Ok(json!({
        "out": out_path,
        "out_sha256": out_sha256,
        "width": line.width,
        "height": line.height,
        "barrier_max_luminance": barrier,
        "fills": fills,
        "filled_count": count(crate::fill::SeedStatus::Filled),
        "unclosed_count": count(crate::fill::SeedStatus::Unclosed),
        "unresolved_count": count(crate::fill::SeedStatus::UnresolvedStyle),
    }))
}

fn clip_verify_freeze(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let paths = req_paths(&map)?;
    let claim = opt_str(&map, "claim");
    Ok(crate::clipverify::run_freeze(&paths, claim.as_deref()))
}

fn clip_verify_bind(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let paths = req_paths(&map)?;
    Ok(crate::clipverify::run_bind(&paths))
}

fn clip_verify_corpus(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let paths = req_paths(&map)?;
    let claim = opt_str(&map, "claim");
    Ok(crate::clipverify::run_corpus(&paths, claim.as_deref()))
}

fn clip_verify_faceparams(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let paths = req_paths(&map)?;
    Ok(crate::clipverify::run_faceparams(&paths))
}

fn verdict_pack_build(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let title = req_str(&map, "title")?;
    let should = req_str(&map, "should")?;
    let stakes = req_str(&map, "stakes")?;
    let out_dir = req_str(&map, "out_dir")?;
    let Some(item_values) = map.get("items").and_then(Value::as_array) else {
        return Err(ToolFailure::params("missing or non-array argument: items"));
    };
    let mut items = Vec::with_capacity(item_values.len());
    for (i, item) in item_values.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            return Err(ToolFailure::params(format!("items[{i}] must be an object")));
        };
        for key in obj.keys() {
            if ![
                "name",
                "frame",
                "frame_class",
                "basis",
                "verdict",
                "verify",
                "fail_frame",
                "crop",
            ]
            .contains(&key.as_str())
            {
                return Err(ToolFailure::params(format!(
                    "items[{i}]: unknown key: {key}"
                )));
            }
        }
        let get = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
        let verify = match obj.get("verify") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let Some(vo) = v.as_object() else {
                    return Err(ToolFailure::params(format!(
                        "items[{i}].verify must be an object"
                    )));
                };
                for key in vo.keys() {
                    if !["kind", "paths", "claim"].contains(&key.as_str()) {
                        return Err(ToolFailure::params(format!(
                            "items[{i}].verify: unknown key: {key}"
                        )));
                    }
                }
                let kind = vo
                    .get("kind")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ToolFailure::params(format!("items[{i}].verify.kind is required"))
                    })?
                    .to_string();
                let Some(path_values) = vo.get("paths").and_then(Value::as_array) else {
                    return Err(ToolFailure::params(format!(
                        "items[{i}].verify.paths must be an array"
                    )));
                };
                let mut paths = Vec::with_capacity(path_values.len());
                for p in path_values {
                    let Some(s) = p.as_str() else {
                        return Err(ToolFailure::params(format!(
                            "items[{i}].verify.paths must be strings"
                        )));
                    };
                    paths.push(s.to_string());
                }
                Some(crate::verdictpack::VerifySpec {
                    kind,
                    paths,
                    claim: vo.get("claim").and_then(Value::as_str).map(str::to_string),
                })
            }
        };
        let crop = match obj.get("crop") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let Some(co) = v.as_object() else {
                    return Err(ToolFailure::params(format!(
                        "items[{i}].crop must be an object"
                    )));
                };
                let num = |k: &str| -> R<u32> {
                    co.get(k)
                        .and_then(Value::as_u64)
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or_else(|| {
                            ToolFailure::params(format!(
                                "items[{i}].crop.{k} must be a non-negative integer"
                            ))
                        })
                };
                Some(crate::verdictpack::Crop {
                    x: num("x")?,
                    y: num("y")?,
                    w: num("w")?,
                    h: num("h")?,
                })
            }
        };
        items.push(crate::verdictpack::PackItem {
            name: get("name").unwrap_or_default(),
            frame: get("frame").unwrap_or_default(),
            frame_class: get("frame_class").unwrap_or_default(),
            basis: get("basis").unwrap_or_default(),
            verdict: get("verdict"),
            verify,
            fail_frame: get("fail_frame"),
            crop,
        });
    }
    let request = crate::verdictpack::PackRequest {
        title,
        should,
        stakes,
        out_dir,
        items,
    };
    crate::verdictpack::build_pack(&request).map_err(|e| ToolFailure::domain("pack_refused", e.0))
}

// ---------- group 16: 2D scene checks (OpenToonz §2.13) ----------

// Read tools: deterministic validators over 2D artefacts on
// the server host — a paint document's layer renders (PNGs,
// the surface paint_fill consumes) and lumen-vector levels.
// Each returns a verdict plus the census behind it (§2.13:
// PASS/FAIL + census, fail-closed). The mechanisms live in
// crate::checks2d. An artefact that cannot be read or parsed
// is the `check_refused` domain failure — a check that
// cannot run never reports a pass.

/// An optional 0..=255 integer argument (the paint_fill
/// barrier parse, shared shape).
fn opt_u8_param(map: &Map<String, Value>, key: &str, default: u8) -> R<u8> {
    match map.get(key) {
        None => Ok(default),
        Some(v) => match v.as_u64() {
            Some(n) if n <= 255 => Ok(n as u8),
            _ => Err(ToolFailure::params(format!(
                "{key} must be an integer in 0..=255"
            ))),
        },
    }
}

/// Census point list as [[x, y], ...] (the §2.4 shape).
fn points_json(points: &[(u32, u32)]) -> Value {
    Value::Array(points.iter().map(|&(x, y)| json!([x, y])).collect())
}

/// A bounding box in the §2.4 census shape.
fn bbox_json(bbox: &checks2d::Bbox) -> Value {
    json!({
        "x": bbox.x,
        "y": bbox.y,
        "width": bbox.width,
        "height": bbox.height,
    })
}

/// One surveyed region in the §2.4 census shape.
fn region_json(region: &checks2d::RegionSurvey) -> Value {
    json!({
        "size_px": region.size_px,
        "bbox": bbox_json(&region.bbox),
        "escape_points": points_json(&region.escape_points),
        "escape_point_count": region.escape_point_count,
        "escape_points_truncated": region.escape_points_truncated,
        "gap_points": points_json(&region.gap_points),
        "gap_points_truncated": region.gap_points_truncated,
    })
}

fn paint_check_gaps(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let line_path = req_str(&map, "line")?;
    let barrier = opt_u8_param(&map, "barrier_max_luminance", 128)?;
    let png =
        checks2d::load_png_rgba(&line_path).map_err(|e| ToolFailure::domain("check_refused", e))?;
    let (width, height) = (png.width, png.height);
    if let Some(points) = map.get("points") {
        // Points mode: census each point's region exactly
        // as paint_fill would survey it.
        let Some(points) = points.as_array() else {
            return Err(ToolFailure::params(
                "points must be a non-empty array of {x, y}",
            ));
        };
        if points.is_empty() {
            return Err(ToolFailure::params(
                "points must be a non-empty array of {x, y}",
            ));
        }
        let mut entries: Vec<Value> = Vec::with_capacity(points.len());
        let mut unclosed_count = 0u64;
        for point in points {
            let Some(obj) = point.as_object() else {
                return Err(ToolFailure::params("each point must be an object {x, y}"));
            };
            for key in obj.keys() {
                if key != "x" && key != "y" {
                    return Err(ToolFailure::params(format!(
                        "unknown point argument: {key}"
                    )));
                }
            }
            let (Some(x), Some(y)) = (
                obj.get("x").and_then(Value::as_u64),
                obj.get("y").and_then(Value::as_u64),
            ) else {
                return Err(ToolFailure::params(
                    "each point needs integer x and y in 0..=4294967295",
                ));
            };
            let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
                return Err(ToolFailure::params(
                    "each point needs integer x and y in 0..=4294967295",
                ));
            };
            let check = checks2d::check_seed(width, height, &png.rgba, barrier, (x, y));
            if check.status != "enclosed" {
                unclosed_count += 1;
            }
            let entry = match &check.region {
                Some(region) => {
                    let mut entry = region_json(region);
                    entry["seed"] = json!([x, y]);
                    entry["status"] = json!(check.status);
                    entry
                }
                None => json!({
                    "seed": [x, y],
                    "status": check.status,
                    "size_px": 0,
                    "bbox": Value::Null,
                    "escape_points": [],
                    "escape_point_count": 0,
                    "escape_points_truncated": false,
                    "gap_points": [],
                    "gap_points_truncated": false,
                }),
            };
            entries.push(entry);
        }
        return Ok(json!({
            "line": line_path,
            "width": width,
            "height": height,
            "barrier_max_luminance": barrier,
            "mode": "points",
            "verdict": if unclosed_count == 0 { "pass" } else { "fail" },
            "point_count": entries.len(),
            "unclosed_count": unclosed_count,
            "points": entries,
        }));
    }
    // Survey mode: census every region of the line image.
    // The verdict fails when a region that reaches the edge
    // carries gap points — it leaked through the line —
    // while a merely open exterior does not fail on its own.
    let regions = checks2d::survey_regions(width, height, &png.rgba, barrier);
    let mut unclosed_count = 0u64;
    let mut pinched_unclosed_count = 0u64;
    let mut entries: Vec<Value> = Vec::with_capacity(regions.len());
    for (index, region) in regions.iter().enumerate() {
        if region.touches_edge {
            unclosed_count += 1;
            if !region.gap_points.is_empty() {
                pinched_unclosed_count += 1;
            }
        }
        let mut entry = region_json(region);
        entry["region"] = json!(index);
        entry["touches_edge"] = json!(region.touches_edge);
        entries.push(entry);
    }
    Ok(json!({
        "line": line_path,
        "width": width,
        "height": height,
        "barrier_max_luminance": barrier,
        "mode": "survey",
        "verdict": if pinched_unclosed_count == 0 { "pass" } else { "fail" },
        "region_count": regions.len(),
        "unclosed_count": unclosed_count,
        "pinched_unclosed_count": pinched_unclosed_count,
        "regions": entries,
    }))
}

fn paint_check_unpainted(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let line_path = req_str(&map, "line")?;
    let paint_path = req_str(&map, "paint")?;
    let barrier = opt_u8_param(&map, "barrier_max_luminance", 128)?;
    let min_alpha = opt_u8_param(&map, "min_alpha", 1)?;
    let line =
        checks2d::load_png_rgba(&line_path).map_err(|e| ToolFailure::domain("check_refused", e))?;
    let paint = checks2d::load_png_rgba(&paint_path)
        .map_err(|e| ToolFailure::domain("check_refused", e))?;
    if line.width != paint.width || line.height != paint.height {
        return Err(ToolFailure::domain(
            "check_refused",
            format!(
                "line is {}x{} but paint is {}x{}: dimensions must agree",
                line.width, line.height, paint.width, paint.height
            ),
        ));
    }
    let census = checks2d::census_unpainted(
        line.width,
        line.height,
        &line.rgba,
        &paint.rgba,
        barrier,
        min_alpha,
    );
    let unpainted_px: u64 = census.regions.iter().map(|r| r.unpainted_px).sum();
    let entries: Vec<Value> = census
        .regions
        .iter()
        .map(|region| {
            json!({
                "region": region.region,
                "size_px": region.size_px,
                "bbox": bbox_json(&region.bbox),
                "unpainted_px": region.unpainted_px,
                "points": points_json(&region.points),
                "points_truncated": region.points_truncated,
            })
        })
        .collect();
    Ok(json!({
        "line": line_path,
        "paint": paint_path,
        "width": line.width,
        "height": line.height,
        "barrier_max_luminance": barrier,
        "min_alpha": min_alpha,
        "verdict": if census.regions.is_empty() { "pass" } else { "fail" },
        "enclosed_region_count": census.enclosed_regions,
        "unpainted_region_count": census.regions.len(),
        "unpainted_px": unpainted_px,
        "regions": entries,
    }))
}

fn paint_check_alpha(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let image_path = req_str(&map, "image")?;
    let png = checks2d::load_png_rgba(&image_path)
        .map_err(|e| ToolFailure::domain("check_refused", e))?;
    let census = checks2d::census_alpha(png.width, png.height, &png.rgba);
    let stray = census.partial_alpha_count + census.dirty_transparent_count;
    Ok(json!({
        "image": image_path,
        "width": png.width,
        "height": png.height,
        "verdict": if stray == 0 { "pass" } else { "fail" },
        "partial_alpha_count": census.partial_alpha_count,
        "partial_alpha_points": points_json(&census.partial_alpha_points),
        "partial_alpha_truncated": census.partial_alpha_truncated,
        "dirty_transparent_count": census.dirty_transparent_count,
        "dirty_transparent_points": points_json(&census.dirty_transparent_points),
        "dirty_transparent_truncated": census.dirty_transparent_truncated,
    }))
}

fn vector_check_styles(_store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let level_path = req_str(&map, "level")?;
    let text = std::fs::read_to_string(&level_path).map_err(|e| {
        ToolFailure::domain("check_refused", format!("cannot read {level_path}: {e}"))
    })?;
    let census = checks2d::census_vector_styles(&text)
        .map_err(|e| ToolFailure::domain("check_refused", e))?;
    let fail = !census.duplicate_ids.is_empty() || !census.unresolved.is_empty();
    Ok(json!({
        "level": level_path,
        "format": checks2d::VECTOR_LEVEL_FORMAT,
        "name": census.name,
        "verdict": if fail { "fail" } else { "pass" },
        "styles_defined": census.defined_ids.len(),
        "duplicate_style_ids": census
            .duplicate_ids
            .iter()
            .map(|(id, count)| json!({"id": id, "definitions": count}))
            .collect::<Vec<Value>>(),
        "strokes": census.stroke_count,
        "reference_counts": census
            .reference_counts
            .iter()
            .map(|(id, count)| json!({"style": id, "references": count}))
            .collect::<Vec<Value>>(),
        "unresolved": census
            .unresolved
            .iter()
            .map(|(stroke, style)| json!({"stroke": stroke, "style": style}))
            .collect::<Vec<Value>>(),
        "unresolved_count": census.unresolved.len(),
    }))
}

// ---------- group 17: VN / investigation authoring (AGW P3-2) ----------
// Pure tools: no store state, no decide() gate. Malformed or
// self-contradictory input is a `vn_refused` domain failure;
// defects in well-formed data ride back as a fail verdict.

fn vn_wrap(r: Result<Value, String>) -> R<Value> {
    r.map_err(|e| ToolFailure::domain("vn_refused", e))
}

fn vn_chapter_summary(_store: &mut Store, args: &Value) -> R<Value> {
    vn_wrap(vn::chapter_summary(args))
}

fn vn_episode_entry(_store: &mut Store, args: &Value) -> R<Value> {
    vn_wrap(vn::episode_entry(args))
}

fn vn_branch_flowchart(_store: &mut Store, args: &Value) -> R<Value> {
    vn_wrap(vn::branch_flowchart(args))
}

fn vn_case_mode(_store: &mut Store, args: &Value) -> R<Value> {
    vn_wrap(vn::case_mode(args))
}

fn vn_evidence_present(_store: &mut Store, args: &Value) -> R<Value> {
    vn_wrap(vn::evidence_present(args))
}

fn vn_deduction_assemble(_store: &mut Store, args: &Value) -> R<Value> {
    vn_wrap(vn::deduction_assemble(args))
}

fn vn_relationship_define(_store: &mut Store, args: &Value) -> R<Value> {
    vn_wrap(vn::relationship_define(args))
}

fn vn_key_phrase_use(_store: &mut Store, args: &Value) -> R<Value> {
    vn_wrap(vn::key_phrase_use(args))
}

// ---------- group 21: localization ----------
// Server-held localization workspaces (see `loc.rs` for the
// domain machinery and the workspace document shape). Writes
// persist the workspace document atomically through the store;
// jobs ride the Tasks store (`tasks.rs`), created BEFORE the
// work runs, and degrade in-band: the ordinary result carries
// the job id and loc_job_status / loc_job_result read the same
// store. Domain refusals use the standing codes:
// loc_workspace_not_found, loc_engine_unconfigured,
// loc_engine_config_refused, loc_pack_incomplete, ...

fn loc_load(store: &Store, map: &Map<String, Value>) -> R<(String, Value)> {
    let id = req_id(map, "workspace")?;
    let ws = store.load_loc_workspace(&id)?;
    Ok((id, ws))
}

fn loc_save(store: &Store, ws: &Value) -> R<()> {
    store.save_loc_workspace(ws)?;
    Ok(())
}

/// The configured engines, parsed fresh per call so a config
/// edit lands without a restart. An absent file is an empty
/// config (every engine unconfigured); a malformed or fenced
/// config is a refusal at load (design §1.4).
fn loc_engines(store: &Store) -> R<crate::loc::EngineConfig> {
    match store.load_loc_engines_text()? {
        Some(text) => crate::loc::parse_engines(&text)
            .map_err(|e| ToolFailure::domain("loc_engine_config_refused", e)),
        None => Ok(crate::loc::EngineConfig::default()),
    }
}

fn loc_engine_named<'a>(
    config: &'a crate::loc::EngineConfig,
    name: &str,
) -> R<&'a crate::loc::Engine> {
    config.by_name(name).ok_or_else(|| {
        ToolFailure::domain(
            "loc_engine_unconfigured",
            format!("no local engine configured under the name '{name}'"),
        )
    })
}

fn loc_engine_kind<'a>(
    config: &'a crate::loc::EngineConfig,
    kind: &str,
) -> R<&'a crate::loc::Engine> {
    config.by_kind(kind).ok_or_else(|| {
        ToolFailure::domain(
            "loc_engine_unconfigured",
            format!("no local engine configured for kind '{kind}'"),
        )
    })
}

fn loc_open(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let build_root = req_str(&map, "build_root")?;
    let root = std::path::Path::new(&build_root);
    if !root.is_dir() {
        return Err(ToolFailure::domain(
            "loc_build_root_missing",
            format!("build root is not a directory: {build_root}"),
        ));
    }
    let id = match opt_str(&map, "workspace") {
        Some(w) => {
            if !is_valid_id(&w) {
                return Err(ToolFailure::params(
                    "workspace must be a lowercase slug (a-z, 0-9, '_' or '-')",
                ));
            }
            w
        }
        None => {
            let base = root
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "workspace".to_string());
            let slug = slugify(&base);
            if slug.is_empty() || !is_valid_id(&slug) {
                "workspace".to_string()
            } else {
                slug
            }
        }
    };
    let fingerprint = crate::loc::fingerprint(root);
    if let Ok(mut ws) = store.load_loc_workspace(&id) {
        // Reopening refreshes the root + fingerprint and keeps
        // every ledger the workspace already holds.
        ws["build_root"] = json!(build_root);
        ws["fingerprint"] = fingerprint.clone();
        loc_save(store, &ws)?;
        return Ok(json!({
            "workspace": id,
            "created": false,
            "build_root": build_root,
            "fingerprint": fingerprint,
        }));
    }
    let ws = crate::loc::blank_workspace(&id, &build_root, &fingerprint);
    loc_save(store, &ws)?;
    Ok(json!({
        "workspace": id,
        "created": true,
        "build_root": build_root,
        "fingerprint": fingerprint,
    }))
}

// ---------- group 21: fathom cue spool intake (the join) ----------

fn loc_intake_scan(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let spool_dir = match opt_str(&map, "spool_dir") {
        Some(dir) => std::path::PathBuf::from(dir),
        None => store.root().join("translation-cues"),
    };
    let work_dir = match opt_str(&map, "work_dir") {
        Some(dir) => std::path::PathBuf::from(dir),
        None => store.root().join("translation-work"),
    };
    let report = crate::localization_intake::scan(&spool_dir, &work_dir);
    // Tasks seeding (the JOIN): ingestion creates one
    // census-pending Task per work item in the persisted Tasks
    // store, findable via loc_job_status. The ensure helper is
    // idempotent — re-ingestion never duplicates the Task.
    let mut slugs: Vec<String> = Vec::new();
    for key in ["ingested", "already_present"] {
        if let Some(list) = report[key].as_array() {
            slugs.extend(list.iter().filter_map(|v| v.as_str().map(str::to_string)));
        }
    }
    for slug in &slugs {
        loc_seed_work_item_task(store, &work_dir, slug, "loc_intake_scan")?;
    }
    Ok(report)
}

/// Ensure the work item at `slug` in the shared translation-work
/// store carries exactly one census-pending Task in the
/// persisted Tasks store, stamping the task id into the work
/// item. Returns the task id in force.
fn loc_seed_work_item_task(
    store: &mut Store,
    work_dir: &std::path::Path,
    slug: &str,
    tool: &str,
) -> R<String> {
    let item = crate::localization_intake::read_work_item(work_dir, slug);
    if let Some(existing) = item
        .as_ref()
        .and_then(|i| i["task_id"].as_str().map(str::to_string))
    {
        let tasks = store.load_task_store()?;
        if tasks.get(&existing).is_some() {
            return Ok(existing);
        }
    }
    let mut tasks = store.load_task_store()?;
    let task_id = tasks.create(tool);
    tasks
        .set_stage(&task_id, "census-pending")
        .map_err(|e| ToolFailure::domain("loc_task_failed", e))?;
    store.save_task_store(&tasks)?;
    if let Some(mut item) = item {
        item["task_id"] = json!(task_id);
        crate::localization_intake::write_work_item(work_dir, &item)
            .map_err(|e| ToolFailure::domain("loc_task_failed", e))?;
    }
    Ok(task_id)
}

/// The workspace-shaped cue view of a shared-store work item
/// (used when a direct cue re-delivers a scan-ingested item, or
/// vice versa). The engine string derives from the cue's engine
/// name/variant pair (name alone when the variant repeats it).
fn loc_cue_view_from_work_item(item: &Value, task_id: &str) -> Value {
    let seeded = &item["seeded"];
    let (programme, placed_path, engine) = if let Some(programme) = seeded["programme"].as_str() {
        (
            programme.to_string(),
            seeded["placed_path"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            seeded["engine"].as_str().unwrap_or_default().to_string(),
        )
    } else {
        let name = seeded["engine"]["name"].as_str().unwrap_or_default();
        let variant = seeded["engine"]["variant"].as_str().unwrap_or(name);
        let engine = if variant == name {
            name.to_string()
        } else {
            format!("{name}/{variant}")
        };
        (
            seeded["manifest"]["path"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            seeded["game_dir"].as_str().unwrap_or_default().to_string(),
            engine,
        )
    };
    json!({
        "id": task_id,
        "job_id": task_id,
        "programme": programme,
        "line": item["manifest_line"],
        "slug": item["slug"],
        "placed_path": placed_path,
        "census": seeded["census"],
        "engine": engine,
        "s3_status": seeded["s3_status"],
        "stage": "census-pending",
        "status": "census-pending",
    })
}

fn loc_intake_cue(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut ws) = loc_load(store, &map)?;
    let programme = req_str(&map, "programme")?;
    let line = map
        .get("line")
        .and_then(Value::as_u64)
        .ok_or_else(|| ToolFailure::params("missing or non-integer argument: line"))?;
    // Idempotency (design §2.4): the work item is keyed by
    // (programme, line); a replay returns the existing item
    // unchanged — same id, same state.
    if let Some(existing) = ws["cues"].as_array().and_then(|cues| {
        cues.iter()
            .find(|c| {
                c["programme"].as_str() == Some(programme.as_str())
                    && c["line"].as_u64() == Some(line)
            })
            .cloned()
    }) {
        return Ok(json!({
            "workspace": id,
            "created": false,
            "cue": existing,
        }));
    }
    let slug = req_str(&map, "slug")?;
    let placed_path = req_str(&map, "placed_path")?;
    let census = req_obj(&map, "census")?;
    let engine = req_str(&map, "engine")?;
    let s3_status = req_str(&map, "s3_status")?;
    // Cross-shape idempotency (the JOIN): the shared
    // translation-work store is keyed by manifest line, and
    // both entry shapes produce the same ardor-translation-work/1
    // durable form. An item already materialized for this line
    // and slug — by loc_intake_scan, or by a direct cue in
    // another workspace — IS this cue's work item: return it
    // unchanged, register the workspace view of it, and never
    // duplicate its Task.
    let work_dir = store.root().join("translation-work");
    if let Some((found_slug, item)) =
        crate::localization_intake::find_work_item_by_line(&work_dir, line)
        && found_slug == slug
    {
        let task_id = loc_seed_work_item_task(store, &work_dir, &slug, "loc_intake_cue")?;
        let cue = loc_cue_view_from_work_item(&item, &task_id);
        let registered = ws["cues"].as_array().is_some_and(|cues| {
            cues.iter()
                .any(|c| c["id"].as_str() == Some(task_id.as_str()))
        });
        if !registered {
            crate::loc::array_mut(&mut ws, "cues").push(cue.clone());
            loc_save(store, &ws)?;
        }
        return Ok(json!({
            "workspace": id,
            "created": false,
            "cue": cue,
        }));
    }
    // The cue is backed by the Tasks store: the handle is
    // created in `working` with the census-pending stage
    // recorded. It NEVER auto-starts census, translation, or
    // any job — it is a work item, not a trigger.
    let mut tasks = store.load_task_store()?;
    let task_id = tasks.create("loc_intake_cue");
    tasks
        .set_stage(&task_id, "census-pending")
        .map_err(|e| ToolFailure::domain("loc_task_failed", e))?;
    store.save_task_store(&tasks)?;
    let cue = json!({
        "id": task_id,
        "job_id": task_id,
        "programme": programme,
        "line": line,
        "slug": slug,
        "placed_path": placed_path,
        "census": census,
        "engine": engine,
        "s3_status": s3_status,
        "stage": "census-pending",
        "status": "census-pending",
    });
    crate::loc::array_mut(&mut ws, "cues").push(cue.clone());
    loc_save(store, &ws)?;
    // The shared durable form (the JOIN): the direct cue also
    // materializes its ardor-translation-work/1 work item in the
    // translation-work store, stamped with the backing Task id,
    // so loc_intake_scan sees the same item (already_present)
    // and a re-delivery in any workspace resolves to it.
    // (Fields are read back from the built cue: the payload
    // values moved into it above.)
    let item = crate::localization_intake::direct_work_item(
        cue["programme"].as_str().unwrap_or_default(),
        line,
        cue["slug"].as_str().unwrap_or_default(),
        cue["placed_path"].as_str().unwrap_or_default(),
        &cue["census"],
        cue["engine"].as_str().unwrap_or_default(),
        cue["s3_status"].as_str().unwrap_or_default(),
        &task_id,
    );
    crate::localization_intake::write_work_item(&work_dir, &item)
        .map_err(|e| ToolFailure::domain("loc_task_failed", e))?;
    Ok(json!({
        "workspace": id,
        "created": true,
        "cue": cue,
    }))
}

fn loc_census(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut ws) = loc_load(store, &map)?;
    let mut root = opt_str(&map, "root")
        .or_else(|| ws["build_root"].as_str().map(str::to_string))
        .unwrap_or_default();
    let cue_id = opt_str(&map, "cue_id");
    if let Some(cue_id) = &cue_id {
        let placed = ws["cues"].as_array().and_then(|cues| {
            cues.iter()
                .find(|c| c["id"].as_str() == Some(cue_id.as_str()))
                .and_then(|c| c["placed_path"].as_str().map(str::to_string))
        });
        match placed {
            Some(p) => root = p,
            None => {
                return Err(ToolFailure::domain(
                    "loc_cue_not_found",
                    format!("no cue {cue_id} in workspace {id}"),
                ));
            }
        }
    }
    let census = crate::loc::census(std::path::Path::new(&root))
        .map_err(|e| ToolFailure::domain("loc_census_failed", e))?;
    ws["census"] = census.clone();
    // Running the census against a cue's placed path advances
    // the cue's stage (design §2.4), in the workspace and on
    // the backing task handle.
    if let Some(cue_id) = &cue_id {
        if let Some(cue) = crate::loc::array_mut(&mut ws, "cues")
            .iter_mut()
            .find(|c| c["id"].as_str() == Some(cue_id.as_str()))
        {
            cue["stage"] = json!("censused");
            cue["status"] = json!("censused");
        }
        let mut tasks = store.load_task_store()?;
        if tasks.get(cue_id).is_some() {
            tasks
                .set_stage(cue_id, "censused")
                .map_err(|e| ToolFailure::domain("loc_task_failed", e))?;
            store.save_task_store(&tasks)?;
        }
    }
    loc_save(store, &ws)?;
    Ok(json!({
        "workspace": id,
        "cue_id": cue_id,
        "census": census,
    }))
}

fn loc_inventory_totals(inventory: &[Value]) -> Value {
    let mut by_carrier = std::collections::BTreeMap::new();
    let mut by_scope = std::collections::BTreeMap::new();
    let mut by_status = std::collections::BTreeMap::new();
    for entry in inventory {
        for (key, slot) in [
            ("carrier", &mut by_carrier),
            ("scope", &mut by_scope),
            ("status", &mut by_status),
        ] {
            if let Some(v) = entry.get(key).and_then(Value::as_str) {
                *slot.entry(v.to_string()).or_insert(0u64) += 1;
            }
        }
    }
    json!({
        "total": inventory.len(),
        "by_carrier": by_carrier,
        "by_scope": by_scope,
        "by_status": by_status,
    })
}

fn loc_inventory_import(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut ws) = loc_load(store, &map)?;
    let Some(entries) = map.get("entries").and_then(Value::as_array) else {
        return Err(ToolFailure::params(
            "missing or non-array argument: entries",
        ));
    };
    // Validate the whole workbook before anything lands: one
    // misshapen entry refuses the import whole.
    for (i, entry) in entries.iter().enumerate() {
        let entry_id = entry.get("id").and_then(Value::as_str).unwrap_or("");
        if !is_valid_id(entry_id) {
            return Err(ToolFailure::params(format!(
                "entries[{i}] requires an 'id' that is a lowercase slug"
            )));
        }
        for field in ["source", "carrier", "scope"] {
            if entry
                .get(field)
                .and_then(Value::as_str)
                .is_none_or(|s| s.is_empty())
            {
                return Err(ToolFailure::params(format!(
                    "entries[{i}] requires a non-empty '{field}'"
                )));
            }
        }
    }
    let inventory = crate::loc::array_mut(&mut ws, "inventory");
    let mut imported = 0u64;
    for entry in entries {
        let entry_id = entry["id"].as_str().expect("validated above");
        let record = json!({
            "id": entry_id,
            "source": entry["source"],
            "carrier": entry["carrier"],
            "scope": entry["scope"],
            "object_path": entry.get("object_path").cloned().unwrap_or_else(|| json!("")),
            "occurrences": entry.get("occurrences").cloned().unwrap_or_else(|| json!(1)),
        });
        match inventory
            .iter_mut()
            .find(|e| e["id"].as_str() == Some(entry_id))
        {
            // Re-import refreshes the source-side fields and
            // keeps the translation state the entry already has.
            Some(existing) => {
                let status = existing["status"].clone();
                let target = existing["target"].clone();
                *existing = record;
                existing["status"] = if status.is_null() {
                    json!("missing")
                } else {
                    status
                };
                if !target.is_null() {
                    existing["target"] = target;
                }
            }
            None => {
                let mut record = record;
                record["status"] = json!("missing");
                inventory.push(record);
            }
        }
        imported += 1;
    }
    let totals = loc_inventory_totals(crate::loc::array_mut(&mut ws, "inventory"));
    loc_save(store, &ws)?;
    Ok(json!({
        "workspace": id,
        "imported": imported,
        "totals": totals,
    }))
}

fn loc_inventory(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, ws) = loc_load(store, &map)?;
    let empty: Vec<Value> = Vec::new();
    let inventory = ws["inventory"].as_array().unwrap_or(&empty);
    let carrier = opt_str(&map, "carrier");
    let scope = opt_str(&map, "scope");
    let status = opt_str(&map, "status");
    let slice: Vec<Value> = inventory
        .iter()
        .filter(|e| {
            carrier
                .as_deref()
                .is_none_or(|c| e["carrier"].as_str() == Some(c))
        })
        .filter(|e| {
            scope
                .as_deref()
                .is_none_or(|s| e["scope"].as_str() == Some(s))
        })
        .filter(|e| {
            status
                .as_deref()
                .is_none_or(|s| e["status"].as_str() == Some(s))
        })
        .cloned()
        .collect();
    Ok(json!({
        "workspace": id,
        "totals": loc_inventory_totals(inventory),
        "slice_count": slice.len(),
        "entries": slice,
    }))
}

fn loc_glossary_set(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut ws) = loc_load(store, &map)?;
    let Some(entries) = map.get("entries").and_then(Value::as_array) else {
        return Err(ToolFailure::params(
            "missing or non-array argument: entries",
        ));
    };
    for (i, entry) in entries.iter().enumerate() {
        for field in ["source", "target"] {
            if entry
                .get(field)
                .and_then(Value::as_str)
                .is_none_or(|s| s.is_empty())
            {
                return Err(ToolFailure::params(format!(
                    "entries[{i}] requires a non-empty '{field}'"
                )));
            }
        }
    }
    let glossary = crate::loc::array_mut(&mut ws, "glossary");
    for entry in entries {
        let record = json!({
            "source": entry["source"],
            "target": entry["target"],
            "note": entry.get("note").cloned().unwrap_or_else(|| json!("")),
        });
        match glossary.iter_mut().find(|g| g["source"] == entry["source"]) {
            Some(existing) => *existing = record,
            None => glossary.push(record),
        }
    }
    let count = glossary.len();
    loc_save(store, &ws)?;
    Ok(json!({"workspace": id, "glossary_terms": count}))
}

fn loc_glossary_check(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, ws) = loc_load(store, &map)?;
    let empty: Vec<Value> = Vec::new();
    let glossary = ws["glossary"].as_array().unwrap_or(&empty);
    let inventory = ws["inventory"].as_array().unwrap_or(&empty);
    let mut violations: Vec<Value> = Vec::new();
    let mut checked = 0u64;
    for entry in inventory {
        let source = entry["source"].as_str().unwrap_or("");
        let Some(target) = entry["target"].as_str() else {
            continue;
        };
        checked += 1;
        for term in glossary {
            let term_source = term["source"].as_str().unwrap_or("");
            let term_target = term["target"].as_str().unwrap_or("");
            if !term_source.is_empty()
                && source.contains(term_source)
                && !target.contains(term_target)
            {
                violations.push(json!({
                    "entry": entry["id"],
                    "term": term_source,
                    "expected": term_target,
                    "target": target,
                }));
            }
        }
    }
    Ok(json!({
        "workspace": id,
        "glossary_terms": glossary.len(),
        "checked_entries": checked,
        "violations": violations,
        "verdict": if violations.is_empty() { "pass" } else { "fail" },
    }))
}

fn loc_translate_job(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_id, mut ws) = loc_load(store, &map)?;
    let engine_name = req_str(&map, "engine")?;
    let config = loc_engines(store)?;
    let engine = loc_engine_named(&config, &engine_name)?.clone();
    if engine.kind != "translate" {
        return Err(ToolFailure::domain(
            "loc_engine_kind_mismatch",
            format!(
                "engine '{engine_name}' is kind '{}', not 'translate'",
                engine.kind
            ),
        ));
    }
    let scope = opt_str(&map, "scope");
    let pending: Vec<(String, String)> = ws["inventory"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter(|e| e["status"].as_str() == Some("missing"))
                .filter(|e| {
                    scope
                        .as_deref()
                        .is_none_or(|s| e["scope"].as_str() == Some(s))
                })
                .map(|e| {
                    (
                        e["id"].as_str().unwrap_or("").to_string(),
                        e["source"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    // The handle exists BEFORE the work runs (design §2); the
    // work itself runs here on the blocking dispatch pool —
    // ardor's async fabric for tool calls.
    let mut tasks = store.load_task_store()?;
    let job_id = tasks.create("loc_translate_job");
    store.save_task_store(&tasks)?;
    let outcome = crate::loc::run_translate_engine(&engine, &pending);
    let mut tasks = store.load_task_store()?;
    match outcome {
        Ok(translated) => {
            let inventory = crate::loc::array_mut(&mut ws, "inventory");
            let mut done: Vec<String> = Vec::new();
            for (entry_id, target) in &translated {
                if let Some(entry) = inventory
                    .iter_mut()
                    .find(|e| e["id"].as_str() == Some(entry_id.as_str()))
                {
                    // Engine output lands as DRAFT only (§1.3):
                    // review is a human gate, never the engine's.
                    entry["target"] = json!(target);
                    entry["status"] = json!("draft");
                    done.push(entry_id.clone());
                }
            }
            let result = json!({
                "job_id": job_id,
                "engine": engine_name,
                "translated": done.len(),
                "entries": done,
                "status": "completed",
                "note": "engine output landed as DRAFT; review via loc_translation_set or loc_translations_import",
            });
            tasks
                .complete(&job_id, result.to_string())
                .map_err(|e| ToolFailure::domain("loc_task_failed", e))?;
            store.save_task_store(&tasks)?;
            crate::loc::array_mut(&mut ws, "jobs").push(json!({
                "job_id": job_id,
                "kind": "translate",
                "engine": engine_name,
                "status": "completed",
                "translated": result["translated"],
            }));
            loc_save(store, &ws)?;
            Ok(result)
        }
        Err(e) => {
            let _ = tasks.fail(&job_id, e.clone());
            store.save_task_store(&tasks)?;
            Err(ToolFailure::domain("loc_engine_failed", e))
        }
    }
}

/// One job's view, from the Tasks store first (handles created
/// by the task-augmented tools and the cue intake), then the
/// workspace's own job/cue records.
fn loc_find_job(store: &Store, map: &Map<String, Value>) -> R<(String, Value)> {
    let job_id = req_str(map, "job_id")?;
    let tasks = store.load_task_store()?;
    if let Some(task) = tasks.get(&job_id) {
        return Ok((job_id.clone(), task.status_view()));
    }
    if let Some(workspace) = opt_str(map, "workspace") {
        let ws = store.load_loc_workspace(&workspace)?;
        for key in ["jobs", "cues"] {
            if let Some(found) = ws[key].as_array().and_then(|items| {
                items
                    .iter()
                    .find(|j| {
                        j["job_id"].as_str() == Some(job_id.as_str())
                            || j["id"].as_str() == Some(job_id.as_str())
                    })
                    .cloned()
            }) {
                return Ok((job_id.clone(), found));
            }
        }
    }
    Err(ToolFailure::domain(
        "loc_job_not_found",
        format!("no job {job_id} in the task store"),
    ))
}

fn loc_job_status(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (job_id, view) = loc_find_job(store, &map)?;
    Ok(json!({
        "job_id": job_id,
        "status": view["status"],
        "stage": view["stage"],
        "terminal": view["terminal"],
        "view": view,
    }))
}

fn loc_job_result(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (job_id, view) = loc_find_job(store, &map)?;
    Ok(json!({
        "job_id": job_id,
        "status": view["status"],
        "result": view["result"],
        "error": view["error"],
    }))
}

fn loc_translation_set(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut ws) = loc_load(store, &map)?;
    let entry_id = req_str(&map, "id")?;
    let target = req_str(&map, "target")?;
    let reviewed = match map.get("reviewed") {
        None => false,
        Some(Value::Bool(b)) => *b,
        _ => return Err(ToolFailure::params("reviewed must be boolean")),
    };
    let inventory = crate::loc::array_mut(&mut ws, "inventory");
    let Some(entry) = inventory
        .iter_mut()
        .find(|e| e["id"].as_str() == Some(entry_id.as_str()))
    else {
        return Err(ToolFailure::domain(
            "loc_entry_not_found",
            format!("no inventory entry {entry_id} in workspace {id}"),
        ));
    };
    entry["target"] = json!(target);
    // Review marking lives here (design §1.3): this tool and
    // loc_translations_import are the only paths to REVIEWED.
    entry["status"] = json!(if reviewed { "reviewed" } else { "draft" });
    let out = entry.clone();
    loc_save(store, &ws)?;
    Ok(json!({"workspace": id, "entry": out}))
}

fn loc_translations_import(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut ws) = loc_load(store, &map)?;
    let Some(entries) = map.get("entries").and_then(Value::as_array) else {
        return Err(ToolFailure::params(
            "missing or non-array argument: entries",
        ));
    };
    for (i, entry) in entries.iter().enumerate() {
        for field in ["id", "target"] {
            if entry
                .get(field)
                .and_then(Value::as_str)
                .is_none_or(|s| s.is_empty())
            {
                return Err(ToolFailure::params(format!(
                    "entries[{i}] requires a non-empty '{field}'"
                )));
            }
        }
    }
    let inventory = crate::loc::array_mut(&mut ws, "inventory");
    let mut imported = 0u64;
    let mut rejected: Vec<String> = Vec::new();
    for entry in entries {
        let entry_id = entry["id"].as_str().expect("validated above");
        match inventory
            .iter_mut()
            .find(|e| e["id"].as_str() == Some(entry_id))
        {
            Some(existing) => {
                // A reviewed workbook import is a review path:
                // imported translations land REVIEWED (§1.3).
                existing["target"] = entry["target"].clone();
                existing["status"] = json!("reviewed");
                imported += 1;
            }
            None => rejected.push(entry_id.to_string()),
        }
    }
    loc_save(store, &ws)?;
    Ok(json!({
        "workspace": id,
        "imported": imported,
        "rejected": rejected,
    }))
}

fn loc_ocr_image(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut ws) = loc_load(store, &map)?;
    let image = req_str(&map, "image")?;
    let path = std::path::Path::new(&image);
    if !path.is_file() {
        return Err(ToolFailure::domain(
            "loc_image_not_found",
            format!("image is not a file: {image}"),
        ));
    }
    let config = loc_engines(store)?;
    let engine = match opt_str(&map, "engine") {
        Some(name) => loc_engine_named(&config, &name)?.clone(),
        None => loc_engine_kind(&config, "ocr")?.clone(),
    };
    let sha = crate::loc::sha256_file(path)
        .map_err(|e| ToolFailure::domain("loc_image_unreadable", e))?;
    let mut vars = std::collections::BTreeMap::new();
    vars.insert("file", image.clone());
    let text = crate::loc::run_engine(&engine, &vars, None)
        .map_err(|e| ToolFailure::domain("loc_engine_failed", e))?;
    let text = text.trim().to_string();
    // The image is ledgered by SHA-256 and the reading lands
    // UNVERIFIED (design §1.3 hallucination gate): the tooling
    // never feeds UNVERIFIED OCR into a translation job.
    let record = json!({
        "path": image,
        "sha256": sha,
        "status": "unverified",
        "engine": engine.name,
        "ocr_text": text,
    });
    let images = crate::loc::array_mut(&mut ws, "images");
    match images
        .iter_mut()
        .find(|i| i["sha256"].as_str() == Some(sha.as_str()))
    {
        Some(existing) => *existing = record.clone(),
        None => images.push(record.clone()),
    }
    loc_save(store, &ws)?;
    Ok(json!({
        "workspace": id,
        "image": record["path"],
        "sha256": record["sha256"],
        "status": "UNVERIFIED",
        "text": text,
        "ledgered": true,
    }))
}

fn loc_image_pipeline_job(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (_id, mut ws) = loc_load(store, &map)?;
    let dir = req_str(&map, "dir")?;
    let dir_path = std::path::Path::new(&dir);
    if !dir_path.is_dir() {
        return Err(ToolFailure::domain(
            "loc_dir_not_found",
            format!("pipeline dir is not a directory: {dir}"),
        ));
    }
    let config = loc_engines(store)?;
    let mut stage_engines: Vec<(String, crate::loc::Engine)> = Vec::new();
    for stage in crate::loc::PIPELINE_STAGES {
        if let Some(engine) = config.by_kind(stage) {
            stage_engines.push((stage.to_string(), engine.clone()));
        }
    }
    if stage_engines.is_empty() {
        return Err(ToolFailure::domain(
            "loc_engine_unconfigured",
            "no pipeline stage engines configured (detect/ocr/translate/inpaint/typeset)",
        ));
    }
    let mut images: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir_path) {
        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if path.is_file() && crate::loc::IMAGE_EXTS.contains(&ext.as_str()) {
                images.push(path);
            }
        }
    }
    images.sort();
    // Handle before work (design §2), as with translate jobs.
    let mut tasks = store.load_task_store()?;
    let job_id = tasks.create("loc_image_pipeline_job");
    store.save_task_store(&tasks)?;
    let mut ledger: Vec<Value> = Vec::new();
    let mut failure: Option<String> = None;
    for path in &images {
        let path_text = path.display().to_string();
        let sha = match crate::loc::sha256_file(path) {
            Ok(s) => s,
            Err(e) => {
                failure = Some(e);
                break;
            }
        };
        let mut vars = std::collections::BTreeMap::new();
        vars.insert("file", path_text.clone());
        vars.insert("dir", dir.clone());
        vars.insert("out", format!("{path_text}.pipeline"));
        let mut stages_run: Vec<String> = Vec::new();
        let mut ocr_text: Option<String> = None;
        let mut translated: Option<String> = None;
        for (stage, engine) in &stage_engines {
            if stage == "translate" {
                // Translation consumes the OCR text of THIS
                // image, named in the stage record — UNVERIFIED
                // OCR never enters silently (§1.3).
                let Some(text) = &ocr_text else { continue };
                vars.insert("text", text.clone());
            }
            match crate::loc::run_engine(engine, &vars, None) {
                Ok(out) => {
                    stages_run.push(stage.clone());
                    if stage == "ocr" {
                        ocr_text = Some(out.trim().to_string());
                    }
                    if stage == "translate" {
                        translated = Some(out.trim().to_string());
                    }
                }
                Err(e) => {
                    failure = Some(format!("stage {stage} on {path_text}: {e}"));
                    break;
                }
            }
        }
        if failure.is_some() {
            break;
        }
        ledger.push(json!({
            "path": path_text,
            "sha256": sha,
            "stages_run": stages_run,
            "ocr_text": ocr_text,
            "ocr_status": if ocr_text.is_some() { "unverified" } else { "not_run" },
            "translated_text": translated,
            "status": "needs_review",
        }));
    }
    let mut tasks = store.load_task_store()?;
    if let Some(e) = failure {
        let _ = tasks.fail(&job_id, e.clone());
        store.save_task_store(&tasks)?;
        return Err(ToolFailure::domain("loc_engine_failed", e));
    }
    for record in &ledger {
        let images_arr = crate::loc::array_mut(&mut ws, "images");
        match images_arr
            .iter_mut()
            .find(|i| i["sha256"] == record["sha256"])
        {
            Some(existing) => *existing = record.clone(),
            None => images_arr.push(record.clone()),
        }
    }
    let result = json!({
        "job_id": job_id,
        "processed": ledger.len(),
        "images": ledger,
        "status": "completed",
        "note": "every image stays needs_review until a human-facing review step clears it",
    });
    tasks
        .complete(&job_id, result.to_string())
        .map_err(|e| ToolFailure::domain("loc_task_failed", e))?;
    store.save_task_store(&tasks)?;
    crate::loc::array_mut(&mut ws, "jobs").push(json!({
        "job_id": job_id,
        "kind": "image_pipeline",
        "status": "completed",
        "processed": result["processed"],
    }));
    loc_save(store, &ws)?;
    Ok(result)
}

fn loc_artifact_register(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut ws) = loc_load(store, &map)?;
    let path_text = req_str(&map, "path")?;
    let kind = req_str(&map, "kind")?;
    let path = std::path::Path::new(&path_text);
    if !path.is_file() {
        return Err(ToolFailure::domain(
            "loc_artifact_not_found",
            format!("artifact is not a file: {path_text}"),
        ));
    }
    let sha = crate::loc::sha256_file(path)
        .map_err(|e| ToolFailure::domain("loc_artifact_unreadable", e))?;
    let record = json!({"path": path_text, "sha256": sha, "kind": kind});
    let artifacts = crate::loc::array_mut(&mut ws, "artifacts");
    match artifacts.iter_mut().find(|a| {
        a["sha256"].as_str() == Some(sha.as_str()) && a["kind"].as_str() == Some(kind.as_str())
    }) {
        Some(existing) => *existing = record.clone(),
        None => artifacts.push(record.clone()),
    }
    loc_save(store, &ws)?;
    Ok(json!({"workspace": id, "artifact": record}))
}

fn loc_pack_xunity(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, ws) = loc_load(store, &map)?;
    let out_dir = req_str(&map, "out_dir")?;
    let flag = |key: &str| -> R<bool> {
        match map.get(key) {
            None => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            _ => Err(ToolFailure::params(format!("{key} must be boolean"))),
        }
    };
    let manifest = crate::loc::pack_xunity(
        &ws,
        std::path::Path::new(&out_dir),
        flag("include_drafts")?,
        flag("allow_partial")?,
    )
    .map_err(|e| ToolFailure::domain("loc_pack_incomplete", e))?;
    Ok(json!({
        "workspace": id,
        "out_dir": out_dir,
        "manifest": manifest,
    }))
}

fn loc_coverage(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, ws) = loc_load(store, &map)?;
    let ratio = match map.get("overflow_ratio") {
        None => crate::loc::DEFAULT_OVERFLOW_RATIO,
        Some(v) => v
            .as_f64()
            .ok_or_else(|| ToolFailure::params("overflow_ratio must be a number"))?,
    };
    let mut out = crate::loc::coverage(&ws, ratio);
    out["workspace"] = json!(id);
    Ok(out)
}

// ---------- group 22: scene building (3D) ----------
// Server-held scene-3d/1 documents (ardor validates and
// builds the document; it does not render). Domain failures
// ride the stable codes scene_not_found, scene_invalid,
// scene_edit_refused, scene_scaffold_unknown,
// scene_engine_config_refused, scene_job_not_found,
// scene_task_failed, scene_engine_failed.

fn scene_load(store: &Store, map: &Map<String, Value>) -> R<(String, Value)> {
    let id = req_id(map, "scene")?;
    let doc = store.load_scene_doc(&id)?;
    Ok((id, doc))
}

fn scene_save(store: &Store, doc: &Value) -> R<()> {
    store.save_scene_doc(doc)?;
    Ok(())
}

fn scene_open(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let scaffold = opt_str(&map, "scaffold");
    let scene_id = match opt_str(&map, "scene") {
        Some(id) => {
            if !crate::model::is_valid_id(&id) {
                return Err(ToolFailure::params(format!(
                    "argument scene must be a lowercase slug: {id}"
                )));
            }
            id
        }
        None => match &scaffold {
            Some(name) => name.clone(),
            None => {
                return Err(ToolFailure::params(
                    "scene_build_open requires 'scene' or 'scaffold'",
                ));
            }
        },
    };
    // An explicit document or a scaffold always (re)authors
    // the scene; a bare open returns what is already held.
    if scaffold.is_none()
        && map.get("document").is_none()
        && let Ok(doc) = store.load_scene_doc(&scene_id)
    {
        return Ok(json!({
            "scene": scene_id,
            "handle": scene_id,
            "created": false,
            "valid": crate::scenebuild::validate(&doc).is_empty(),
            "summary": crate::scenebuild::summary(&doc),
        }));
    }
    let mut doc = if let Some(name) = &scaffold {
        let Some(template) = crate::scenebuild::scaffold_template(name) else {
            return Err(ToolFailure::domain(
                "scene_scaffold_unknown",
                format!(
                    "no scaffold named {name} (shipped: {})",
                    crate::scenebuild::SCAFFOLDS.join(", ")
                ),
            ));
        };
        let params = opt_obj(&map, "params").unwrap_or_else(|| json!({}));
        let Some(params_obj) = params.as_object() else {
            return Err(ToolFailure::params("params must be an object"));
        };
        let mut doc = crate::scenebuild::instantiate(&template, params_obj)
            .map_err(|e| ToolFailure::domain("scene_invalid", e))?;
        doc["id"] = json!(scene_id);
        if let Some(title) = opt_str(&map, "title") {
            doc["title"] = json!(title);
        }
        doc
    } else if let Some(document) = map.get("document") {
        let mut doc = document.clone();
        doc["id"] = json!(scene_id);
        doc
    } else {
        let title = opt_str(&map, "title").unwrap_or_else(|| scene_id.clone());
        crate::scenebuild::blank_scene(&scene_id, &title)
    };
    if doc.get("jobs").is_none() {
        doc["jobs"] = json!([]);
    }
    let findings = crate::scenebuild::validate(&doc);
    if !findings.is_empty() {
        return Err(ToolFailure::domain(
            "scene_invalid",
            format!(
                "scene document does not validate: {}",
                findings
                    .iter()
                    .filter_map(|f| f["message"].as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        ));
    }
    scene_save(store, &doc)?;
    Ok(json!({
        "scene": scene_id,
        "handle": scene_id,
        "created": true,
        "valid": true,
        "scaffold": scaffold,
        "summary": crate::scenebuild::summary(&doc),
        "document_sha256": crate::model::sha256_hex(&crate::model::canonical(&doc)),
    }))
}

fn scene_build_apply(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut doc) = scene_load(store, &map)?;
    let edit = req_obj(&map, "edit")?;
    let receipt = crate::scenebuild::apply_edit(&mut doc, &edit)
        .map_err(|e| ToolFailure::domain("scene_edit_refused", e))?;
    scene_save(store, &doc)?;
    Ok(json!({
        "scene": id,
        "edit": receipt,
        "summary": crate::scenebuild::summary(&doc),
    }))
}

fn scene_build_check(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let doc = if let Some(document) = map.get("document") {
        document.clone()
    } else {
        let (_id, doc) = scene_load(store, &map)?;
        doc
    };
    let findings = crate::scenebuild::validate(&doc);
    Ok(json!({
        "scene": doc.get("id").or_else(|| doc.get("scene_id")),
        "valid": findings.is_empty(),
        "findings": findings,
        "summary": crate::scenebuild::summary(&doc),
    }))
}

fn scene_cel_census(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let path = req_str(&map, "path")?;
    let doc = if let Some(document) = map.get("document") {
        Some(document.clone())
    } else if map.get("scene").is_some() {
        let (_id, doc) = scene_load(store, &map)?;
        Some(doc)
    } else {
        None
    };
    let background = match map.get("background") {
        None => None,
        Some(v) => {
            let a = v
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or_else(|| ToolFailure::params("background must be [r, g, b]".to_string()))?;
            let mut rgb = [0u8; 3];
            for (i, c) in a.iter().enumerate() {
                rgb[i] = c
                    .as_u64()
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or_else(|| {
                        ToolFailure::params(
                            "background components must be integers in [0, 255]".to_string(),
                        )
                    })?;
            }
            Some(rgb)
        }
    };
    let bytes = std::fs::read(&path).map_err(|e| {
        ToolFailure::domain(
            "scene_cel_census_refused",
            format!("cannot read {path}: {e}"),
        )
    })?;
    let mut out = crate::cel::census_png(&bytes, doc.as_ref(), background)
        .map_err(|e| ToolFailure::domain("scene_cel_census_refused", e))?;
    out["path"] = json!(path);
    Ok(out)
}

fn scene_render_config(store: &Store) -> R<crate::scenebuild::RenderConfig> {
    match store.load_scene_engines_text()? {
        None => Ok(crate::scenebuild::RenderConfig::default()),
        Some(text) => crate::scenebuild::parse_render_config(&text)
            .map_err(|e| ToolFailure::domain("scene_engine_config_refused", e)),
    }
}

fn scene_build_job(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (id, mut doc) = scene_load(store, &map)?;
    let steps: Vec<String> = match map.get("steps") {
        None => crate::scenebuild::JOB_STEPS
            .iter()
            .map(|s| s.to_string())
            .collect(),
        Some(Value::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                let Some(step) = item.as_str() else {
                    return Err(ToolFailure::params("steps must be strings"));
                };
                if !crate::scenebuild::JOB_STEPS.contains(&step) {
                    return Err(ToolFailure::params(format!(
                        "unknown scene build step: {step} (known: {})",
                        crate::scenebuild::JOB_STEPS.join(", ")
                    )));
                }
                out.push(step.to_string());
            }
            out
        }
        Some(_) => return Err(ToolFailure::params("steps must be an array")),
    };
    // Handle before work (inherited Tasks core): the handle
    // exists and is persisted before any step runs, and the
    // job id rides in the ordinary result (in-band
    // degradation for clients that did not negotiate Tasks).
    let mut tasks = store.load_task_store()?;
    let job_id = tasks.create("scene_build_job");
    tasks
        .set_stage(&job_id, "queued")
        .map_err(|e| ToolFailure::domain("scene_task_failed", e))?;
    store.save_task_store(&tasks)?;
    let mut step_results: Vec<Value> = Vec::new();
    let mut degraded = false;
    let mut failure: Option<String> = None;
    let mut export_path: Option<std::path::PathBuf> = None;
    let mut export_text: Option<String> = None;
    for step in &steps {
        match step.as_str() {
            "validate" => {
                let findings = crate::scenebuild::validate(&doc);
                if findings.is_empty() {
                    step_results.push(json!({"step": "validate", "status": "completed"}));
                } else {
                    step_results.push(json!({
                        "step": "validate", "status": "failed", "findings": findings,
                    }));
                    failure = Some("scene document does not validate".to_string());
                    break;
                }
            }
            "render_still" => {
                let config = scene_render_config(store)?;
                match config.command {
                    None => {
                        // Honest in-band degradation: no
                        // renderer is configured, so no frame
                        // exists and the step says so.
                        degraded = true;
                        step_results.push(json!({
                            "step": "render_still",
                            "status": "degraded",
                            "reason": "renderer_unconfigured",
                            "detail": "no still renderer configured in scene-engines.json; the torogao scene3d-still/env-still command is operator configuration, not a dependency",
                        }));
                    }
                    Some(command) => {
                        let export = store.scene_export_path(&id);
                        if let Some(parent) = export.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        // The renderer sees the runtime export:
                        // ardor bookkeeping (id/title/jobs) is
                        // stripped for runtime-shape documents,
                        // whose loader denies unknown fields.
                        let export_doc = crate::scenebuild::runtime_export(&doc);
                        let text = serde_json::to_string_pretty(&export_doc)
                            .expect("scene document serializes");
                        std::fs::write(&export, format!("{text}\n")).map_err(|e| {
                            ToolFailure::domain(
                                "scene_engine_failed",
                                format!("cannot export scene document: {e}"),
                            )
                        })?;
                        export_path = Some(export.clone());
                        export_text = Some(format!("{text}\n"));
                        let out_path = export.with_extension("still.txt");
                        match crate::scenebuild::run_render(
                            &command,
                            &id,
                            &export.display().to_string(),
                            &out_path.display().to_string(),
                        ) {
                            Ok(stdout) => step_results.push(json!({
                                "step": "render_still",
                                "status": "completed",
                                "output": stdout.trim(),
                                "out": out_path.display().to_string(),
                            })),
                            Err(e) => {
                                step_results.push(json!({
                                    "step": "render_still", "status": "failed", "error": e,
                                }));
                                failure = Some(e);
                                break;
                            }
                        }
                    }
                }
            }
            _ => unreachable!("steps validated above"),
        }
    }
    let mut tasks = store.load_task_store()?;
    let status = if failure.is_some() {
        "failed"
    } else {
        "completed"
    };
    // Schisma proving (tranche 2): prove the finished job in
    // situ, on the success path and the failure path alike.
    // Proving never masks the job's own outcome; ARDOR_PROVE=0
    // skips it entirely (no block) for overhead measurement.
    let proving = if std::env::var("ARDOR_PROVE").as_deref() == Ok("0") {
        None
    } else {
        let input = crate::prove::SceneBuildProveInput {
            doc: &doc,
            steps: &step_results,
            status,
            failure: failure.as_deref(),
            job_id: &job_id,
            export_path,
            export_text,
        };
        Some(crate::prove::prove_scene_build(
            &input,
            &store.proving_dir(),
        ))
    };
    let mut result = json!({
        "job_id": job_id,
        "scene": id,
        "steps": step_results,
        "status": status,
        "degraded": degraded,
    });
    if let Some(proving) = proving {
        result["proving"] = match proving {
            Ok(block) => block,
            Err(e) => json!({"error": e}),
        };
    }
    match &failure {
        None => tasks
            .complete(&job_id, result.to_string())
            .map_err(|e| ToolFailure::domain("scene_task_failed", e))?,
        Some(e) => tasks
            .fail(&job_id, e.clone())
            .map_err(|e2| ToolFailure::domain("scene_task_failed", e2))?,
    }
    store.save_task_store(&tasks)?;
    crate::loc::array_mut(&mut doc, "jobs").push(json!({
        "job_id": job_id,
        "kind": "scene_build",
        "status": status,
        "degraded": degraded,
    }));
    scene_save(store, &doc)?;
    Ok(result)
}

fn scene_find_job(store: &Store, map: &Map<String, Value>) -> R<(String, Value)> {
    let job_id = req_str(map, "job_id")?;
    let tasks = store.load_task_store()?;
    if let Some(task) = tasks.get(&job_id) {
        return Ok((job_id.clone(), task.status_view()));
    }
    Err(ToolFailure::domain(
        "scene_job_not_found",
        format!("no job {job_id} in the task store"),
    ))
}

fn scene_build_job_status(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (job_id, view) = scene_find_job(store, &map)?;
    Ok(json!({
        "job_id": job_id,
        "status": view["status"],
        "stage": view["stage"],
        "terminal": view["terminal"],
        "view": view,
    }))
}

fn scene_build_job_result(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let (job_id, view) = scene_find_job(store, &map)?;
    Ok(json!({
        "job_id": job_id,
        "status": view["status"],
        "result": view["result"],
        "error": view["error"],
    }))
}

// ---------- group 23: shot planning (anime production workflow) ----------
//
// The workflow spine as server-held production documents
// (crate::shotplan owns the law; these handlers own argument
// extraction and persistence). Refusals from the module are
// domain failures with the module's stable codes.

fn shotplan_create(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "production")?;
    let title = req_str(&map, "title")?;
    let fps = match map.get("fps") {
        Some(v) => v
            .as_u64()
            .ok_or_else(|| ToolFailure::params("fps must be a non-negative integer"))?,
        None => 24,
    };
    let identity = map
        .get("identity")
        .cloned()
        .ok_or_else(|| ToolFailure::params("missing array argument: identity"))?;
    let bpm = match map.get("bpm") {
        Some(v) => Some(
            v.as_f64()
                .ok_or_else(|| ToolFailure::params("bpm must be a number"))?,
        ),
        None => None,
    };
    let audio_duration_s = match map.get("audio_duration_s") {
        Some(v) => Some(
            v.as_f64()
                .ok_or_else(|| ToolFailure::params("audio_duration_s must be a number"))?,
        ),
        None => None,
    };
    if store.load_shotplan(&id).is_ok() {
        return Err(ToolFailure::domain(
            "shotplan_exists",
            format!("a shotplan production named {id} already exists"),
        ));
    }
    let doc = crate::shotplan::new_production(&id, &title, fps, &identity, bpm, audio_duration_s)
        .map_err(|e| ToolFailure::domain(e.code, e.message))?;
    store.save_shotplan(&doc)?;
    Ok(crate::shotplan::view(&doc))
}

fn shotplan_shots_set(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "production")?;
    let shots = map
        .get("shots")
        .cloned()
        .ok_or_else(|| ToolFailure::params("missing array argument: shots"))?;
    let mut doc = store.load_shotplan(&id)?;
    let mut summary = crate::shotplan::set_shots(&mut doc, &shots)
        .map_err(|e| ToolFailure::domain(e.code, e.message))?;
    store.save_shotplan(&doc)?;
    summary["production"] = json!(id);
    Ok(summary)
}

fn shotplan_step_advance(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "production")?;
    let step = map
        .get("step")
        .and_then(Value::as_u64)
        .ok_or_else(|| ToolFailure::params("missing or non-integer argument: step"))?;
    let artefact = opt_str(&map, "artefact_ref");
    let note = opt_str(&map, "gate_note");
    let decided_by = opt_str(&map, "decided_by");
    let mut doc = store.load_shotplan(&id)?;
    let mut out = crate::shotplan::advance(
        &mut doc,
        step,
        artefact.as_deref(),
        note.as_deref(),
        decided_by.as_deref(),
    )
    .map_err(|e| ToolFailure::domain(e.code, e.message))?;
    store.save_shotplan(&doc)?;
    out["production"] = json!(id);
    Ok(out)
}

fn shotplan_review(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "production")?;
    let items = req_obj(&map, "items")?;
    let weakest = map.get("weakest").cloned().unwrap_or_else(|| json!([]));
    let strip_ref = req_str(&map, "strip_ref")?;
    let verdict_refs = map
        .get("verdict_refs")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let mut doc = store.load_shotplan(&id)?;
    let mut out = crate::shotplan::review(&mut doc, &items, &weakest, &strip_ref, &verdict_refs)
        .map_err(|e| ToolFailure::domain(e.code, e.message))?;
    store.save_shotplan(&doc)?;
    out["production"] = json!(id);
    Ok(out)
}

// ---------- group 24: character-production coordination ----------
//
// The coordination graph as server-held production documents
// (crate::production owns the law; these handlers own argument
// extraction and persistence). Refusals from the module are
// domain failures with the module's stable codes.

fn production_create(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "production")?;
    let title = req_str(&map, "title")?;
    let character = req_str(&map, "character")?;
    if store.load_production(&id).is_ok() {
        return Err(ToolFailure::domain(
            "production_exists",
            format!("a character production named {id} already exists"),
        ));
    }
    let doc = crate::production::new_production(&id, &title, &character)
        .map_err(|e| ToolFailure::domain(e.code, e.message))?;
    store.save_production(&doc)?;
    Ok(crate::production::view(&doc))
}

fn production_branch_submit(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "production")?;
    let branch = req_str(&map, "branch")?;
    let writer = req_str(&map, "writer")?;
    let proposal = req_obj(&map, "proposal")?;
    let comparison_refs = map
        .get("comparison_refs")
        .cloned()
        .ok_or_else(|| ToolFailure::params("missing array argument: comparison_refs"))?;
    let mut doc = store.load_production(&id)?;
    let mut out =
        crate::production::submit(&mut doc, &branch, &writer, &proposal, &comparison_refs)
            .map_err(|e| ToolFailure::domain(e.code, e.message))?;
    store.save_production(&doc)?;
    out["production"] = json!(id);
    Ok(out)
}

fn production_review(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "production")?;
    let branch = req_str(&map, "branch")?;
    let decision = req_str(&map, "decision")?;
    let decided_by = opt_str(&map, "decided_by");
    let comparison_refs = map
        .get("comparison_refs")
        .cloned()
        .ok_or_else(|| ToolFailure::params("missing array argument: comparison_refs"))?;
    let mut doc = store.load_production(&id)?;
    let mut out = crate::production::review(
        &mut doc,
        &branch,
        &decision,
        &comparison_refs,
        decided_by.as_deref(),
    )
    .map_err(|e| ToolFailure::domain(e.code, e.message))?;
    store.save_production(&doc)?;
    out["production"] = json!(id);
    Ok(out)
}

fn production_resume(store: &mut Store, args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let id = req_id(&map, "production")?;
    let doc = store.load_production(&id)?;
    Ok(crate::production::resume(&doc))
}

// ---------- dispatch ----------

/// Route one tool call. Unknown tools are params errors, as in
/// the fleet pattern.
pub fn dispatch(store: &mut Store, name: &str, arguments: &Value) -> R<Value> {
    // Contract gate: the tool must exist in the single contract
    // table (`contracts`), and the call's argument keys must fit
    // the contract's schema -- the same table the server
    // advertises in tools/list. Handlers no longer re-check
    // keys; they read the object via `args_object`.
    if name.is_empty() {
        return Err(ToolFailure::params("tools/call requires a tool name"));
    }
    let Some(contract) = crate::contracts::by_name(name) else {
        return Err(ToolFailure::params(format!("unknown tool: {name}")));
    };
    strict_object(arguments, &contract.allowed())?;
    match name {
        // group 22: scene building (3D)
        "scene_build_open" => scene_open(store, arguments),
        "scene_build_apply" => scene_build_apply(store, arguments),
        "scene_build_check" => scene_build_check(store, arguments),
        "scene_build_job" => scene_build_job(store, arguments),
        "scene_build_job_status" => scene_build_job_status(store, arguments),
        "scene_build_job_result" => scene_build_job_result(store, arguments),
        "scene_cel_census" => scene_cel_census(store, arguments),
        // group 23: shot planning (anime production workflow)
        "shotplan_create" => shotplan_create(store, arguments),
        "shotplan_shots_set" => shotplan_shots_set(store, arguments),
        "shotplan_step_advance" => shotplan_step_advance(store, arguments),
        "shotplan_review" => shotplan_review(store, arguments),
        // group 26: animation-effect authoring (animefx.rs) —
        // pure document authoring/validation, no store state.
        "fx_jiggle_author" => crate::animefx::fx_jiggle_author(arguments),
        "fx_staging_author" => crate::animefx::fx_staging_author(arguments),
        "fx_shake_author" => crate::animefx::fx_shake_author(arguments),
        "fx_particles_author" => crate::animefx::fx_particles_author(arguments),
        "fx_postfx_author" => crate::animefx::fx_postfx_author(arguments),
        // group 27: param-inject drive profiles (parminject.rs) —
        // pure profile authoring/validation, no store state.
        "drive_profile_author" => crate::parminject::drive_profile_author(arguments),
        "drive_profile_validate" => crate::parminject::drive_profile_validate(arguments),
        // group 29: slide mode + emotion crosswalk (slidemode.rs) —
        // pure deck running/validation and dialect translation,
        // no store state.
        "slide_deck_validate" => crate::slidemode::slide_deck_validate(arguments),
        "slide_deck_run" => crate::slidemode::slide_deck_run(arguments),
        "emotion_translate" => crate::slidemode::emotion_translate(arguments),
        // group 30: estate-rig/1 rig authoring (estaterig.rs) —
        // pure tools over the in-tree ardor-rig crate, no store
        // state, no decide() gate.
        "estate_rig_validate" => crate::estaterig::estate_rig_validate(arguments),
        "estate_rig_describe" => crate::estaterig::estate_rig_describe(arguments),
        "estate_rig_measure_layers" => crate::estaterig::estate_rig_measure_layers(arguments),
        "estate_rig_auto_from_layers" => crate::estaterig::estate_rig_auto_from_layers(arguments),
        "estate_rig_render_poses" => crate::estaterig::estate_rig_render_poses(arguments),
        "estate_rig_probe" => crate::estaterig::estate_rig_probe(arguments),
        // group 31: persona-engine authoring (persona.rs) —
        // pure mapper/spec tools, no store state.
        "persona_arkit_map" => crate::persona::persona_arkit_map(arguments),
        "persona_phoneme_bake" => crate::persona::persona_phoneme_bake(arguments),
        "persona_emotion_spec_author" => crate::persona::persona_emotion_spec_author(arguments),
        "persona_emotion_spec_validate" => crate::persona::persona_emotion_spec_validate(arguments),
        "persona_emotion_map" => crate::persona::persona_emotion_map(arguments),
        // group 24: character-production coordination
        "production_create" => production_create(store, arguments),
        "production_branch_submit" => production_branch_submit(store, arguments),
        "production_review" => production_review(store, arguments),
        "production_resume" => production_resume(store, arguments),
        // group 21: localization
        "loc_open" => loc_open(store, arguments),
        "loc_intake_scan" => loc_intake_scan(store, arguments),

        "loc_intake_cue" => loc_intake_cue(store, arguments),
        "loc_census" => loc_census(store, arguments),
        "loc_inventory_import" => loc_inventory_import(store, arguments),
        "loc_inventory" => loc_inventory(store, arguments),
        "loc_glossary_set" => loc_glossary_set(store, arguments),
        "loc_glossary_check" => loc_glossary_check(store, arguments),
        "loc_translate_job" => loc_translate_job(store, arguments),
        "loc_job_status" => loc_job_status(store, arguments),
        "loc_job_result" => loc_job_result(store, arguments),
        "loc_translation_set" => loc_translation_set(store, arguments),
        "loc_translations_import" => loc_translations_import(store, arguments),
        "loc_ocr_image" => loc_ocr_image(store, arguments),
        "loc_image_pipeline_job" => loc_image_pipeline_job(store, arguments),
        "loc_artifact_register" => loc_artifact_register(store, arguments),
        "loc_pack_xunity" => loc_pack_xunity(store, arguments),
        "loc_coverage" => loc_coverage(store, arguments),
        // group 18: game-system pattern evaluators (AGW P3-3) —
        // read-only, pure, no decide() gate, no store state.
        "photo_score_submission" => crate::systems::photo_score_submission(arguments),
        "exploration_economy_plan" => crate::systems::exploration_economy_plan(arguments),
        "race_run_sequence" => crate::systems::race_run_sequence(arguments),
        "conversion_plan" => crate::systems::conversion_plan(arguments),
        "minigame_autoclear" => crate::systems::minigame_autoclear(arguments),
        // group 20: editor session brokering (ardor T2) — live
        // Godot editor sessions; handlers in crate::session.
        "editor_session_describe" => crate::session::editor_session_describe(arguments),
        "editor_session_query" => crate::session::editor_session_query(arguments),
        "editor_session_execute" => crate::session::editor_session_execute(arguments),
        "editor_session_undo" => crate::session::editor_session_undo(arguments),
        "editor_session_redo" => crate::session::editor_session_redo(arguments),
        "editor_session_stack" => crate::session::editor_session_stack(arguments),
        "avatar_transfer" => crate::avatar::transfer(arguments),
        // Sprite-motion panel: pure document transforms over
        // ardor's in-tree sprite-motion-core (the group-18
        // pattern) — no decide() gate, no store state.
        "sprite_preset_dump" => crate::spritemotion::preset_dump(arguments),
        "sprite_clip_sample" => crate::spritemotion::clip_sample(arguments),
        "sprite_guide_eval" => crate::spritemotion::guide_eval(arguments),
        "sprite_clip_inspect" => crate::spritemotion::clip_inspect(arguments),
        // Sprite-motion registry (DESIGN §7): the panel's
        // stateful half — registrations persisted on the
        // project spine through the decide() gate (group 22).
        "sprite_register" => sprite_register(store, arguments),
        "sprite_get" => sprite_get(store, arguments),

        // group 17: VN / investigation authoring (AGW P3-2)
        "vn_branch_flowchart" => vn_branch_flowchart(store, arguments),
        "vn_case_mode" => vn_case_mode(store, arguments),
        "vn_chapter_summary" => vn_chapter_summary(store, arguments),
        "vn_deduction_assemble" => vn_deduction_assemble(store, arguments),
        "vn_episode_entry" => vn_episode_entry(store, arguments),
        "vn_evidence_present" => vn_evidence_present(store, arguments),
        "vn_key_phrase_use" => vn_key_phrase_use(store, arguments),
        "vn_relationship_define" => vn_relationship_define(store, arguments),
        // group 11: colour measurement (M-2)
        "colour_drift" => colour_drift(store, arguments),
        "colour_sample" => colour_sample(store, arguments),
        "colour_lock" => colour_lock(store, arguments),
        "pupil_screen" => pupil_screen(store, arguments),
        // group 12: sheet building + clip verification (media files)
        "clip_verify_bind" => clip_verify_bind(store, arguments),
        "clip_verify_corpus" => clip_verify_corpus(store, arguments),
        "clip_verify_faceparams" => clip_verify_faceparams(store, arguments),
        "clip_verify_freeze" => clip_verify_freeze(store, arguments),
        "sheet_build" => sheet_build(store, arguments),
        // group 25: sprite pipeline sync
        "sprite_set_check" => sprite_set_check(store, arguments),
        "sprite_set_register" => sprite_set_register(store, arguments),
        "sprite_set_resync" => sprite_set_resync(store, arguments),
        // group 12: verdict packs (composes group 11)
        "verdict_pack_build" => verdict_pack_build(store, arguments),
        // group 15: paint fill + gap census (OpenToonz §2.4)
        "paint_fill" => paint_fill(store, arguments),
        // group 16: 2D scene checks (§2.13)
        "paint_check_gaps" => paint_check_gaps(store, arguments),
        "paint_check_unpainted" => paint_check_unpainted(store, arguments),
        "paint_check_alpha" => paint_check_alpha(store, arguments),
        "paint_check_edit_locality" => paint_check_edit_locality(store, arguments),
        "vector_check_styles" => vector_check_styles(store, arguments),
        // group 10: channel credentials and sessions
        "credential_status" => credential_status(store, arguments),
        "get_channel_account" => get_channel_account(store, arguments),
        "list_channel_accounts" => list_channel_accounts(store, arguments),
        "probe_channel_auth" => probe_channel_auth(store, arguments),
        "publish_preflight" => publish_preflight(store, arguments),
        "record_auth_verification" => record_auth_verification(store, arguments),
        "register_channel_account" => register_channel_account(store, arguments),
        // group 9: channel registry + release handoff
        "get_channel" => get_channel(store, arguments),
        "list_channels" => list_channels(store, arguments),
        "list_handoffs" => list_handoffs(store, arguments),
        "web_package" => web_package(store, arguments),
        "prepare_handoff" => prepare_handoff(store, arguments),
        // group 8: playtest and QA
        "add_screenshot_spec" => add_screenshot_spec(store, arguments),
        "list_defects" => list_defects(store, arguments),
        "record_defect" => record_defect(store, arguments),
        "run_playtest" => run_playtest(store, arguments),
        "verify_replay" => verify_replay(store, arguments),
        // group 7: asset routing and provenance
        "activate_chain" => activate_chain(store, arguments),
        "get_chain" => get_chain(store, arguments),
        "get_portrait_lock" => get_portrait_lock(store, arguments),
        "intake_session_record" => intake_session_record(store, arguments),
        "list_assets" => list_assets(store, arguments),
        "list_chains" => list_chains(store, arguments),
        "list_portrait_history" => list_portrait_history(store, arguments),
        "list_portrait_locks" => list_portrait_locks(store, arguments),
        "lock_portrait" => lock_portrait(store, arguments),
        "record_asset_handoff" => record_asset_handoff(store, arguments),
        "record_custody_refusal" => record_custody_refusal(store, arguments),
        "register_asset" => register_asset(store, arguments),
        "register_chain" => register_chain(store, arguments),
        "register_portrait" => register_portrait(store, arguments),
        "run_chain_validation" => run_chain_validation(store, arguments),
        // group 6: content and safety systems
        "audit_safety" => audit_safety(store, arguments),
        "get_safety" => get_safety(store, arguments),
        "set_safety_surface" => set_safety_surface(store, arguments),
        // group 5: story, plot, levels
        "generate_playtest" => generate_playtest_tool(store, arguments),
        "list_levels" => list_levels(store, arguments),
        "upsert_arc" => upsert_arc(store, arguments),
        "upsert_level" => upsert_level(store, arguments),
        "validate_story" => validate_story(store, arguments),
        // group 4: dialogue + reaction profiles (upsert_dialogue is group 3's verb)
        "preview_reaction" => preview_reaction(store, arguments),
        "set_reaction_profile" => set_reaction_profile(store, arguments),
        // group 3: scenes and systems
        "declare_conditional_dialogue" => declare_conditional_dialogue(store, arguments),
        "declare_flag" => declare_flag(store, arguments),
        "get_node" => get_node(store, arguments),
        "list_nodes" => list_nodes(store, arguments),
        "list_systems" => list_systems(store, arguments),
        "register_scene_command" => register_scene_command(store, arguments),
        "upsert_conversation_graph" => upsert_conversation_graph(store, arguments),
        "upsert_dialogue" => upsert_node(store, arguments, true),
        "upsert_scene" => upsert_node(store, arguments, false),
        "upsert_system" => upsert_system(store, arguments),
        "validate_conversation_graph" => validate_conversation_graph(store, arguments),
        "declare_card_offer" => declare_card_offer(store, arguments),
        "declare_card_table" => declare_card_table(store, arguments),
        "declare_chapter_hand" => declare_chapter_hand(store, arguments),
        "declare_minigame" => declare_minigame(store, arguments),
        "declare_run_config" => declare_run_config(store, arguments),
        "declare_stat_block" => declare_stat_block(store, arguments),
        "declare_text_table" => declare_text_table(store, arguments),
        "declare_threshold_events" => declare_threshold_events(store, arguments),
        "declare_wave_table" => declare_wave_table(store, arguments),
        "declare_age_gate" => declare_age_gate(store, arguments),
        "declare_gallery" => declare_gallery(store, arguments),
        "declare_stage_gate" => declare_stage_gate(store, arguments),
        "declare_difficulty_table" => declare_difficulty_table(store, arguments),
        "declare_skill_table" => declare_skill_table(store, arguments),
        "declare_combo_table" => declare_combo_table(store, arguments),
        "declare_effect_table" => declare_effect_table(store, arguments),
        "declare_battle_table" => declare_battle_table(store, arguments),
        "declare_buff_table" => declare_buff_table(store, arguments),
        "declare_enemy_table" => declare_enemy_table(store, arguments),
        "declare_client_generator" => declare_client_generator(store, arguments),
        "declare_settlement" => declare_settlement(store, arguments),
        "declare_scene_table" => declare_scene_table(store, arguments),
        "declare_deduction_board" => declare_deduction_board(store, arguments),
        "declare_gauge_game" => declare_gauge_game(store, arguments),
        "declare_timeline" => declare_timeline(store, arguments),
        "declare_skill_tree" => declare_skill_tree(store, arguments),
        "upsert_quest" => upsert_quest(store, arguments),
        "declare_stage_sequence" => declare_stage_sequence(store, arguments),
        "bind_reaction_item" => bind_reaction_item(store, arguments),
        "declare_unlock_chain" => declare_unlock_chain(store, arguments),
        "declare_unlock_gate" => declare_unlock_gate(store, arguments),
        "upsert_schedule" => upsert_schedule(store, arguments),
        "upsert_timetable" => upsert_timetable(store, arguments),
        // group 2: cast and canon
        "add_canon_rule" => add_canon_rule(store, arguments),
        "check_canon" => check_canon(store, arguments),
        "declare_canon_table" => declare_canon_table(store, arguments),
        "declare_cast_pair" => declare_cast_pair(store, arguments),
        "get_canon_census" => get_canon_census(store, arguments),
        "run_canon_census" => run_canon_census(store, arguments),
        "get_character" => get_character(store, arguments),
        "list_canon" => list_canon(store, arguments),
        "list_characters" => list_characters(store, arguments),
        "upsert_character" => upsert_character(store, arguments),
        // group 1: project scaffolding
        "create_project" => create_project(store, arguments),
        "get_genesis_state" => get_genesis_state(store, arguments),
        "record_default_ruling" => record_default_ruling(store, arguments),
        "record_clearance_sheet" => record_clearance_sheet(store, arguments),
        "record_denylist" => record_denylist(store, arguments),
        "get_project" => get_project(store, arguments),
        "list_projects" => list_projects(store, arguments),
        "update_project_meta" => update_project_meta(store, arguments),
        // group 11: rig measurement instruments (M-6) — read-only,
        // no decide() gate, no store state.
        "rig_bend_battery" => crate::rig::rig_bend_battery(arguments),
        // group 28: OpenSeeFace face-parameter takes (item 2) —
        // read-only, pure decode, no decide() gate, no store state.
        "osf_decode_take" => crate::osf::osf_decode_take(arguments),
        "rig_measure_bands" => crate::rig::rig_measure_bands(arguments),
        "rig_zone_census" => crate::rig::rig_zone_census(arguments),
        "" => Err(ToolFailure::params("tools/call requires a tool name")),
        other => Err(ToolFailure::params(format!("unknown tool: {other}"))),
    }
}
