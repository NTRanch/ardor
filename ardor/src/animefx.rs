//! Group 26: animation-effect authoring (gap B7, 2026-12-27).
//!
//! Ardor could play no part in authoring the effects torogao
//! runs: no jiggle, staging-effect, particle, or postfx surface
//! existed in the tool table. This group authors the four
//! effect documents of record, each validated rule-for-rule
//! against torogao's own loader (the `scene3d_agreement`
//! pattern: ardor's validation pinned to the engine's):
//!
//! - `fx_jiggle_author` — the `torogao-jiggle/1` paramblock
//!   (torogao-render3d `jiggle.rs::JiggleSet::validate`):
//!   damping ratio in (0, 2], response in [0.05, 10] s, mass
//!   proxy > 0, amplitude cap >= 0, unique region names,
//!   non-empty bone lists, unknown fields refused.
//! - `fx_staging_author` — a `game3d/1` staging document
//!   (torogao-game3d `spec.rs::StagingDoc::parse`): the closed
//!   verb set with torogao's strict per-verb field sets,
//!   including the B5 `hitstop` verb `{at, do, ticks}`.
//! - `fx_shake_author` — torogao-segments camera shake data
//!   (`validate.rs`): `shake_intensity` finite and >= 0,
//!   `shake_duration_frames` <= the segment's duration. Shake
//!   is segments camera data, not a game3d verb — game3d's
//!   loader has no shake verb to pin against.
//! - `fx_particles_author` — the `torogao-particles/1` spec
//!   (torogao-particles `spec.rs::ParticleSpec::from_json`):
//!   refusals carry torogao's own codes TG-PART-001..008,
//!   unknown shape kinds (Donut included) are refused by name
//!   (TG-PART-003), and any `extensions` key is refused by
//!   name (TG-PART-004).
//! - `fx_postfx_author` — the torogao-postfx cue stack
//!   (`EffectStack::parse`): one effect per line, named
//!   effects with the title defaults, percent channels in
//!   0..=100. Ardor is stricter than the cue parser in two
//!   named places: unknown parameter keys are refused (the
//!   parser ignores them, which would silently drop a typo),
//!   and negative values for unsigned parameters are refused
//!   (the parser's `as usize` cast would wrap them).
//!
//! All five are READ tools in the group-18 sense: pure,
//! deterministic, bounded, no store state, no decide() gate.
//! The validated document is returned to the author; nothing
//! is persisted. Same inputs -> same outputs, byte for byte.

use serde_json::{Map, Value, json};

use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

pub const MAX_REGIONS: usize = 64;
pub const MAX_STEPS: usize = 10_000;
pub const MAX_CUES: usize = 256;
pub const MAX_KEYS: usize = 1024;
pub const MAX_BURSTS: usize = 1024;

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
                "unknown_field",
                format!("{what}: unknown field '{key}' (the engine loader denies unknown fields)"),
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
        Some(s) => Ok(s.to_string()),
        None => Err(params(format!("{what}: field '{key}' must be a string"))),
    }
}

fn req_f64(map: &Map<String, Value>, key: &str, what: &str) -> R<f64> {
    match req(map, key, what)?.as_f64() {
        Some(n) => Ok(n),
        None => Err(params(format!("{what}: field '{key}' must be a number"))),
    }
}

fn req_u64(map: &Map<String, Value>, key: &str, what: &str) -> R<u64> {
    match req(map, key, what)?.as_u64() {
        Some(n) => Ok(n),
        None => Err(params(format!(
            "{what}: field '{key}' must be a non-negative integer"
        ))),
    }
}

fn num_arr(v: &Value, len: usize, what: &str) -> R<Vec<f64>> {
    let a = v
        .as_array()
        .ok_or_else(|| params(format!("{what} must be an array of {len} numbers")))?;
    if a.len() != len {
        return Err(params(format!("{what} must have exactly {len} numbers")));
    }
    a.iter()
        .map(|x| {
            x.as_f64()
                .ok_or_else(|| params(format!("{what} entries must be numbers")))
        })
        .collect()
}

// ---------- jiggle (torogao-jiggle/1) ----------

