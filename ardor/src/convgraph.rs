//! conversation-graph/1.0 — the shared-core spec's validator,
//! deterministic walker, and canonical serialiser, ported from
//! the spec's reference implementation (`cg.py`, conversation-
//! graph/1.0) so ardor bundles the spec itself. Self-contained:
//! this module reads no files, consults no other engine, and
//! executes nothing — scene-command invocations are recorded in
//! the trace, never run (SPEC §8).
//!
//! Refusals are the spec's closed `CG-*` code set, reported in
//! the spec's pinned validator order (SPEC §11), so this
//! validator and the reference validator name the same first
//! refusal for the same document. The walker is bounded
//! ([`DEFAULT_MAX_STEPS`]) and deterministic: two walks of the
//! same graph and script produce byte-identical traces under
//! [`canonical_dumps`] (SPEC §§9–10).

use std::collections::{BTreeMap, HashSet};

use serde_json::{Map, Value, json};

/// The nine canonical language codes, in canonical order (SPEC §4.4).
pub const LANGUAGES: [&str; 9] = [
    "en", "zh-Hans", "zh-Hant", "ko", "fr", "es", "ru", "pt-BR", "pt-PT",
];
/// The closed channel set (SPEC §3).
pub const CHANNELS: [&str; 2] = ["face_to_face", "texting"];
/// Payload field kinds (SPEC §6).
pub const FIELD_KINDS: [&str; 4] = ["string", "int", "bool", "ref"];
/// Default walker step bound (SPEC §9.1).
pub const DEFAULT_MAX_STEPS: usize = 10_000;

const TOP_KEYS: [&str; 13] = [
    "schema",
    "spec_version",
    "graph_id",
    "channel",
    "entry_node",
    "characters",
    "predicates",
    "payload_types",
    "commands_declared",
    "initial_flags",
    "nodes",
    "scheduled_events",
    "missions",
];
const NODE_KEYS: [&str; 10] = [
    "node_id",
    "character_id",
    "speaker",
    "anim",
    "text",
    "payloads",
    "on_enter",
    "set_flags",
    "choices",
    "is_end",
];
const CHOICE_KEYS: [&str; 7] = [
    "choice_id",
    "text",
    "points",
    "target_node",
    "requirement",
    "on_traverse",
    "set_flags",
];

/// One spec refusal: a code from the closed `CG-*` set plus a
/// human detail. Codes are string literals so they can cross
/// into the gate's `Refusal` (which carries `&'static str`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CgRefusal {
    pub code: &'static str,
    pub detail: String,
}

impl CgRefusal {
    fn new(code: &'static str, detail: impl Into<String>) -> CgRefusal {
        CgRefusal {
            code,
            detail: detail.into(),
        }
    }
}

/// Canonical serialisation (SPEC §10): JSON, object keys sorted
/// by code point, 2-space indent, non-ASCII unescaped, exactly
/// one trailing newline. Array order is semantic and preserved.
pub fn canonical_dumps(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, 0, &mut out);
    out.push('\n');
    out
}

fn write_canonical(value: &Value, indent: usize, out: &mut String) {
    match value {
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push_str("{\n");
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&"  ".repeat(indent + 1));
                out.push_str(&serde_json::to_string(key).expect("key serializes"));
                out.push_str(": ");
                write_canonical(&map[*key], indent + 1, out);
            }
            out.push('\n');
            out.push_str(&"  ".repeat(indent));
            out.push('}');
        }
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&"  ".repeat(indent + 1));
                write_canonical(item, indent + 1, out);
            }
            out.push('\n');
            out.push_str(&"  ".repeat(indent));
            out.push(']');
        }
        other => {
            out.push_str(&serde_json::to_string(other).expect("scalar serializes"));
        }
    }
}

/// JSON integers only: floats and booleans in integer positions
/// are refused (SPEC §2). Mirrors the reference `is_int`.
fn is_int(v: &Value) -> bool {
    v.is_i64() || v.is_u64()
}

fn int_val(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

fn kind_ok(kind: &str, v: &Value) -> bool {
    match kind {
        "string" => v.is_string(),
        "int" => is_int(v),
        "bool" => v.is_boolean(),
        "ref" => v.is_string(),
        _ => false,
    }
}

/// Python-repr-style rendering of an optional string for refusal
/// details (`%r` in the reference): `'text'`, or `None`.
fn repr_opt(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => format!("'{s}'"),
        Some(other) => serde_json::to_string(other).unwrap_or_default(),
        None => "None".to_string(),
    }
}

fn as_list<'a>(v: Option<&'a Value>) -> Option<&'a Vec<Value>> {
    v.and_then(Value::as_array)
}

/// The reference treats a missing key and a JSON null alike for
/// optional collections (`g.get(k) or []` also collapses empty
/// containers, which validate identically here).
fn opt_list<'a>(v: Option<&'a Value>) -> &'a [Value] {
    match v {
        Some(Value::Array(items)) => items,
        _ => &[],
    }
}

fn verr(errs: &mut Vec<CgRefusal>, code: &'static str, detail: impl Into<String>) {
    errs.push(CgRefusal::new(code, detail));
}

// ---------------------------------------------------------------- validator

