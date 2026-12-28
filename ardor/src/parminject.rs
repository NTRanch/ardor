//! Group 27: param-inject drive-profile authoring
//! (param-inject/1, 2026-12-28).
//!
//! Ardor is an authoring surface, not a runtime: it hosts no
//! WebSocket endpoint, drives no model, and carries no event
//! channel. Its leg of the estate parameter-injection contract
//! (hatch `param-inject-1.md`, VTuber grill item 1) is therefore
//! the authoring leg, in the group-26 pattern — pure,
//! deterministic, bounded, no store state, no decide() gate:
//!
//! - `drive_profile_author` authors a drive profile: the plugin
//!   manifest (name + developer), the granted capability set,
//!   and the plugin's custom parameter definitions, validated
//!   rule-for-rule against the spec's registry (the fixed
//!   `estate-faceparams/1` built-ins, the custom name/range/
//!   default rules, the 300 global / 100 per-plugin caps), plus
//!   an optional declared injection sample checked against §5
//!   semantics (set/add modes, weight in 0..=1, the 1000 ms
//!   watchdog, values clamped to range). The returned profile
//!   is the validated artefact a game/app consumes.
//! - `drive_profile_validate` validates a whole profile
//!   document against the same rules, with the spec's named
//!   refusals, and returns the resolved default vector in
//!   `estate-faceparams/1` shape (an id -> value map).
//!
//! Refusals carry the spec's own errorIDs as domain codes:
//! `parameter_invalid`, `parameter_exists`,
//! `parameter_cap_exceeded`, `parameter_unknown`,
//! `weight_out_of_range`, `permission_denied`. The runtime
//! refusals that need a live session (`not_authenticated`,
//! `auth_token_invalid`, `unknown_message_type`,
//! `malformed_request`) do not apply to an authoring surface
//! and are not minted here. §6 events likewise do not apply:
//! ardor has no event channel to subscribe to, and none is
//! grown speculatively — a profile may still *declare* the
//! `subscribe_events` capability for its consuming host.

use serde_json::{Map, Value, json};

use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

/// The fixed `estate-faceparams/1` built-in set:
/// (id, min, max, default). Spec §4 — fixed, never editable.
pub const BUILTINS: [(&str, f64, f64, f64); 11] = [
    ("ParamAngleX", -30.0, 30.0, 0.0),
    ("ParamAngleY", -30.0, 30.0, 0.0),
    ("ParamAngleZ", -30.0, 30.0, 0.0),
    ("ParamEyeLOpen", 0.0, 1.0, 1.0),
    ("ParamEyeROpen", 0.0, 1.0, 1.0),
    ("ParamEyeBallX", -1.0, 1.0, 0.0),
    ("ParamEyeBallY", -1.0, 1.0, 0.0),
    ("ParamBrowLY", -1.0, 1.0, 0.0),
    ("ParamBrowRY", -1.0, 1.0, 0.0),
    ("ParamMouthOpenY", 0.0, 1.0, 0.0),
    ("ParamMouthForm", -1.0, 1.0, 0.0),
];

/// Spec §4 caps: 300 custom parameters global, 100 per plugin.
pub const GLOBAL_CAP: usize = 300;
pub const PER_PLUGIN_CAP: usize = 100;
/// Spec §5: a contribution expires 1000 ms after receipt.
pub const WATCHDOG_MS: u64 = 1000;

/// The §2 capability names a profile may declare.
pub const CAPABILITIES: [&str; 3] = ["create_parameters", "inject_parameters", "subscribe_events"];

fn params(message: impl Into<String>) -> ToolFailure {
    ToolFailure::params(message)
}

fn domain(code: impl Into<String>, message: impl Into<String>) -> ToolFailure {
    ToolFailure::domain(code, message)
}

fn obj(args: &Value) -> R<Map<String, Value>> {
    args.as_object()
        .cloned()
        .ok_or_else(|| params("arguments must be a JSON object"))
}