/// Author and validate a `torogao-jiggle/1` document from its
/// regions. Returns the document plus each region's derived
/// spring constants (omega = 2pi/response, k = omega^2,
/// c = 2*zeta*omega — the loader's own arithmetic).
pub fn fx_jiggle_author(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let regions = req(&map, "regions", "fx_jiggle_author")?
        .as_array()
        .ok_or_else(|| params("regions must be an array"))?;
    if regions.is_empty() || regions.len() > MAX_REGIONS {
        return Err(params(format!(
            "regions must carry 1..={MAX_REGIONS} entries; got {}",
            regions.len()
        )));
    }
    let mut names: Vec<String> = Vec::new();
    let mut derived = Vec::new();
    for (i, region) in regions.iter().enumerate() {
        let what = format!("region {i}");
        let r = as_obj(region, &what)?;
        strict_keys(
            r,
            &[
                "name",
                "anchor_bone",
                "bones",
                "damping_ratio",
                "response_seconds",
                "mass_proxy",
                "amplitude_cap_m",
            ],
            &what,
        )?;
        let name = req_str(r, "name", &what)?;
        if names.contains(&name) {
            return Err(domain(
                "duplicate_region",
                format!("jiggle: duplicate region {name:?}"),
            ));
        }
        names.push(name.clone());
        let _anchor = req_str(r, "anchor_bone", &what)?;
        let bones = req(r, "bones", &what)?
            .as_array()
            .ok_or_else(|| params(format!("{what}: field 'bones' must be an array")))?;
        if bones.is_empty() {
            return Err(domain(
                "empty_region",
                format!("jiggle: region {name:?} names no bones"),
            ));
        }
        for b in bones {
            if !b.is_string() {
                return Err(params(format!("{what}: bones entries must be strings")));
            }
        }
        let damping = req_f64(r, "damping_ratio", &what)?;
        let response = req_f64(r, "response_seconds", &what)?;
        let mass = req_f64(r, "mass_proxy", &what)?;
        let cap = req_f64(r, "amplitude_cap_m", &what)?;
        // The loader's range checks, in the loader's order.
        let check = |param: &'static str, value: f64, ok: bool| -> R<()> {
            if !value.is_finite() || !ok {
                return Err(domain(
                    "param_out_of_range",
                    format!("jiggle: region {name}: {param} = {value} out of range"),
                ));
            }
            Ok(())
        };
        check(
            "damping_ratio",
            damping,
            (0.0..=2.0).contains(&damping) && damping > 0.0,
        )?;
        check(
            "response_seconds",
            response,
            (0.05..=10.0).contains(&response),
        )?;
        check("mass_proxy", mass, mass > 0.0)?;
        check("amplitude_cap_m", cap, cap >= 0.0)?;
        let omega = 2.0 * std::f64::consts::PI / response;
        derived.push(json!({
            "name": name,
            "omega": omega,
            "stiffness": omega * omega,
            "damping_coefficient": 2.0 * damping * omega,
        }));
    }
    Ok(json!({
        "document": {"format": "torogao-jiggle/1", "regions": regions},
        "derived": derived,
        "region_count": regions.len(),
    }))
}

// ---------- game3d staging (game3d/1, incl. hitstop) ----------

const STAGING_VERBS: &[&str] = &[
    "play",
    "hitbox_on",
    "hitbox_off",
    "camera",
    "spawn",
    "despawn",
    "event",
    "flag",
    "unflag",
    "hitstop",
];

fn staging_step(step: &Value, index: usize) -> R<()> {
    let what = format!("step {index}");
    let s = as_obj(step, &what)?;
    let _at = req_u64(s, "at", &what)?;
    let verb = req_str(s, "do", &what)?;
    let str_field = |key: &str| -> R<String> { req_str(s, key, &what) };
    match verb.as_str() {
        "play" => {
            strict_keys(s, &["at", "do", "target", "state"], &what)?;
            str_field("target")?;
            str_field("state")?;
        }
        "hitbox_on" => {
            strict_keys(s, &["at", "do", "target", "collider", "damage"], &what)?;
            str_field("target")?;
            str_field("collider")?;
            if let Some(d) = s.get("damage")
                && d.as_i64().is_none()
            {
                return Err(params(format!("{what}: field 'damage' must be an integer")));
            }
        }
        "hitbox_off" => {
            strict_keys(s, &["at", "do", "target", "collider"], &what)?;
            str_field("target")?;
            str_field("collider")?;
        }
        "camera" => {
            strict_keys(s, &["at", "do", "keys"], &what)?;
            let keys = req(s, "keys", &what)?
                .as_array()
                .ok_or_else(|| params(format!("{what}: field 'keys' must be an array")))?;
            for (j, kv) in keys.iter().enumerate() {
                let kwhat = format!("{what} key {j}");
                let k = as_obj(kv, &kwhat)?;
                strict_keys(k, &["tick", "pos", "look_at"], &kwhat)?;
                req_u64(k, "tick", &kwhat)?;
                num_arr(req(k, "pos", &kwhat)?, 3, &format!("{kwhat} pos"))?;
                req_str(k, "look_at", &kwhat)?;
            }
        }
        "spawn" | "despawn" => {
            strict_keys(s, &["at", "do", "target"], &what)?;
            str_field("target")?;
        }
        "event" | "flag" | "unflag" => {
            strict_keys(s, &["at", "do", "name"], &what)?;
            str_field("name")?;
        }
        "hitstop" => {
            strict_keys(s, &["at", "do", "ticks"], &what)?;
            req_u64(s, "ticks", &what)?;
        }
        other => {
            return Err(domain(
                "unknown_verb",
                format!(
                    "staging: unknown verb {other:?} (closed set: {})",
                    STAGING_VERBS.join(", ")
                ),
            ));
        }
    }
    Ok(())
}