/// Validate a conversation-graph/1 document. Returns every
/// refusal found, in the spec's pinned validator order (SPEC
/// §11); an empty vector means the document is valid. The first
/// entry is the canonical first refusal.
pub fn validate(g: &Value) -> Vec<CgRefusal> {
    let mut errs: Vec<CgRefusal> = Vec::new();
    let Some(obj) = g.as_object() else {
        return vec![CgRefusal::new("CG-SCHEMA", "graph is not an object")];
    };
    for k in obj.keys() {
        if !TOP_KEYS.contains(&k.as_str()) {
            verr(&mut errs, "CG-SCHEMA", format!("unknown top-level key '{k}'"));
        }
    }
    if obj.get("schema").and_then(Value::as_str) != Some("conversation-graph/1") {
        verr(&mut errs, "CG-SCHEMA", "schema must be 'conversation-graph/1'");
    }
    if obj.get("spec_version").and_then(Value::as_str) != Some("1.0") {
        verr(&mut errs, "CG-SCHEMA", "spec_version must be '1.0'");
    }
    match obj.get("graph_id").and_then(Value::as_str) {
        Some(s) if !s.is_empty() => {}
        _ => verr(&mut errs, "CG-SCHEMA", "graph_id must be a non-empty string"),
    }
    let channel = obj.get("channel").and_then(Value::as_str);
    if !channel.is_some_and(|c| CHANNELS.contains(&c)) {
        verr(&mut errs, 
            "CG-CHANNEL-UNKNOWN",
            format!("channel {}", repr_opt(obj.get("channel"))),
        );
    }

    // characters
    let empty_vec: Vec<Value> = Vec::new();
    let (characters, characters_ok) = match as_list(obj.get("characters")) {
        Some(list) => (list, true),
        None => (&empty_vec, false),
    };
    if !characters_ok {
        verr(&mut errs, "CG-SCHEMA", "characters must be a list");
    }
    let mut char_ids: HashSet<String> = HashSet::new();
    for c in characters {
        let Some(cid) = c.get("character_id").and_then(Value::as_str) else {
            verr(&mut errs, "CG-SCHEMA", "character entry malformed");
            continue;
        };
        if !char_ids.insert(cid.to_string()) {
            verr(&mut errs, "CG-DUPLICATE-ID", format!("character {cid}"));
        }
    }

    // predicates (expressions)
    let (predicates, predicates_ok) = match as_list(obj.get("predicates")) {
        Some(list) => (list, true),
        None => (&empty_vec, false),
    };
    if !predicates_ok {
        verr(&mut errs, "CG-SCHEMA", "predicates must be a list");
    }
    let mut pred_ids: HashSet<String> = HashSet::new();
    for p in predicates {
        let Some(pid) = p.get("predicate_id").and_then(Value::as_str) else {
            verr(&mut errs, "CG-SCHEMA", "predicate entry malformed");
            continue;
        };
        if !pred_ids.insert(pid.to_string()) {
            verr(&mut errs, "CG-DUPLICATE-ID", format!("predicate {pid}"));
        }
        check_expr(p.get("expr"), &char_ids, &mut errs, &format!("predicate {pid}"));
    }

    // payload types
    let (payload_types, payload_types_ok) = match as_list(obj.get("payload_types")) {
        Some(list) => (list, true),
        None => (&empty_vec, false),
    };
    if !payload_types_ok {
        verr(&mut errs, "CG-SCHEMA", "payload_types must be a list");
    }
    let mut ptypes: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for t in payload_types {
        let Some(tid) = t.get("type_id").and_then(Value::as_str) else {
            verr(&mut errs, "CG-SCHEMA", "payload type entry malformed");
            continue;
        };
        if ptypes.contains_key(tid) {
            verr(&mut errs, "CG-DUPLICATE-ID", format!("payload type {tid}"));
        }
        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        match as_list(t.get("fields")) {
            None => verr(&mut errs, 
                "CG-SCHEMA",
                format!("payload type {tid} fields must be a list"),
            ),
            Some(list) => {
                for f in list {
                    let (Some(name), Some(kind)) = (
                        f.get("name").and_then(Value::as_str),
                        f.get("kind").and_then(Value::as_str),
                    ) else {
                        verr(&mut errs, "CG-SCHEMA", format!("payload field malformed in {tid}"));
                        continue;
                    };
                    if !FIELD_KINDS.contains(&kind) {
                        verr(&mut errs, "CG-SCHEMA", format!("payload field malformed in {tid}"));
                        continue;
                    }
                    if fields.insert(name.to_string(), kind.to_string()).is_some() {
                        verr(&mut errs, "CG-DUPLICATE-ID", format!("payload field {tid}.{name}"));
                    }
                }
            }
        }
        ptypes.insert(tid.to_string(), fields);
    }

    // command declarations
    let commands_raw = obj.get("commands_declared");
    let commands: &[Value] = opt_list(commands_raw);
    let commands_valid = matches!(commands_raw, Some(Value::Array(items)) if items.iter().all(Value::is_string));
    if !commands_valid {
        verr(&mut errs, "CG-SCHEMA", "commands_declared must be a list of strings");
    }
    let mut cmd_ids: HashSet<String> = HashSet::new();
    let mut cmd_dup = false;
    for c in commands {
        if let Some(s) = c.as_str() {
            if !cmd_ids.insert(s.to_string()) {
                cmd_dup = true;
            }
        }
    }
    if cmd_dup {
        verr(&mut errs, "CG-DUPLICATE-ID", "commands_declared");
    }

    // nodes (per-node checks in declaration order)
    let nodes_raw = obj.get("nodes");
    let nodes: &[Value] = opt_list(nodes_raw);
    if !matches!(nodes_raw, Some(Value::Array(items)) if !items.is_empty()) {
        verr(&mut errs, "CG-SCHEMA", "nodes must be a non-empty list");
    }
    let mut node_ids: HashSet<String> = HashSet::new();
    let mut node_list: Vec<&Value> = Vec::new();
    for n in nodes {
        let Some(nid) = n.get("node_id").and_then(Value::as_str) else {
            verr(&mut errs, "CG-SCHEMA", "node entry malformed");
            continue;
        };
        if !node_ids.insert(nid.to_string()) {
            verr(&mut errs, "CG-DUPLICATE-ID", format!("node {nid}"));
        }
        node_list.push(n);
        if let Some(nobj) = n.as_object() {
            for k in nobj.keys() {
                if !NODE_KEYS.contains(&k.as_str()) {
                    verr(&mut errs, "CG-SCHEMA", format!("node {nid}: unknown key '{k}'"));
                }
            }
        }
        if !n
            .get("character_id")
            .and_then(Value::as_str)
            .is_some_and(|c| char_ids.contains(c))
        {
            verr(&mut errs, 
                "CG-CHARACTER-UNDECLARED",
                format!(
                    "node {nid} character {}",
                    repr_opt(n.get("character_id"))
                ),
            );
        }
        if let Some(speaker) = n.get("speaker")
            && !speaker
                .as_str()
                .is_some_and(|s| char_ids.contains(s))
        {
            verr(&mut errs, 
                "CG-CHARACTER-UNDECLARED",
                format!("node {nid} speaker {}", repr_opt(Some(speaker))),
            );
        }
        if let Some(anim) = n.get("anim").filter(|a| !a.is_null()) {
            let anim_ok = anim.is_object()
                && anim.get("state").is_some_and(Value::is_string)
                && anim
                    .get("sub_states")
                    .is_none_or(|s| {
                        s.is_array() && s.as_array().unwrap().iter().all(Value::is_string)
                    })
                && anim
                    .get("pose_index")
                    .is_none_or(|p| p.is_null() || is_int(p));
            if !anim_ok {
                verr(&mut errs, "CG-SCHEMA", format!("node {nid}: anim malformed"));
            }
        }
        check_text(n.get("text"), &format!("node {nid}"), &mut errs);
        check_invocations(
            n.get("on_enter"),
            &format!("node {nid} on_enter"),
            &cmd_ids,
            &mut errs,
        );
        // payloads
        let payloads_raw = n.get("payloads");
        if let Some(pv) = payloads_raw.filter(|v| !v.is_null()) {
            if !pv.is_array() && !(pv.is_object() && pv.as_object().unwrap().is_empty()) {
                verr(&mut errs, "CG-SCHEMA", format!("node {nid}: payloads must be a list"));
            }
        }
        let mut slot_ids: HashSet<String> = HashSet::new();
        for p in opt_list(payloads_raw) {
            let Some(slot_id) = p.get("slot_id").and_then(Value::as_str) else {
                verr(&mut errs, "CG-SCHEMA", format!("node {nid}: payload slot malformed"));
                continue;
            };
            if !slot_ids.insert(slot_id.to_string()) {
                verr(&mut errs, 
                    "CG-DUPLICATE-ID",
                    format!("node {nid} slot {slot_id}"),
                );
            }
            let tid = p.get("type_id").and_then(Value::as_str);
            let Some(declared) = tid.and_then(|t| ptypes.get(t)) else {
                verr(&mut errs, 
                    "CG-PAYLOAD-TYPE-UNDECLARED",
                    format!(
                        "node {nid} slot {slot_id} type {}",
                        repr_opt(p.get("type_id"))
                    ),
                );
                continue;
            };
            let Some(data) = p.get("data").and_then(Value::as_object) else {
                verr(&mut errs, 
                    "CG-SCHEMA",
                    format!("node {nid} slot {slot_id}: data must be an object"),
                );
                continue;
            };
            for fname in data.keys() {
                if !declared.contains_key(fname) {
                    verr(&mut errs, 
                        "CG-PAYLOAD-FIELD-UNDECLARED",
                        format!("node {nid} slot {slot_id} field {fname}"),
                    );
                }
            }
            for (fname, fkind) in declared {
                match data.get(fname) {
                    None => verr(&mut errs, 
                        "CG-PAYLOAD-FIELD-MISSING",
                        format!("node {nid} slot {slot_id} field {fname}"),
                    ),
                    Some(v) => {
                        if !kind_ok(fkind, v) {
                            verr(&mut errs, 
                                "CG-PAYLOAD-KIND-MISMATCH",
                                format!("node {nid} slot {slot_id} field {fname}"),
                            );
                        }
                    }
                }
            }
        }
        // choices
        let choices_raw = n.get("choices");
        if let Some(cv) = choices_raw.filter(|v| !v.is_null()) {
            if !cv.is_array() && !(cv.is_object() && cv.as_object().unwrap().is_empty()) {
                verr(&mut errs, "CG-SCHEMA", format!("node {nid}: choices must be a list"));
            }
        }
        let mut choice_ids: HashSet<String> = HashSet::new();
        for ch in opt_list(choices_raw) {
            let Some(cid) = ch.get("choice_id").and_then(Value::as_str) else {
                verr(&mut errs, "CG-SCHEMA", format!("node {nid}: choice malformed"));
                continue;
            };
            if !choice_ids.insert(cid.to_string()) {
                verr(&mut errs, 
                    "CG-DUPLICATE-ID",
                    format!("node {nid} choice {cid}"),
                );
            }
            if let Some(cobj) = ch.as_object() {
                for k in cobj.keys() {
                    if !CHOICE_KEYS.contains(&k.as_str()) {
                        verr(&mut errs, "CG-SCHEMA", format!("choice {cid}: unknown key '{k}'"));
                    }
                }
            }
            check_text(ch.get("text"), &format!("choice {cid}"), &mut errs);
            if !ch.get("points").is_some_and(is_int) {
                verr(&mut errs, 
                    "CG-SCHEMA",
                    format!("choice {cid}: points must be an integer"),
                );
            }
            if let Some(req) = ch.get("requirement").filter(|r| !r.is_null())
                && !req.as_str().is_some_and(|r| pred_ids.contains(r))
            {
                verr(&mut errs, 
                    "CG-PREDICATE-UNDECLARED",
                    format!("choice {cid} requirement {}", repr_opt(Some(req))),
                );
            }
            check_invocations(
                ch.get("on_traverse"),
                &format!("choice {cid} on_traverse"),
                &cmd_ids,
                &mut errs,
            );
        }
    }

    // second pass: choice targets need the full node-id set
    for n in &node_list {
        for ch in opt_list(n.get("choices")) {
            if ch.is_object()
                && !ch
                    .get("target_node")
                    .and_then(Value::as_str)
                    .is_some_and(|t| node_ids.contains(t))
            {
                verr(&mut errs, 
                    "CG-DANGLING-TARGET",
                    format!(
                        "choice {} -> {}",
                        ch.get("choice_id").and_then(Value::as_str).unwrap_or("?"),
                        repr_opt(ch.get("target_node"))
                    ),
                );
            }
        }
    }

    if !obj
        .get("entry_node")
        .and_then(Value::as_str)
        .is_some_and(|e| node_ids.contains(e))
    {
        verr(&mut errs, 
            "CG-ENTRY-MISSING",
            format!("entry_node {}", repr_opt(obj.get("entry_node"))),
        );
    }

    // scheduled events
    let events_raw = obj.get("scheduled_events");
    if let Some(ev) = events_raw.filter(|v| !v.is_null()) && !ev.is_array() {
        verr(&mut errs, "CG-SCHEMA", "scheduled_events must be a list");
    }
    let mut event_ids: HashSet<String> = HashSet::new();
    for e in opt_list(events_raw) {
        let Some(eid) = e.get("event_id").and_then(Value::as_str) else {
            verr(&mut errs, "CG-SCHEMA", "scheduled event malformed");
            continue;
        };
        if !event_ids.insert(eid.to_string()) {
            verr(&mut errs, "CG-DUPLICATE-ID", format!("event {eid}"));
        }
        match e.get("schedule_key").and_then(Value::as_str) {
            Some(s) if !s.is_empty() => {}
            _ => verr(&mut errs, 
                "CG-SCHEMA",
                format!("event {eid}: schedule_key required"),
            ),
        }
        if !e
            .get("target_node")
            .and_then(Value::as_str)
            .is_some_and(|t| node_ids.contains(t))
        {
            verr(&mut errs, 
                "CG-DANGLING-TARGET",
                format!("event {eid} -> {}", repr_opt(e.get("target_node"))),
            );
        }
        if e.get("one_shot").and_then(Value::as_bool) != Some(true) {
            verr(&mut errs, 
                "CG-SCHEMA",
                format!("event {eid}: one_shot must be true in 1.0"),
            );
        }
        if let Some(req) = e.get("requirement").filter(|r| !r.is_null())
            && !req.as_str().is_some_and(|r| pred_ids.contains(r))
        {
            verr(&mut errs, 
                "CG-PREDICATE-UNDECLARED",
                format!("event {eid} requirement {}", repr_opt(Some(req))),
            );
        }
    }

    // missions
    let missions_raw = obj.get("missions");
    if let Some(mv) = missions_raw.filter(|v| !v.is_null()) && !mv.is_array() {
        verr(&mut errs, "CG-SCHEMA", "missions must be a list");
    }
    let mut mission_ids: HashSet<String> = HashSet::new();
    for m in opt_list(missions_raw) {
        let Some(mid) = m.get("mission_id").and_then(Value::as_str) else {
            verr(&mut errs, "CG-SCHEMA", "mission malformed");
            continue;
        };
        if !mission_ids.insert(mid.to_string()) {
            verr(&mut errs, "CG-DUPLICATE-ID", format!("mission {mid}"));
        }
        if !m
            .get("predicate_id")
            .and_then(Value::as_str)
            .is_some_and(|p| pred_ids.contains(p))
        {
            verr(&mut errs, 
                "CG-PREDICATE-UNDECLARED",
                format!(
                    "mission {mid} predicate {}",
                    repr_opt(m.get("predicate_id"))
                ),
            );
        }
        check_invocations(
            m.get("on_complete"),
            &format!("mission {mid} on_complete"),
            &cmd_ids,
            &mut errs,
        );
    }

    // initial flags (checked last, as in the reference)
    if let Some(flags) = obj.get("initial_flags").filter(|v| !v.is_null())
        && !(flags.is_array() && flags.as_array().unwrap().iter().all(Value::is_string))
    {
        verr(&mut errs, "CG-SCHEMA", "initial_flags must be a list of strings");
    }
    errs
}