fn req<'a>(map: &'a Map<String, Value>, key: &str, what: &str) -> R<&'a Value> {
    map.get(key)
        .ok_or_else(|| params(format!("{what}: missing field '{key}'")))
}

fn strict_keys(map: &Map<String, Value>, allowed: &[&str], what: &str) -> R<()> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(domain(
                "parameter_invalid",
                format!("{what}: unknown field '{key}'"),
            ));
        }
    }
    Ok(())
}

fn as_obj<'a>(v: &'a Value, what: &str) -> R<&'a Map<String, Value>> {
    v.as_object()
        .ok_or_else(|| params(format!("{what} must be a JSON object")))
}

fn req_str(map: &Map<String, Value>, key: &str, what: &str) -> R<String> {
    match req(map, key, what)?.as_str() {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(params(format!(
            "{what}: field '{key}' must be a non-empty string"
        ))),
    }
}

fn req_f64(map: &Map<String, Value>, key: &str, what: &str) -> R<f64> {
    match req(map, key, what)?.as_f64() {
        Some(n) => Ok(n),
        None => Err(params(format!("{what}: field '{key}' must be a number"))),
    }
}

/// Spec §4 custom-name rule: `[A-Za-z0-9_]{1,64}`.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn builtin(id: &str) -> Option<(f64, f64, f64)> {
    BUILTINS
        .iter()
        .find(|(b, ..)| *b == id)
        .map(|(_, min, max, d)| (*min, *max, *d))
}

/// Validate a capability list: known names only, no duplicates.
/// An unknown capability is a grant the host cannot make, so it
/// refuses `permission_denied` naming it (spec §3).
fn validate_capabilities(v: &Value, what: &str) -> R<Vec<String>> {
    let arr = v
        .as_array()
        .ok_or_else(|| params(format!("{what}: capabilities must be an array")))?;
    let mut out: Vec<String> = Vec::new();
    for c in arr {
        let name = c
            .as_str()
            .ok_or_else(|| params(format!("{what}: capability entries must be strings")))?;
        if !CAPABILITIES.contains(&name) {
            return Err(domain(
                "permission_denied",
                format!("{what}: capability '{name}' is not a param-inject/1 capability"),
            ));
        }
        if out.iter().any(|x| x == name) {
            return Err(domain(
                "parameter_invalid",
                format!("{what}: duplicate capability '{name}'"),
            ));
        }
        out.push(name.to_string());
    }
    Ok(out)
}

/// Validate one custom-parameter entry against §4 and return it
/// normalised. `seen` carries every id already taken (built-ins
/// are pre-loaded by the caller where they count as taken).
fn validate_custom(entry: &Value, seen: &mut Vec<String>, what: &str) -> R<Value> {
    let e = as_obj(entry, what)?;
    strict_keys(
        e,
        &["parameterName", "explanation", "min", "max", "defaultValue"],
        what,
    )?;
    let name = req_str(e, "parameterName", what)?;
    if !valid_name(&name) {
        return Err(domain(
            "parameter_invalid",
            format!("{what}: parameterName '{name}' must match [A-Za-z0-9_]{{1,64}}"),
        ));
    }
    if seen.iter().any(|x| x == &name) {
        return Err(domain(
            "parameter_exists",
            format!("{what}: parameter '{name}' already exists"),
        ));
    }
    let _explanation = req_str(e, "explanation", what)?;
    let min = req_f64(e, "min", what)?;
    let max = req_f64(e, "max", what)?;
    let default = req_f64(e, "defaultValue", what)?;
    if !min.is_finite()
        || !max.is_finite()
        || !default.is_finite()
        || min >= max
        || default < min
        || default > max
    {
        return Err(domain(
            "parameter_invalid",
            format!(
                "{what}: parameter '{name}' needs min < max with defaultValue inside the range (got min={min}, max={max}, defaultValue={default})"
            ),
        ));
    }
    seen.push(name);
    Ok(entry.clone())
}