/// Author and validate a `game3d/1` staging document. Every
/// step is checked against torogao-game3d's strict per-verb
/// field sets; the document is returned exactly as authored.
pub fn fx_staging_author(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let id = req_str(&map, "id", "fx_staging_author")?;
    if id.len() > 128 {
        return Err(domain(
            "id_too_long",
            format!(
                "staging: id is {} bytes; the loader's limit is 128",
                id.len()
            ),
        ));
    }
    let duration = req_u64(&map, "duration_ticks", "fx_staging_author")?;
    let steps = req(&map, "steps", "fx_staging_author")?
        .as_array()
        .ok_or_else(|| params("steps must be an array"))?;
    if steps.len() > MAX_STEPS {
        return Err(domain(
            "over_bound",
            format!(
                "staging: {} steps exceeds the loader's limit of {MAX_STEPS}",
                steps.len()
            ),
        ));
    }
    let mut hitstop_steps = 0u64;
    let mut hitstop_ticks = 0u64;
    for (i, step) in steps.iter().enumerate() {
        staging_step(step, i)?;
        if step["do"].as_str() == Some("hitstop") {
            hitstop_steps += 1;
            hitstop_ticks += step["ticks"].as_u64().unwrap_or(0);
        }
    }
    Ok(json!({
        "document": {
            "format": "game3d/1",
            "kind": "staging",
            "id": id,
            "duration_ticks": duration,
            "steps": steps,
        },
        "step_count": steps.len(),
        "hitstop_steps": hitstop_steps,
        "hitstop_ticks_total": hitstop_ticks,
    }))
}

// ---------- segments camera shake ----------

/// Author torogao-segments camera shake data for one segment:
/// intensity finite and >= 0, duration within the segment.
pub fn fx_shake_author(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let intensity = req_f64(&map, "intensity", "fx_shake_author")?;
    if !intensity.is_finite() || intensity < 0.0 {
        return Err(domain(
            "shake_intensity_invalid",
            format!("segment camera shake_intensity must be finite and >= 0, got {intensity}"),
        ));
    }
    let duration = req_u64(&map, "duration_frames", "fx_shake_author")?;
    let segment = req_u64(&map, "segment_duration_frames", "fx_shake_author")?;
    if duration > segment {
        return Err(domain(
            "shake_duration_exceeds_segment",
            format!("segment camera shake_duration_frames {duration} exceeds duration {segment}"),
        ));
    }
    Ok(json!({
        "camera": {
            "shake_intensity": intensity,
            "shake_duration_frames": duration,
        },
    }))
}

// ---------- particles (torogao-particles/1) ----------

const KNOWN_SHAPES: &[&str] = &["point", "sphere", "hemisphere", "circle", "cone", "box"];

fn part(code: &'static str, message: impl Into<String>) -> ToolFailure {
    ToolFailure::domain(code, message)
}

fn part_strict(map: &Map<String, Value>, allowed: &[&str], what: &str) -> R<()> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(part(
                "TG-PART-008",
                format!("{what}: unknown field '{key}'"),
            ));
        }
    }
    Ok(())
}

fn part_obj<'a>(v: &'a Value, what: &str) -> R<&'a Map<String, Value>> {
    v.as_object()
        .ok_or_else(|| part("TG-PART-008", format!("{what}: expected an object")))
}

fn part_req<'a>(map: &'a Map<String, Value>, key: &str, what: &str) -> R<&'a Value> {
    map.get(key)
        .ok_or_else(|| part("TG-PART-008", format!("{what}: missing field '{key}'")))
}

fn part_f64(map: &Map<String, Value>, key: &str, what: &str) -> R<f64> {
    part_req(map, key, what)?.as_f64().ok_or_else(|| {
        part(
            "TG-PART-008",
            format!("{what}: field '{key}' must be a number"),
        )
    })
}

fn part_opt_f64(map: &Map<String, Value>, key: &str, default: f64, what: &str) -> R<f64> {
    match map.get(key) {
        None => Ok(default),
        Some(v) => v.as_f64().ok_or_else(|| {
            part(
                "TG-PART-008",
                format!("{what}: field '{key}' must be a number"),
            )
        }),
    }
}