fn check_text(text: Option<&Value>, where_: &str, errs: &mut Vec<CgRefusal>) {
    let Some(text) = text.filter(|t| !t.is_null()) else {
        return;
    };
    let Some(map) = text.as_object() else {
        errs.push(CgRefusal::new(
            "CG-SCHEMA",
            format!("{where_}: text must be an object"),
        ));
        return;
    };
    for (lang, val) in map {
        if !LANGUAGES.contains(&lang.as_str()) {
            errs.push(CgRefusal::new(
                "CG-LANGUAGE-UNKNOWN",
                format!("{where_}: {lang}"),
            ));
        }
        if !val.is_string() {
            errs.push(CgRefusal::new(
                "CG-SCHEMA",
                format!("{where_}: text[{lang}] not a string"),
            ));
        }
    }
}

fn check_invocations(
    invs: Option<&Value>,
    where_: &str,
    cmd_ids: &HashSet<String>,
    errs: &mut Vec<CgRefusal>,
) {
    let Some(invs) = invs.filter(|v| !v.is_null()) else {
        return;
    };
    let Some(list) = invs.as_array() else {
        errs.push(CgRefusal::new(
            "CG-SCHEMA",
            format!("{where_}: invocations must be a list"),
        ));
        return;
    };
    for inv in list {
        let Some(cid) = inv.get("command_id").and_then(Value::as_str) else {
            errs.push(CgRefusal::new(
                "CG-SCHEMA",
                format!("{where_}: invocation malformed"),
            ));
            continue;
        };
        if !cmd_ids.contains(cid) {
            errs.push(CgRefusal::new(
                "CG-COMMAND-UNDECLARED",
                format!("{where_} invokes {cid}"),
            ));
        }
        let args = inv.get("args").cloned().unwrap_or_else(|| json!({}));
        let Some(args_map) = args.as_object() else {
            errs.push(CgRefusal::new(
                "CG-SCHEMA",
                format!("{where_}: args must be an object"),
            ));
            continue;
        };
        for (k, v) in args_map {
            if !(v.is_string() || is_int(v) || v.is_boolean()) {
                errs.push(CgRefusal::new(
                    "CG-SCHEMA",
                    format!("{where_}: arg {k} not a scalar"),
                ));
            }
        }
    }
}