/// Validate a custom-parameter list under the §4 caps. The
/// global cap is checked before the per-plugin cap so a list
/// past 300 names the global breach; both refuse the same code.
fn validate_customs(list: &Value, what: &str) -> R<Vec<Value>> {
    let arr = list
        .as_array()
        .ok_or_else(|| params(format!("{what}: custom parameters must be an array")))?;
    if arr.len() > GLOBAL_CAP {
        return Err(domain(
            "parameter_cap_exceeded",
            format!(
                "{what}: {} custom parameters exceeds the global cap of {GLOBAL_CAP}",
                arr.len()
            ),
        ));
    }
    if arr.len() > PER_PLUGIN_CAP {
        return Err(domain(
            "parameter_cap_exceeded",
            format!(
                "{what}: {} custom parameters exceeds the per-plugin cap of {PER_PLUGIN_CAP}",
                arr.len()
            ),
        ));
    }
    let mut seen: Vec<String> = BUILTINS.iter().map(|(id, ..)| id.to_string()).collect();
    arr.iter()
        .enumerate()
        .map(|(i, e)| validate_custom(e, &mut seen, &format!("{what} custom parameter {i}")))
        .collect()
}

/// The full registry (built-ins + customs) as id -> (min, max).
fn registry(customs: &[Value]) -> Vec<(String, f64, f64)> {
    let mut out: Vec<(String, f64, f64)> = BUILTINS
        .iter()
        .map(|(id, min, max, _)| (id.to_string(), *min, *max))
        .collect();
    for c in customs {
        out.push((
            c["parameterName"].as_str().unwrap_or_default().to_string(),
            c["min"].as_f64().unwrap_or(0.0),
            c["max"].as_f64().unwrap_or(0.0),
        ));
    }
    out
}

/// Validate a §5 injection block against the registry and
/// return it normalised: weight defaulted to 1.0, values
/// clamped to range (the protocol of record's behaviour).
fn validate_injection(v: &Value, reg: &[(String, f64, f64)], what: &str) -> R<Value> {
    let inj = as_obj(v, what)?;
    strict_keys(inj, &["faceFound", "mode", "values"], what)?;
    let face_found = req(inj, "faceFound", what)?
        .as_bool()
        .ok_or_else(|| params(format!("{what}: field 'faceFound' must be a boolean")))?;
    let mode = req_str(inj, "mode", what)?;
    if mode != "set" && mode != "add" {
        return Err(domain(
            "parameter_invalid",
            format!("{what}: mode must be \"set\" or \"add\", got '{mode}'"),
        ));
    }
    let values = req(inj, "values", what)?
        .as_array()
        .ok_or_else(|| params(format!("{what}: field 'values' must be an array")))?;
    if values.is_empty() || values.len() > reg.len() {
        return Err(params(format!(
            "{what}: values must carry 1..={} entries; got {}",
            reg.len(),
            values.len()
        )));
    }
    let mut out = Vec::new();
    for (i, entry) in values.iter().enumerate() {
        let ewhat = format!("{what} value {i}");
        let e = as_obj(entry, &ewhat)?;
        strict_keys(e, &["id", "value", "weight"], &ewhat)?;
        let id = req_str(e, "id", &ewhat)?;
        let Some(&(_, min, max)) = reg.iter().find(|(rid, ..)| *rid == id) else {
            return Err(domain(
                "parameter_unknown",
                format!(
                    "{ewhat}: unknown parameter '{id}' (the whole request refuses, no partial application)"
                ),
            ));
        };
        let value = req_f64(e, "value", &ewhat)?;
        if !value.is_finite() {
            return Err(domain(
                "parameter_invalid",
                format!("{ewhat}: value for '{id}' must be finite"),
            ));
        }
        let weight = match e.get("weight") {
            None => 1.0,
            Some(w) => w
                .as_f64()
                .ok_or_else(|| params(format!("{ewhat}: field 'weight' must be a number")))?,
        };
        if !(0.0..=1.0).contains(&weight) {
            return Err(domain(
                "weight_out_of_range",
                format!("{ewhat}: weight {weight} for '{id}' is outside 0..=1"),
            ));
        }
        out.push(json!({"id": id, "value": value.clamp(min, max), "weight": weight}));
    }
    Ok(json!({"faceFound": face_found, "mode": mode, "values": out}))
}