fn part_u64(map: &Map<String, Value>, key: &str, what: &str) -> R<u64> {
    part_req(map, key, what)?.as_u64().ok_or_else(|| {
        part(
            "TG-PART-008",
            format!("{what}: field '{key}' must be a non-negative integer"),
        )
    })
}

fn part_arr3(map: &Map<String, Value>, key: &str, default: [f64; 3], what: &str) -> R<[f64; 3]> {
    match map.get(key) {
        None => Ok(default),
        Some(v) => {
            let a = v.as_array().ok_or_else(|| {
                part(
                    "TG-PART-008",
                    format!("{what}: field '{key}' must be [x, y, z]"),
                )
            })?;
            if a.len() != 3 {
                return Err(part(
                    "TG-PART-008",
                    format!("{what}: field '{key}' must have exactly 3 numbers"),
                ));
            }
            let mut out = [0.0; 3];
            for (i, x) in a.iter().enumerate() {
                out[i] = x.as_f64().ok_or_else(|| {
                    part(
                        "TG-PART-008",
                        format!("{what}: field '{key}' entries must be numbers"),
                    )
                })?;
            }
            Ok(out)
        }
    }
}

fn part_arr4(map: &Map<String, Value>, key: &str, default: [f64; 4], what: &str) -> R<[f64; 4]> {
    match map.get(key) {
        None => Ok(default),
        Some(v) => {
            let a = v.as_array().ok_or_else(|| {
                part(
                    "TG-PART-008",
                    format!("{what}: field '{key}' must be [a, b, c, d]"),
                )
            })?;
            if a.len() != 4 {
                return Err(part(
                    "TG-PART-008",
                    format!("{what}: field '{key}' must have exactly 4 numbers"),
                ));
            }
            let mut out = [0.0; 4];
            for (i, x) in a.iter().enumerate() {
                out[i] = x.as_f64().ok_or_else(|| {
                    part(
                        "TG-PART-008",
                        format!("{what}: field '{key}' entries must be numbers"),
                    )
                })?;
            }
            Ok(out)
        }
    }
}

/// A `Range` (Constant / Between) decoded and checked the
/// loader's way: non-finite or inverted is TG-PART-002.
fn part_range(v: &Value, what: &str) -> R<(f64, f64, Value)> {
    let m = part_obj(v, what)?;
    part_strict(m, &["kind", "value", "min", "max"], what)?;
    let kind = part_req(m, "kind", what)?.as_str().ok_or_else(|| {
        part(
            "TG-PART-008",
            format!("{what}: field 'kind' must be a string"),
        )
    })?;
    let (lo, hi, out) = match kind {
        "constant" => {
            let value = part_f64(m, "value", what)?;
            (value, value, json!({"kind": "constant", "value": value}))
        }
        "between" => {
            let min = part_f64(m, "min", what)?;
            let max = part_f64(m, "max", what)?;
            (min, max, json!({"kind": "between", "min": min, "max": max}))
        }
        other => {
            return Err(part(
                "TG-PART-008",
                format!("{what}: unknown range kind '{other}'"),
            ));
        }
    };
    if !lo.is_finite() || !hi.is_finite() || lo > hi {
        return Err(part(
            "TG-PART-002",
            format!("{what}: non-finite or inverted range"),
        ));
    }
    Ok((lo, hi, out))
}

fn part_keys(raw: &Value, what: &str, colour: bool) -> R<usize> {
    let a = raw
        .as_array()
        .ok_or_else(|| part("TG-PART-008", format!("{what}: key list must be an array")))?;
    if a.is_empty() {
        return Err(part(
            "TG-PART-005",
            format!("{what}: key list must not be empty"),
        ));
    }
    if a.len() > MAX_KEYS {
        return Err(part(
            "TG-PART-005",
            format!("{what}: key list exceeds {MAX_KEYS} keys"),
        ));
    }
    let mut prev_t: Option<f64> = None;
    for (i, key) in a.iter().enumerate() {
        let pair = key.as_array().ok_or_else(|| {
            part(
                "TG-PART-008",
                format!("{what}: key {i} must be a [t, value] pair"),
            )
        })?;
        if pair.len() != 2 {
            return Err(part(
                "TG-PART-008",
                format!("{what}: key {i} must be a [t, value] pair"),
            ));
        }
        let t = pair[0].as_f64().ok_or_else(|| {
            part(
                "TG-PART-005",
                format!("{what}: key {i} has t or value out of band"),
            )
        })?;
        let values: Vec<f64> = if colour {
            let rgb = pair[1].as_array().ok_or_else(|| {
                part(
                    "TG-PART-008",
                    format!("{what}: key {i} value must be [r, g, b]"),
                )
            })?;
            if rgb.len() != 3 {
                return Err(part(
                    "TG-PART-008",
                    format!("{what}: key {i} value must be [r, g, b]"),
                ));
            }
            rgb.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
        } else {
            vec![pair[1].as_f64().unwrap_or(f64::NAN)]
        };
        if !t.is_finite() || !(0.0..=1.0).contains(&t) || values.iter().any(|v| !v.is_finite()) {
            return Err(part(
                "TG-PART-005",
                format!("{what}: key {i} has t or value out of band"),
            ));
        }
        if let Some(p) = prev_t
            && t <= p
        {
            return Err(part(
                "TG-PART-005",
                format!("{what}: key times must be strictly increasing"),
            ));
        }
        prev_t = Some(t);
    }
    Ok(a.len())
}