fn check_expr(
    expr: Option<&Value>,
    char_ids: &HashSet<String>,
    errs: &mut Vec<CgRefusal>,
    where_: &str,
) {
    let bad = |code: &'static str, detail: String, errs: &mut Vec<CgRefusal>| {
        errs.push(CgRefusal::new(code, detail));
    };
    let Some(expr) = expr.filter(|e| e.is_object()) else {
        bad("CG-SCHEMA", format!("{where_}: expr malformed"), errs);
        return;
    };
    let Some(op) = expr.get("op").and_then(Value::as_str) else {
        bad("CG-SCHEMA", format!("{where_}: expr malformed"), errs);
        return;
    };
    match op {
        "ge" | "gt" | "le" | "lt" | "eq" | "ne" => {
            let lhs = expr.get("lhs");
            let lhs_ok = lhs.is_some_and(|l| {
                l.as_object()
                    .is_some_and(|m| m.len() == 1 && m.contains_key("points"))
            });
            if !lhs_ok {
                bad(
                    "CG-SCHEMA",
                    format!("{where_}: comparison lhs must be {{points: character}}"),
                    errs,
                );
            } else if let Some(p) = lhs
                .and_then(|l| l.get("points"))
                .and_then(Value::as_str)
            {
                if !char_ids.contains(p) {
                    bad(
                        "CG-CHARACTER-UNDECLARED",
                        format!("{where_}: points of '{p}'"),
                        errs,
                    );
                }
            } else {
                bad(
                    "CG-CHARACTER-UNDECLARED",
                    format!(
                        "{where_}: points of {}",
                        repr_opt(lhs.and_then(|l| l.get("points")))
                    ),
                    errs,
                );
            }
            if !expr.get("rhs").is_some_and(is_int) {
                bad(
                    "CG-SCHEMA",
                    format!("{where_}: comparison rhs must be an integer"),
                    errs,
                );
            }
        }
        "flag" => {
            if !expr.get("name").is_some_and(Value::is_string) {
                bad(
                    "CG-SCHEMA",
                    format!("{where_}: flag expr needs a name"),
                    errs,
                );
            }
        }
        "consumed" => {
            if !expr.get("event").is_some_and(Value::is_string) {
                bad(
                    "CG-SCHEMA",
                    format!("{where_}: consumed expr needs an event id"),
                    errs,
                );
            }
        }
        "completed" => {
            if !expr.get("mission").is_some_and(Value::is_string) {
                bad(
                    "CG-SCHEMA",
                    format!("{where_}: completed expr needs a mission id"),
                    errs,
                );
            }
        }
        "and" | "or" => {
            let args = expr.get("args").and_then(Value::as_array);
            match args {
                Some(list) if !list.is_empty() => {
                    for sub in list {
                        check_expr(Some(sub), char_ids, errs, where_);
                    }
                }
                _ => bad(
                    "CG-SCHEMA",
                    format!("{where_}: {op} needs a non-empty args list"),
                    errs,
                ),
            }
        }
        "not" => {
            check_expr(expr.get("arg"), char_ids, errs, where_);
        }
        "true" | "false" => {}
        other => {
            bad(
                "CG-SCHEMA",
                format!("{where_}: unknown expr op '{other}'"),
                errs,
            );
        }
    }
}