/// The resolved default vector in `estate-faceparams/1` shape:
/// an id -> value map over built-ins + customs, at defaults.
fn resolved_defaults(customs: &[Value]) -> Value {
    let mut map = Map::new();
    for (id, _, _, d) in BUILTINS {
        map.insert(id.to_string(), json!(d));
    }
    for c in customs {
        map.insert(
            c["parameterName"].as_str().unwrap_or_default().to_string(),
            c["defaultValue"].clone(),
        );
    }
    Value::Object(map)
}

fn builtin_entries() -> Vec<Value> {
    BUILTINS
        .iter()
        .map(|(id, min, max, d)| {
            json!({"parameterName": id, "min": min, "max": max, "defaultValue": d, "builtin": true})
        })
        .collect()
}

/// Author a param-inject/1 drive profile: plugin manifest,
/// capability set, custom parameter definitions, and an
/// optional declared injection sample — all validated against
/// the spec. Returns the profile artefact plus its census.
pub fn drive_profile_author(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let plugin_name = req_str(&map, "plugin_name", "drive_profile_author")?;
    let plugin_developer = req_str(&map, "plugin_developer", "drive_profile_author")?;
    let capabilities = validate_capabilities(
        req(&map, "capabilities", "drive_profile_author")?,
        "drive_profile_author",
    )?;
    let customs = match map.get("custom_parameters") {
        None => Vec::new(),
        Some(list) => validate_customs(list, "drive_profile_author")?,
    };
    if !customs.is_empty() && !capabilities.iter().any(|c| c == "create_parameters") {
        return Err(domain(
            "permission_denied",
            "drive_profile_author: custom parameters require the create_parameters capability",
        ));
    }
    let injection = match map.get("injection") {
        None => Value::Null,
        Some(inj) => {
            if !capabilities.iter().any(|c| c == "inject_parameters") {
                return Err(domain(
                    "permission_denied",
                    "drive_profile_author: an injection sample requires the inject_parameters capability",
                ));
            }
            validate_injection(inj, &registry(&customs), "drive_profile_author injection")?
        }
    };
    let mut parameters = builtin_entries();
    parameters.extend(customs.iter().cloned());
    let profile = json!({
        "format": "param-inject/1",
        "apiName": "EstateParamInject",
        "apiVersion": "1.0",
        "plugin": {"pluginName": plugin_name, "pluginDeveloper": plugin_developer},
        "capabilities": capabilities,
        "watchdog_ms": WATCHDOG_MS,
        "parameters": parameters,
        "injection": injection,
    });
    Ok(json!({
        "profile": profile,
        "parameter_count": parameters.len(),
        "custom_parameter_count": customs.len(),
        "resolved_defaults": resolved_defaults(&customs),
    }))
}