/// Author and validate a `torogao-particles/1` document,
/// mirroring `ParticleSpec::from_json`: named refusals first
/// (shape kind, extensions), then structural decode
/// (TG-PART-008), then the loader's band checks in its order.
/// The returned document carries the loader's defaults filled
/// and the shape direction normalised, exactly as loaded.
pub fn fx_particles_author(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let spec = req(&map, "spec", "fx_particles_author")?;
    let root = part_obj(spec, "spec")?;

    // Named refusals run before structural decode, as in the loader.
    if let Some(kind) = spec.pointer("/shape/geometry/kind").and_then(Value::as_str)
        && !KNOWN_SHAPES.contains(&kind)
    {
        return Err(part(
            "TG-PART-003",
            format!(
                "shape kind '{kind}' is not in the built subset (point/sphere/hemisphere/circle/cone/box)"
            ),
        ));
    }
    if let Some(key) = spec
        .get("extensions")
        .and_then(Value::as_object)
        .and_then(|ext| ext.keys().next())
    {
        return Err(part(
            "TG-PART-004",
            format!(
                "module '{key}' is refused by name: not in the Yusha-proven subset built by torogao-particles/1"
            ),
        ));
    }

    // Structural decode (deny-unknown-fields, per struct).
    part_strict(
        root,
        &[
            "format",
            "name",
            "seed",
            "step_hz",
            "duration_frames",
            "looping",
            "max_particles",
            "emitter",
            "shape",
            "initial",
            "velocity_over_life",
            "size_over_life",
            "color_over_life",
            "sprite",
            "extensions",
        ],
        "spec",
    )?;
    let format = part_req(root, "format", "spec")?.as_str().ok_or_else(|| {
        part(
            "TG-PART-008",
            "spec: field 'format' must be a string".to_string(),
        )
    })?;
    let name = part_req(root, "name", "spec")?.as_str().ok_or_else(|| {
        part(
            "TG-PART-008",
            "spec: field 'name' must be a string".to_string(),
        )
    })?;
    let _seed = part_u64(root, "seed", "spec")?;
    let step_hz = part_u64(root, "step_hz", "spec")?;
    let duration_frames = part_u64(root, "duration_frames", "spec")?;
    let looping = match root.get("looping") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| {
            part(
                "TG-PART-008",
                "spec: field 'looping' must be a boolean".to_string(),
            )
        })?,
    };
    let max_particles = part_u64(root, "max_particles", "spec")?;

    let emitter = part_obj(part_req(root, "emitter", "spec")?, "emitter")?;
    part_strict(emitter, &["position", "rate_per_sec", "bursts"], "emitter")?;
    let emitter_pos = part_arr3(emitter, "position", [0.0, 0.0, 0.0], "emitter")?;
    let rate = part_f64(emitter, "rate_per_sec", "emitter")?;
    let bursts_raw: Vec<Value> = match emitter.get("bursts") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or_else(|| {
                part(
                    "TG-PART-008",
                    "emitter: field 'bursts' must be an array".to_string(),
                )
            })?
            .clone(),
    };
    if bursts_raw.len() > MAX_BURSTS {
        return Err(part(
            "TG-PART-006",
            format!("emitter: {} bursts exceeds {MAX_BURSTS}", bursts_raw.len()),
        ));
    }
    let mut bursts = Vec::new();
    for (i, b) in bursts_raw.iter().enumerate() {
        let bw = format!("burst {i}");
        let bm = part_obj(b, &bw)?;
        part_strict(bm, &["frame", "count"], &bw)?;
        bursts.push(json!({
            "frame": part_u64(bm, "frame", &bw)?,
            "count": part_u64(bm, "count", &bw)?,
        }));
    }

    let shape = part_obj(part_req(root, "shape", "spec")?, "shape")?;
    part_strict(
        shape,
        &[
            "geometry",
            "direction",
            "spread_deg",
            "random_position_amount",
        ],
        "shape",
    )?;
    let geometry = part_obj(part_req(shape, "geometry", "shape")?, "shape.geometry")?;
    let geom_kind = part_req(geometry, "kind", "shape.geometry")?
        .as_str()
        .ok_or_else(|| {
            part(
                "TG-PART-008",
                "shape.geometry: field 'kind' must be a string".to_string(),
            )
        })?;
    let geometry_out = match geom_kind {
        "point" => {
            part_strict(geometry, &["kind"], "shape.geometry")?;
            json!({"kind": "point"})
        }
        "sphere" | "hemisphere" | "circle" => {
            part_strict(geometry, &["kind", "radius"], "shape.geometry")?;
            json!({"kind": geom_kind, "radius": part_f64(geometry, "radius", "shape.geometry")?})
        }
        "cone" => {
            part_strict(
                geometry,
                &["kind", "angle_deg", "radius", "length"],
                "shape.geometry",
            )?;
            json!({
                "kind": "cone",
                "angle_deg": part_f64(geometry, "angle_deg", "shape.geometry")?,
                "radius": part_f64(geometry, "radius", "shape.geometry")?,
                "length": part_f64(geometry, "length", "shape.geometry")?,
            })
        }
        "box" => {
            part_strict(geometry, &["kind", "half_extents"], "shape.geometry")?;
            let he = part_arr3(geometry, "half_extents", [0.0, 0.0, 0.0], "shape.geometry")?;
            json!({"kind": "box", "half_extents": he})
        }
        other => {
            return Err(part(
                "TG-PART-003",
                format!(
                    "shape kind '{other}' is not in the built subset (point/sphere/hemisphere/circle/cone/box)"
                ),
            ));
        }
    };
    let direction = part_arr3(shape, "direction", [0.0, 1.0, 0.0], "shape")?;
    let spread = part_opt_f64(shape, "spread_deg", 0.0, "shape")?;
    let rpa = part_opt_f64(shape, "random_position_amount", 0.0, "shape")?;

    let initial = part_obj(part_req(root, "initial", "spec")?, "initial")?;
    part_strict(
        initial,
        &[
            "lifetime_sec",
            "speed",
            "size",
            "color",
            "gravity_modifier",
            "damping",
        ],
        "initial",
    )?;
    let (life_lo, _, life_out) = part_range(
        part_req(initial, "lifetime_sec", "initial")?,
        "lifetime_sec",
    )?;
    let (speed_lo, _, speed_out) = part_range(part_req(initial, "speed", "initial")?, "speed")?;
    let init_size = part_f64(initial, "size", "initial")?;
    let init_color = part_arr4(initial, "color", [0.0; 4], "initial")?;
    let gravity = part_opt_f64(initial, "gravity_modifier", 0.0, "initial")?;
    let damping = part_opt_f64(initial, "damping", 0.0, "initial")?;

    let velocity_out = match root.get("velocity_over_life") {
        None | Some(Value::Null) => Value::Null,
        Some(v) => {
            let vm = part_obj(v, "velocity_over_life")?;
            part_strict(vm, &["add", "speed_modifier"], "velocity_over_life")?;
            let add = part_arr3(vm, "add", [0.0, 0.0, 0.0], "velocity_over_life")?;
            let sm = part_opt_f64(vm, "speed_modifier", 1.0, "velocity_over_life")?;
            if add.iter().any(|x| !x.is_finite()) || !sm.is_finite() {
                return Err(part(
                    "TG-PART-002",
                    "velocity_over_life must be finite".to_string(),
                ));
            }
            json!({"add": add, "speed_modifier": sm})
        }
    };

    let sprite = part_obj(part_req(root, "sprite", "spec")?, "sprite")?;
    part_strict(sprite, &["name", "uv"], "sprite")?;
    let sprite_name = part_req(sprite, "name", "sprite")?
        .as_str()
        .ok_or_else(|| {
            part(
                "TG-PART-008",
                "sprite: field 'name' must be a string".to_string(),
            )
        })?;
    let sprite_uv = part_arr4(sprite, "uv", [0.0, 0.0, 1.0, 1.0], "sprite")?;

    // Band checks, in the loader's validate() order.
    let bad = |msg: &str| part("TG-PART-002", msg.to_string());
    if format != "torogao-particles/1" {
        return Err(part(
            "TG-PART-001",
            format!("format '{format}' is not torogao-particles/1"),
        ));
    }
    if step_hz == 0 {
        return Err(bad("step_hz must be >= 1"));
    }
    if duration_frames == 0 {
        return Err(bad("duration_frames must be >= 1"));
    }
    if max_particles == 0 {
        return Err(bad("max_particles must be >= 1"));
    }
    if !rate.is_finite() || rate < 0.0 {
        return Err(bad("rate_per_sec must be finite and >= 0"));
    }
    if emitter_pos.iter().any(|v| !v.is_finite()) {
        return Err(bad("emitter position must be finite"));
    }
    for b in &bursts {
        let frame = b["frame"].as_u64().unwrap_or(0);
        let count = b["count"].as_u64().unwrap_or(0);
        if frame >= duration_frames {
            return Err(part(
                "TG-PART-006",
                format!("burst frame {frame} is outside the {duration_frames}-frame cycle"),
            ));
        }
        if count == 0 {
            return Err(part("TG-PART-006", "burst count must be >= 1".to_string()));
        }
    }
    let dlen2 =
        direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2];
    if direction.iter().any(|v| !v.is_finite()) || dlen2 == 0.0 {
        return Err(part(
            "TG-PART-007",
            "shape direction must be finite and non-zero".to_string(),
        ));
    }
    if !(0.0..=180.0).contains(&spread) || !spread.is_finite() {
        return Err(bad("spread_deg must be in [0, 180]"));
    }
    if !(0.0..=1.0).contains(&rpa) {
        return Err(bad("random_position_amount must be in [0, 1]"));
    }
    match geom_kind {
        "sphere" | "hemisphere" | "circle" => {
            let radius = geometry_out["radius"].as_f64().unwrap_or(0.0);
            if !radius.is_finite() || radius < 0.0 {
                return Err(bad("shape radius must be finite and >= 0"));
            }
        }
        "cone" => {
            let angle = geometry_out["angle_deg"].as_f64().unwrap_or(0.0);
            let radius = geometry_out["radius"].as_f64().unwrap_or(0.0);
            let length = geometry_out["length"].as_f64().unwrap_or(0.0);
            if !(0.0..=180.0).contains(&angle)
                || !radius.is_finite()
                || radius < 0.0
                || !length.is_finite()
                || length < 0.0
            {
                return Err(bad("cone angle/radius/length out of band"));
            }
        }
        "box" => {
            let he = geometry_out["half_extents"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if he.iter().any(|v| {
                let x = v.as_f64().unwrap_or(f64::NAN);
                !x.is_finite() || x < 0.0
            }) {
                return Err(bad("box half_extents must be finite and >= 0"));
            }
        }
        _ => {}
    }
    if life_lo <= 0.0 {
        return Err(bad("lifetime_sec must be > 0"));
    }
    if speed_lo < 0.0 {
        return Err(bad("speed must be >= 0"));
    }
    if !init_size.is_finite() || init_size < 0.0 {
        return Err(bad("initial size must be finite and >= 0"));
    }
    if init_color.iter().any(|v| !v.is_finite()) {
        return Err(bad("initial color must be finite"));
    }
    if !gravity.is_finite() || !damping.is_finite() || damping < 0.0 {
        return Err(bad(
            "gravity_modifier must be finite; damping finite and >= 0",
        ));
    }
    let size_keys = match root.get("size_over_life") {
        None | Some(Value::Null) => 0,
        Some(v) => part_keys(v, "size_over_life", false)?,
    };
    let (color_keys, alpha_keys) = match root.get("color_over_life") {
        None | Some(Value::Null) => (0, 0),
        Some(v) => {
            let cm = part_obj(v, "color_over_life")?;
            part_strict(cm, &["color", "alpha"], "color_over_life")?;
            let c = part_keys(
                part_req(cm, "color", "color_over_life")?,
                "color_over_life.color",
                true,
            )?;
            let a = part_keys(
                part_req(cm, "alpha", "color_over_life")?,
                "color_over_life.alpha",
                false,
            )?;
            (c, a)
        }
    };
    if sprite_uv.iter().any(|v| !v.is_finite()) {
        return Err(bad("sprite uv must be finite"));
    }

    // The loader normalises the direction once, at load.
    let len = dlen2.sqrt();
    let direction = [direction[0] / len, direction[1] / len, direction[2] / len];

    let mut document = json!({
        "format": "torogao-particles/1",
        "name": name,
        "seed": _seed,
        "step_hz": step_hz,
        "duration_frames": duration_frames,
        "looping": looping,
        "max_particles": max_particles,
        "emitter": {
            "position": emitter_pos,
            "rate_per_sec": rate,
            "bursts": bursts,
        },
        "shape": {
            "geometry": geometry_out,
            "direction": direction,
            "spread_deg": spread,
            "random_position_amount": rpa,
        },
        "initial": {
            "lifetime_sec": life_out,
            "speed": speed_out,
            "size": init_size,
            "color": init_color,
            "gravity_modifier": gravity,
            "damping": damping,
        },
        "sprite": {"name": sprite_name, "uv": sprite_uv},
    });
    if !velocity_out.is_null() {
        document["velocity_over_life"] = velocity_out;
    }
    if let Some(v) = root.get("size_over_life")
        && !v.is_null()
    {
        document["size_over_life"] = v.clone();
    }
    if let Some(v) = root.get("color_over_life")
        && !v.is_null()
    {
        document["color_over_life"] = v.clone();
    }
    Ok(json!({
        "document": document,
        "census": {
            "bursts": bursts.len(),
            "size_over_life_keys": size_keys,
            "color_over_life_keys": color_keys,
            "alpha_over_life_keys": alpha_keys,
        },
    }))
}