// ------------------------------------------------------------------- walker

struct WalkState {
    points: BTreeMap<String, i64>,
    flags: HashSet<String>,
    consumed_events: HashSet<String>,
    completed_missions: HashSet<String>,
}

fn eval_expr(expr: &Value, state: &WalkState) -> bool {
    let op = expr.get("op").and_then(Value::as_str).unwrap_or("");
    match op {
        "true" => true,
        "false" => false,
        "ge" | "gt" | "le" | "lt" | "eq" | "ne" => {
            let who = expr
                .get("lhs")
                .and_then(|l| l.get("points"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let v = state.points.get(who).copied().unwrap_or(0);
            let r = expr.get("rhs").map(int_val).unwrap_or(0);
            match op {
                "ge" => v >= r,
                "gt" => v > r,
                "le" => v <= r,
                "lt" => v < r,
                "eq" => v == r,
                _ => v != r,
            }
        }
        "flag" => expr
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|n| state.flags.contains(n)),
        "consumed" => expr
            .get("event")
            .and_then(Value::as_str)
            .is_some_and(|n| state.consumed_events.contains(n)),
        "completed" => expr
            .get("mission")
            .and_then(Value::as_str)
            .is_some_and(|n| state.completed_missions.contains(n)),
        "and" => opt_list(expr.get("args"))
            .iter()
            .all(|a| eval_expr(a, state)),
        "or" => opt_list(expr.get("args"))
            .iter()
            .any(|a| eval_expr(a, state)),
        "not" => !expr.get("arg").is_some_and(|a| eval_expr(a, state)),
        _ => false,
    }
}

/// SPEC §9.3: requested language, else the first language present
/// in canonical order, else the empty string.
fn pick_text(text: Option<&Value>, language: &str) -> String {
    let Some(map) = text.and_then(Value::as_object) else {
        return String::new();
    };
    if let Some(v) = map.get(language).and_then(Value::as_str) {
        return v.to_string();
    }
    for lang in LANGUAGES {
        if let Some(v) = map.get(lang).and_then(Value::as_str) {
            return v.to_string();
        }
    }
    String::new()
}

/// Run the deterministic walker (SPEC §9). `script` is the list
/// of steps (`{"choose": i}`, `{"choose": null, "auto": true}`,
/// or `{"fire_event": id}`). A validation failure is returned as
/// `Err` carrying the validator's first refusal; a walk-time
/// refusal is the final record of the returned trace, exactly as
/// the reference walker records it.
pub fn walk(
    g: &Value,
    script: &[Value],
    language: &str,
    max_steps: usize,
) -> Result<Vec<Value>, CgRefusal> {
    let errs = validate(g);
    if let Some(first) = errs.into_iter().next() {
        return Err(first);
    }
    let nodes: BTreeMap<String, &Value> = opt_list(g.get("nodes"))
        .iter()
        .filter_map(|n| {
            n.get("node_id")
                .and_then(Value::as_str)
                .map(|id| (id.to_string(), n))
        })
        .collect();
    let preds: BTreeMap<String, &Value> = opt_list(g.get("predicates"))
        .iter()
        .filter_map(|p| {
            p.get("predicate_id")
                .and_then(Value::as_str)
                .map(|id| (id.to_string(), p.get("expr").unwrap_or(&Value::Null)))
        })
        .collect();
    let events: BTreeMap<String, &Value> = opt_list(g.get("scheduled_events"))
        .iter()
        .filter_map(|e| {
            e.get("event_id")
                .and_then(Value::as_str)
                .map(|id| (id.to_string(), e))
        })
        .collect();
    let missions: &[Value] = opt_list(g.get("missions"));
    let mut state = WalkState {
        points: opt_list(g.get("characters"))
            .iter()
            .filter_map(|c| c.get("character_id").and_then(Value::as_str))
            .map(|id| (id.to_string(), 0))
            .collect(),
        flags: opt_list(g.get("initial_flags"))
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        consumed_events: HashSet::new(),
        completed_missions: HashSet::new(),
    };
    let mut trace: Vec<Value> = Vec::new();

    fn refuse(trace: &mut Vec<Value>, code: &'static str, detail: String) -> Vec<Value> {
        trace.push(json!({"type": "refusal", "code": code, "detail": detail}));
        std::mem::take(trace)
    }

    // enter the entry node, then run a mission check (§9.4 steps 2-3)
    let entry = g
        .get("entry_node")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut current: &Value = nodes[entry.as_str()];
    enter_node(current, &mut state, &mut trace, language);
    run_mission_check(missions, &preds, &mut state, &mut trace);

    let mut steps = 0usize;
    let mut pos = 0usize;
    loop {
        let is_end = current.get("is_end").and_then(Value::as_bool) == Some(true);
        let choices = opt_list(current.get("choices"));
        if is_end || choices.is_empty() {
            let reason = if is_end { "end_node" } else { "no_choices" };
            trace.push(end_record(reason, current, &state));
            return Ok(trace);
        }
        if pos >= script.len() {
            trace.push(end_record("input_exhausted", current, &state));
            return Ok(trace);
        }
        let step = &script[pos];
        pos += 1;
        steps += 1;
        if steps > max_steps {
            return Ok(refuse(
                &mut trace,
                "CG-STEP-LIMIT",
                format!("max_steps {max_steps} exceeded"),
            ));
        }
        let Some(step_obj) = step.as_object() else {
            return Ok(refuse(
                &mut trace,
                "CG-SCHEMA",
                "script step is not an object".to_string(),
            ));
        };
        if let Some(eid_val) = step_obj.get("fire_event") {
            let eid = eid_val.as_str().unwrap_or("");
            let Some(ev) = events.get(eid) else {
                return Ok(refuse(
                    &mut trace,
                    "CG-EVENT-UNKNOWN",
                    format!("event {}", repr_opt(Some(eid_val))),
                ));
            };
            if state.consumed_events.contains(eid) {
                return Ok(refuse(
                    &mut trace,
                    "CG-EVENT-CONSUMED",
                    format!("event {eid} already consumed"),
                ));
            }
            if let Some(req) = ev.get("requirement").and_then(Value::as_str)
                && !eval_expr(preds[req], &state)
            {
                return Ok(refuse(
                    &mut trace,
                    "CG-EVENT-LOCKED",
                    format!("event {eid} requirement unmet"),
                ));
            }
            state.consumed_events.insert(eid.to_string());
            trace.push(json!({"type": "event_fired", "event_id": eid}));
            let target = ev
                .get("target_node")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            current = nodes[target.as_str()];
            enter_node(current, &mut state, &mut trace, language);
            run_mission_check(missions, &preds, &mut state, &mut trace);
            continue;
        }
        if let Some(idx_val) = step_obj.get("choose") {
            let auto = step_obj.get("auto").and_then(Value::as_bool) == Some(true);
            let chosen: &Value = if auto {
                let avail: Vec<&Value> = choices
                    .iter()
                    .filter(|c| match c.get("requirement").and_then(Value::as_str) {
                        None => true,
                        Some(req) => eval_expr(preds[req], &state),
                    })
                    .collect();
                let Some(first) = avail.first() else {
                    return Ok(refuse(
                        &mut trace,
                        "CG-NO-AVAILABLE-CHOICE",
                        format!(
                            "node {}",
                            current
                                .get("node_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                        ),
                    ));
                };
                first
            } else {
                if !is_int(idx_val) {
                    return Ok(refuse(
                        &mut trace,
                        "CG-CHOICE-INDEX",
                        format!(
                            "index {} at node {}",
                            serde_json::to_string(idx_val).unwrap_or_default(),
                            current
                                .get("node_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                        ),
                    ));
                }
                let idx = int_val(idx_val);
                if idx < 0 || idx as usize >= choices.len() {
                    return Ok(refuse(
                        &mut trace,
                        "CG-CHOICE-INDEX",
                        format!(
                            "index {} at node {}",
                            idx,
                            current
                                .get("node_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                        ),
                    ));
                }
                let chosen = &choices[idx as usize];
                if let Some(req) = chosen.get("requirement").and_then(Value::as_str)
                    && !eval_expr(preds[req], &state)
                {
                    return Ok(refuse(
                        &mut trace,
                        "CG-CHOICE-LOCKED",
                        format!(
                            "choice {} requirement unmet",
                            chosen
                                .get("choice_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                        ),
                    ));
                }
                chosen
            };
            // traversal effects, in the pinned order (§9.4 step 7)
            let src_char = current
                .get("character_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let pts = chosen.get("points").map(int_val).unwrap_or(0);
            let total = {
                let slot = state.points.entry(src_char.clone()).or_insert(0);
                *slot += pts;
                *slot
            };
            trace.push(json!({
                "type": "choice",
                "node_id": current.get("node_id").and_then(Value::as_str).unwrap_or(""),
                "choice_id": chosen.get("choice_id").and_then(Value::as_str).unwrap_or(""),
                "text": pick_text(chosen.get("text"), language),
                "points": pts,
                "points_character": src_char,
                "points_total": total,
                "target_node": chosen.get("target_node").and_then(Value::as_str).unwrap_or(""),
            }));
            for inv in opt_list(chosen.get("on_traverse")) {
                trace.push(json!({
                    "type": "command",
                    "command_id": inv.get("command_id").and_then(Value::as_str).unwrap_or(""),
                    "args": inv.get("args").cloned().unwrap_or_else(|| json!({})),
                    "via": format!(
                        "choice:{}",
                        chosen.get("choice_id").and_then(Value::as_str).unwrap_or("")
                    ),
                }));
            }
            for f in opt_list(chosen.get("set_flags")) {
                if let Some(name) = f.as_str() {
                    state.flags.insert(name.to_string());
                }
            }
            let target = chosen
                .get("target_node")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            current = nodes[target.as_str()];
            enter_node(current, &mut state, &mut trace, language);
            run_mission_check(missions, &preds, &mut state, &mut trace);
            continue;
        }
        return Ok(refuse(
            &mut trace,
            "CG-SCHEMA",
            "script step has neither choose nor fire_event".to_string(),
        ));
    }
}

fn end_record(reason: &str, current: &Value, state: &WalkState) -> Value {
    let points: Map<String, Value> = state
        .points
        .iter()
        .map(|(k, v)| (k.clone(), json!(v)))
        .collect();
    json!({
        "type": "end",
        "reason": reason,
        "node_id": current.get("node_id").and_then(Value::as_str).unwrap_or(""),
        "points": Value::Object(points),
    })
}

fn enter_node(node: &Value, state: &mut WalkState, trace: &mut Vec<Value>, language: &str) {
    let nid = node
        .get("node_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    for inv in opt_list(node.get("on_enter")) {
        trace.push(json!({
            "type": "command",
            "command_id": inv.get("command_id").and_then(Value::as_str).unwrap_or(""),
            "args": inv.get("args").cloned().unwrap_or_else(|| json!({})),
            "via": format!("node:{nid}"),
        }));
    }
    for f in opt_list(node.get("set_flags")) {
        if let Some(name) = f.as_str() {
            state.flags.insert(name.to_string());
        }
    }
    for p in opt_list(node.get("payloads")) {
        trace.push(json!({
            "type": "payload",
            "node_id": nid,
            "slot_id": p.get("slot_id").and_then(Value::as_str).unwrap_or(""),
            "type_id": p.get("type_id").and_then(Value::as_str).unwrap_or(""),
            "data": p.get("data").cloned().unwrap_or(Value::Null),
        }));
    }
    let anim = node.get("anim").filter(|a| a.is_object());
    let (a_state, a_subs, a_pose) = match anim {
        Some(a) => (
            a.get("state").and_then(Value::as_str).unwrap_or("idle"),
            a.get("sub_states").cloned().unwrap_or_else(|| json!([])),
            a.get("pose_index").cloned().unwrap_or(Value::Null),
        ),
        None => ("idle", json!([]), Value::Null),
    };
    trace.push(json!({
        "type": "node",
        "node_id": nid,
        "speaker": node
            .get("speaker")
            .and_then(Value::as_str)
            .or_else(|| node.get("character_id").and_then(Value::as_str))
            .unwrap_or(""),
        "character_id": node.get("character_id").and_then(Value::as_str).unwrap_or(""),
        "anim": {"state": a_state, "sub_states": a_subs, "pose_index": a_pose},
        "text": pick_text(node.get("text"), language),
    }));
}

fn run_mission_check(
    missions: &[Value],
    preds: &BTreeMap<String, &Value>,
    state: &mut WalkState,
    trace: &mut Vec<Value>,
) {
    for m in missions {
        let mid = m
            .get("mission_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if state.completed_missions.contains(&mid) {
            continue;
        }
        let pid = m
            .get("predicate_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        if eval_expr(preds[pid], state) {
            state.completed_missions.insert(mid.clone());
            trace.push(json!({"type": "mission_complete", "mission_id": mid}));
            for inv in opt_list(m.get("on_complete")) {
                trace.push(json!({
                    "type": "command",
                    "command_id": inv.get("command_id").and_then(Value::as_str).unwrap_or(""),
                    "args": inv.get("args").cloned().unwrap_or_else(|| json!({})),
                    "via": format!("mission:{mid}"),
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_graph() -> Value {
        json!({
            "schema": "conversation-graph/1",
            "spec_version": "1.0",
            "graph_id": "synthetic-unit",
            "channel": "texting",
            "entry_node": "n1",
            "characters": [{"character_id": "c_a"}],
            "predicates": [],
            "payload_types": [],
            "commands_declared": [],
            "nodes": [
                {"node_id": "n1", "character_id": "c_a", "is_end": true,
                 "text": {"en": "synthetic"}}
            ]
        })
    }

    #[test]
    fn minimal_graph_validates_and_walks_to_end_node() {
        let g = minimal_graph();
        assert!(validate(&g).is_empty());
        let trace = walk(&g, &[], "en", DEFAULT_MAX_STEPS).unwrap();
        assert_eq!(trace.len(), 2);
        assert_eq!(trace[1]["reason"], "end_node");
        // twin-run determinism at module level
        let again = walk(&g, &[], "en", DEFAULT_MAX_STEPS).unwrap();
        assert_eq!(canonical_dumps(&json!(trace)), canonical_dumps(&json!(again)));
    }

    #[test]
    fn canonical_serialisation_sorts_keys_and_indents() {
        let v = json!({"b": 1, "a": {"d": [1, 2], "c": null}});
        assert_eq!(
            canonical_dumps(&v),
            "{\n  \"a\": {\n    \"c\": null,\n    \"d\": [\n      1,\n      2\n    ]\n  },\n  \"b\": 1\n}\n"
        );
    }

    #[test]
    fn floats_and_bools_in_integer_positions_are_refused() {
        let mut g = minimal_graph();
        g["nodes"][0]["choices"] = json!([{
            "choice_id": "c1", "points": 1.5, "target_node": "n1"
        }]);
        let errs = validate(&g);
        assert_eq!(errs[0].code, "CG-SCHEMA");
    }

    #[test]
    fn unknown_channel_is_refused_with_spec_code() {
        let mut g = minimal_graph();
        g["channel"] = json!("carrier_pigeon");
        let errs = validate(&g);
        assert_eq!(errs[0].code, "CG-CHANNEL-UNKNOWN");
    }
}