/// Validate a whole param-inject/1 drive profile against the
/// spec: envelope fields, the fixed built-in set (present,
/// unaltered, exactly once), custom registry rules and caps,
/// the capability set, the 1000 ms watchdog, and any declared
/// injection sample. Returns the census and the resolved
/// default vector in `estate-faceparams/1` shape.
pub fn drive_profile_validate(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let profile = req(&map, "profile", "drive_profile_validate")?;
    let p = as_obj(profile, "drive_profile_validate profile")?;
    strict_keys(
        p,
        &[
            "format",
            "apiName",
            "apiVersion",
            "plugin",
            "capabilities",
            "watchdog_ms",
            "parameters",
            "injection",
        ],
        "profile",
    )?;
    let what = "drive_profile_validate";
    if req_str(p, "format", what)? != "param-inject/1" {
        return Err(domain(
            "parameter_invalid",
            "profile: format must be \"param-inject/1\"",
        ));
    }
    if req_str(p, "apiName", what)? != "EstateParamInject"
        || req_str(p, "apiVersion", what)? != "1.0"
    {
        return Err(domain(
            "parameter_invalid",
            "profile: envelope must be apiName \"EstateParamInject\", apiVersion \"1.0\"",
        ));
    }
    let plugin = as_obj(req(p, "plugin", what)?, "profile plugin")?;
    strict_keys(plugin, &["pluginName", "pluginDeveloper"], "profile plugin")?;
    let _name = req_str(plugin, "pluginName", "profile plugin")?;
    let _dev = req_str(plugin, "pluginDeveloper", "profile plugin")?;
    let capabilities = validate_capabilities(req(p, "capabilities", what)?, what)?;
    let watchdog = req(p, "watchdog_ms", what)?
        .as_u64()
        .ok_or_else(|| params("profile: field 'watchdog_ms' must be a non-negative integer"))?;
    if watchdog != WATCHDOG_MS {
        return Err(domain(
            "parameter_invalid",
            format!(
                "profile: watchdog_ms must be {WATCHDOG_MS} (the 1 Hz watchdog), got {watchdog}"
            ),
        ));
    }
    let entries = req(p, "parameters", what)?
        .as_array()
        .ok_or_else(|| params("profile: field 'parameters' must be an array"))?;
    // Split entries into built-ins (checked fixed, exactly once)
    // and customs (checked by the §4 rules). A repeated id of
    // either kind is a collision.
    let mut seen: Vec<String> = Vec::new();
    let mut custom_values: Vec<Value> = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let ewhat = format!("profile parameter {i}");
        let e = as_obj(entry, &ewhat)?;
        let name = req_str(e, "parameterName", &ewhat)?;
        if seen.iter().any(|x| x == &name) {
            return Err(domain(
                "parameter_exists",
                format!("{ewhat}: parameter '{name}' already exists"),
            ));
        }
        seen.push(name.clone());
        if let Some((min, max, d)) = builtin(&name) {
            strict_keys(
                e,
                &["parameterName", "min", "max", "defaultValue", "builtin"],
                &ewhat,
            )?;
            let (emin, emax, edef) = (
                req_f64(e, "min", &ewhat)?,
                req_f64(e, "max", &ewhat)?,
                req_f64(e, "defaultValue", &ewhat)?,
            );
            if emin != min || emax != max || edef != d {
                return Err(domain(
                    "parameter_invalid",
                    format!(
                        "{ewhat}: built-in '{name}' is fixed at min={min}, max={max}, defaultValue={d}; the profile alters it"
                    ),
                ));
            }
        } else {
            custom_values.push(entry.clone());
        }
    }
    for (id, ..) in BUILTINS {
        if !seen.iter().any(|x| x == id) {
            return Err(domain(
                "parameter_invalid",
                format!(
                    "profile: built-in parameter '{id}' is missing (the built-in set is fixed)"
                ),
            ));
        }
    }
    // Re-run the §4 custom rules over the custom entries alone
    // (name, range, default, caps) with a fresh seen-set.
    let customs_json = Value::Array(custom_values);
    let customs = validate_customs(&customs_json, what)?;
    if !customs.is_empty() && !capabilities.iter().any(|c| c == "create_parameters") {
        return Err(domain(
            "permission_denied",
            "drive_profile_validate: custom parameters require the create_parameters capability",
        ));
    }
    if let Some(inj) = p.get("injection") {
        if !inj.is_null() {
            if !capabilities.iter().any(|c| c == "inject_parameters") {
                return Err(domain(
                    "permission_denied",
                    "drive_profile_validate: an injection sample requires the inject_parameters capability",
                ));
            }
            validate_injection(inj, &registry(&customs), "profile injection")?;
        }
    }
    Ok(json!({
        "valid": true,
        "parameter_count": entries.len(),
        "custom_parameter_count": customs.len(),
        "resolved_defaults": resolved_defaults(&customs),
    }))
}