// ---------- postfx cue stack (torogao-postfx) ----------

/// The cue effects and their parameters, with the title
/// defaults of record: (name, [(key, default, kind)]) where
/// kind is "int" (>= 0), "percent" (0..=100), or "byte"
/// (0..=255).
/// One effect's parameter table: (key, default, band kind).
type PostfxParams = &'static [(&'static str, i64, &'static str)];

const POSTFX: &[(&'static str, PostfxParams)] = &[
    ("blur", &[("radius", 2, "int")]),
    ("glitch", &[("seed", 1, "int"), ("max_shift", 6, "int")]),
    ("scanline", &[("darken_milli", 350, "int")]),
    (
        "vignette_noise",
        &[
            ("seed", 1, "int"),
            ("vignette_milli", 450, "int"),
            ("noise_milli", 90, "int"),
        ],
    ),
    ("low_res", &[("factor", 3, "int")]),
    ("noise", &[("seed", 1, "int"), ("percent", 0, "percent")]),
    ("mosaic", &[("percent", 0, "percent")]),
    ("monochrome", &[("percent", 0, "percent")]),
    ("sepia", &[("percent", 0, "percent")]),
    ("nega_posi_reverse", &[("percent", 0, "percent")]),
    ("defocus", &[("percent", 0, "percent")]),
    ("chromatic_aberration", &[("percent", 0, "percent")]),
    ("darkness", &[("percent", 0, "percent")]),
    ("transparency", &[("percent", 0, "percent")]),
    (
        "fill",
        &[
            ("r", 0, "byte"),
            ("g", 0, "byte"),
            ("b", 0, "byte"),
            ("a", 0, "byte"),
        ],
    ),
];

/// Author and validate a torogao-postfx cue stack from cue
/// lines (`name key=value ...`, `#` comments and blank lines
/// ignored, as in the parser). Returns the stack with every
/// parameter explicit, plus the canonical cue text.
pub fn fx_postfx_author(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let lines = req(&map, "lines", "fx_postfx_author")?
        .as_array()
        .ok_or_else(|| params("lines must be an array of cue strings"))?;
    if lines.len() > MAX_CUES {
        return Err(params(format!(
            "lines must carry at most {MAX_CUES} entries; got {}",
            lines.len()
        )));
    }
    let mut stack = Vec::new();
    let mut text_lines: Vec<String> = Vec::new();
    for (i, entry) in lines.iter().enumerate() {
        let raw = entry
            .as_str()
            .ok_or_else(|| params(format!("line {}: cue must be a string", i + 1)))?;
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = |msg: String| domain("postfx_cue_invalid", format!("line {}: {msg}", i + 1));
        let mut parts = line.split_whitespace();
        let name = parts.next().unwrap_or("");
        let Some((_, spec)) = POSTFX.iter().find(|(n, _)| *n == name) else {
            return Err(at(format!("unknown effect '{name}'")));
        };
        let mut given: Vec<(&str, i64)> = Vec::new();
        for p in parts {
            let Some((k, v)) = p.split_once('=') else {
                return Err(at("expected key=value".to_string()));
            };
            if !spec.iter().any(|(key, _, _)| *key == k) {
                return Err(at(format!("unknown parameter '{k}' for effect '{name}'")));
            }
            let value: i64 = v.parse().map_err(|_| at("bad integer".to_string()))?;
            given.push((k, value));
        }
        let mut entry_obj = Map::new();
        entry_obj.insert("name".to_string(), json!(name));
        let mut text = name.to_string();
        for (key, default, kind) in *spec {
            let value = given
                .iter()
                .find(|(k, _)| k == key)
                .map_or(*default, |(_, v)| *v);
            let in_band = match *kind {
                "percent" => (0..=100).contains(&value),
                "byte" => (0..=255).contains(&value),
                _ => value >= 0,
            };
            if !in_band {
                let band = match *kind {
                    "percent" => "percent out of range 0..=100",
                    "byte" => "channel out of range 0..=255",
                    _ => "value must be >= 0",
                };
                return Err(at(band.to_string()));
            }
            entry_obj.insert(key.to_string(), json!(value));
            text.push_str(&format!(" {key}={value}"));
        }
        stack.push(Value::Object(entry_obj));
        text_lines.push(text);
    }
    Ok(json!({
        "stack": stack,
        "cue_text": text_lines.join("\n"),
        "effect_count": stack.len(),
    }))
}
