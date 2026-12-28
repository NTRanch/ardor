//! Group 31: persona-engine authoring (persona/1, 2026-12-28).
//!
//! Ardor is an authoring surface: it authors dialogue text and
//! animation documents, it does not run live voice turns, host a
//! microphone/VAD, or play back speech. Its leg of the Persona
//! Engine take (VTuber grill item 5, ITEM5-SPEC) is therefore
//! the authoring leg, in the group-26/27 pure pattern — no store
//! state, no decide() gate:
//!
//! - `persona_arkit_map`: the A1 ARKit-52 -> VBridger parameter
//!   conversion, so an authored slice can bake a tracked or
//!   keyframed ARKit frame into the 17 estate parameter ids.
//! - `persona_phoneme_bake`: the A2 VBridger phoneme bake —
//!   per-token phoneme strings -> timed mouth-pose frames for an
//!   authored dialogue slice (LipSyncTimeline semantics).
//! - `persona_emotion_spec_author` / `persona_emotion_spec_validate`:
//!   the frozen `persona-emotion/1` spec (SPEC §B) — the closed
//!   17-tag table, hold 3.0 s, neutral revert — whose sha256 over
//!   its canonical bytes is its identity.
//! - `persona_emotion_map`: `[EMOTION:…]` tags in authored
//!   dialogue text -> clean text, clean-text offsets, and timed
//!   (expression, motion_group) events over caller token timings.
//!
//! SPEC §C (voice-turn / VAD / barge-in) is NOT APPLIED here:
//! ardor has no live voice turn to take it (see the lane
//! account). PGD/BVLS solvers and ParamSmoother are not taken.
//! Persona *data* stays eigenstyle's; this group is protocol +
//! mapper only.
//!
//! Refusals are named domain codes, never panics:
//! `arkit_frame_invalid`, `lipsync_invalid`,
//! `persona_spec_invalid`, `persona_emotion_unknown`.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

include!("persona_tables.rs");

fn params(m: impl Into<String>) -> ToolFailure {
    ToolFailure::params(m)
}
fn domain(c: &str, m: impl Into<String>) -> ToolFailure {
    ToolFailure::domain(c, m)
}
fn obj(args: &Value) -> R<Map<String, Value>> {
    args.as_object()
        .cloned()
        .ok_or_else(|| params("arguments must be a JSON object"))
}
fn req<'a>(m: &'a Map<String, Value>, k: &str, what: &str) -> R<&'a Value> {
    m.get(k)
        .ok_or_else(|| params(format!("{what}: missing field '{k}'")))
}
fn f64v(v: &Value, what: &str) -> R<f64> {
    v.as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| params(format!("{what} must be a finite number")))
}

// ---------- A1: ARKit-52 -> VBridger parameters ----------

fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}
fn ease_in(t: f32) -> f32 {
    let t = clamp01(t);
    t * (2.0 - t)
}
fn hermite(s: f32, p0: f32, p1: f32, m0: f32, m1: f32) -> f32 {
    let s2 = s * s;
    let s3 = s2 * s;
    (2.0 * s3 - 3.0 * s2 + 1.0) * p0
        + (s3 - 2.0 * s2 + s) * m0
        + (-2.0 * s3 + 3.0 * s2) * p1
        + (s3 - s2) * m1
}
fn center_weighted(t: f32, lo: f32, hi: f32) -> f32 {
    let t = t.clamp(lo, hi);
    if t <= 0.0 {
        let span = -lo;
        if span < 1e-6 {
            return t;
        }
        hermite((t - lo) / span, lo, 0.0, 0.0, 2.0 * span)
    } else {
        let span = hi;
        if span < 1e-6 {
            return t;
        }
        hermite(t / span, 0.0, hi, 2.0 * span, 0.0)
    }
}

/// The 17 output ids: (id, min, max, default).
pub const PARAM_IDS: [(&str, f32, f32, f32); 17] = [
    ("ParamMouthOpenY", 0.0, 1.0, 0.0),
    ("ParamJawOpen", 0.0, 1.0, 0.0),
    ("ParamMouthForm", -1.0, 1.0, 0.0),
    ("ParamMouthShrug", 0.0, 1.0, 0.0),
    ("ParamMouthFunnel", 0.0, 1.0, 0.0),
    ("ParamMouthPuckerWiden", -1.0, 1.0, 0.0),
    ("ParamMouthPressLipOpen", -1.3, 1.3, 0.0),
    ("ParamMouthX", -1.0, 1.0, 0.0),
    ("ParamCheekPuffC", 0.0, 1.0, 0.0),
    ("ParamEyeLOpen", 0.0, 2.0, 1.0),
    ("ParamEyeROpen", 0.0, 2.0, 1.0),
    ("ParamEyeSquintL", 0.0, 1.0, 0.0),
    ("ParamEyeSquintR", 0.0, 1.0, 0.0),
    ("ParamBrowLY", -1.0, 1.0, 0.0),
    ("ParamBrowRY", -1.0, 1.0, 0.0),
    ("ParamBrowInnerUp", 0.0, 1.0, 0.0),
    ("ParamCheek", 0.0, 1.0, 0.0),
];

/// Map one 52-weight ARKit frame to the 17 parameters (SPEC §A1
/// formulas verbatim, f32). Wrong length / non-finite is a
/// named refusal.
pub fn arkit_map(weights: &[f32]) -> Result<Vec<(String, f32)>, ToolFailure> {
    if weights.len() != 52 {
        return Err(domain(
            "arkit_frame_invalid",
            format!(
                "ARKit frame needs exactly 52 weights, got {}",
                weights.len()
            ),
        ));
    }
    if weights.iter().any(|w| !w.is_finite()) {
        return Err(domain(
            "arkit_frame_invalid",
            "ARKit weights must be finite numbers",
        ));
    }
    let w = |i: usize| weights[i];
    let jaw = ease_in(clamp01(w(17)));
    let open_y = ease_in(clamp01(
        (w(17) - w(18)) - (w(32) + w(31)) * 0.2 + w(19) * 0.2,
    ));
    let form = ((2.0 - w(25) - w(26) - w(20) + w(24) + w(23) + (w(27) + w(28)) / 2.0) / 4.0)
        .clamp(-1.0, 1.0);
    let funnel = clamp01(w(19) - w(17) * 0.2);
    let press = center_weighted(
        ((w(40) + w(39) + w(38) + w(37)) / 1.8 - (w(31) + w(32))).clamp(-1.3, 1.3),
        -1.3,
        1.3,
    );
    let pucker = ((w(28) + w(27)) * 2.0 - w(20)).clamp(-1.0, 1.0);
    let mouth_x = ((w(21) - w(22)) + (w(23) - w(24))).clamp(-1.0, 1.0);
    let shrug = clamp01((w(34) + w(33) + w(36) + w(35)) / 4.0);
    let cheek_puff = clamp01(w(46));
    let eye_l = ((0.5 - w(0) * 0.8 + w(6) * 0.8) * 2.0).clamp(0.0, 2.0);
    let eye_r = ((0.5 - w(7) * 0.8 + w(13) * 0.8) * 2.0).clamp(0.0, 2.0);
    let brow_l = ((w(44) - w(41)) + (w(22) - w(21)) / 8.0).clamp(-1.0, 1.0);
    let brow_r = ((w(45) - w(42)) + (w(21) - w(22)) / 8.0).clamp(-1.0, 1.0);
    let vals = [
        open_y,
        jaw,
        form,
        shrug,
        funnel,
        pucker,
        press,
        mouth_x,
        cheek_puff,
        eye_l,
        eye_r,
        clamp01(w(5)),
        clamp01(w(12)),
        brow_l,
        brow_r,
        clamp01(w(43)),
        clamp01((w(47) + w(48)) / 2.0),
    ];
    Ok(PARAM_IDS
        .iter()
        .zip(vals)
        .map(|((id, ..), v)| (id.to_string(), v))
        .collect())
}

pub fn persona_arkit_map(args: &Value) -> R<Value> {
    let m = obj(args)?;
    let arr = req(&m, "weights", "persona_arkit_map")?
        .as_array()
        .ok_or_else(|| params("persona_arkit_map: 'weights' must be an array"))?;
    let mut weights = Vec::with_capacity(arr.len());
    for v in arr {
        weights.push(f64v(v, "persona_arkit_map: weight")? as f32);
    }
    let mapped = arkit_map(&weights)?;
    let mut p = Map::new();
    for (id, v) in &mapped {
        p.insert(id.clone(), json!(*v as f64));
    }
    let mut ranges = Map::new();
    for (id, lo, hi, d) in PARAM_IDS {
        ranges.insert(id.to_string(), json!({"min": lo, "max": hi, "default": d}));
    }
    Ok(json!({"format": "estate-faceparams/1", "p": p, "params": ranges}))
}

// ---------- A2: phoneme bake ----------

const MOUTH_IDS: [&str; 9] = [
    "ParamMouthOpenY",
    "ParamJawOpen",
    "ParamMouthForm",
    "ParamMouthShrug",
    "ParamMouthFunnel",
    "ParamMouthPuckerWiden",
    "ParamMouthPressLipOpen",
    "ParamMouthX",
    "ParamCheekPuffC",
];

fn pose_for(phoneme: &str) -> [f32; 9] {
    PHONEME_POSES
        .iter()
        .find(|(k, _)| *k == phoneme)
        .map(|(_, p)| *p)
        .unwrap_or([0.0; 9]) // Neutral, the source's fallback
}

/// Split per the source's SplitPhonemes: char by char, skipping
/// the stress marks ˈ ˌ ː. (Chars are Unicode scalar values;
/// the source iterates UTF-16 code units — astral phoneme
/// symbols are not in the 47-key table either way.)
pub fn split_phonemes(s: &str) -> Vec<String> {
    s.chars()
        .filter(|c| !matches!(c, 'ˈ' | 'ˌ' | 'ː'))
        .map(|c| c.to_string())
        .collect()
}

pub fn persona_phoneme_bake(args: &Value) -> R<Value> {
    let m = obj(args)?;
    let tokens = req(&m, "tokens", "persona_phoneme_bake")?
        .as_array()
        .ok_or_else(|| params("persona_phoneme_bake: 'tokens' must be an array"))?;
    if tokens.len() > 4096 {
        return Err(domain(
            "lipsync_invalid",
            "persona_phoneme_bake: token count exceeds 4096",
        ));
    }
    let mut frames: Vec<Value> = Vec::new();
    for (ti, tok) in tokens.iter().enumerate() {
        let t = tok.as_object().ok_or_else(|| {
            params(format!(
                "persona_phoneme_bake: token {ti} must be an object"
            ))
        })?;
        let phonemes_s = match t.get("phonemes") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            _ => continue, // source skips tokens without phonemes
        };
        let (start, end) = match (t.get("start_ts"), t.get("end_ts")) {
            (Some(a), Some(b)) => (f64v(a, "start_ts")?, f64v(b, "end_ts")?),
            _ => continue, // source skips tokens without timings
        };
        if end < start {
            return Err(domain(
                "lipsync_invalid",
                format!("persona_phoneme_bake: token {ti} end_ts {end} precedes start_ts {start}"),
            ));
        }
        let phonemes = split_phonemes(&phonemes_s);
        if phonemes.is_empty() {
            continue;
        }
        let step = (end - start) / phonemes.len() as f64;
        for (i, ph) in phonemes.iter().enumerate() {
            let pose = pose_for(ph);
            let mut p = Map::new();
            for (id, v) in MOUTH_IDS.iter().zip(pose) {
                p.insert(id.to_string(), json!(v as f64));
            }
            frames.push(json!({"t": start + i as f64 * step, "phoneme": ph, "p": p}));
        }
    }
    frames.sort_by(|a, b| {
        a["t"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&b["t"].as_f64().unwrap_or(0.0))
    });
    Ok(json!({"format": "estate-faceparams/1", "frames": frames}))
}

// ---------- B: frozen persona-emotion/1 spec ----------

pub const HOLD_SECONDS: f64 = 3.0;
pub const NEUTRAL_EXPRESSION: &str = "neutral";
pub const NEUTRAL_MOTION_GROUP: &str = "Talking";

fn emotion_lookup(tag: &str) -> Option<(&'static str, &'static str)> {
    EMOTION_MAP
        .iter()
        .find(|(t, _, _)| *t == tag)
        .map(|(_, e, g)| (*e, *g))
}

fn spec_value(tags: &[String]) -> Value {
    let table: Vec<Value> = tags
        .iter()
        .map(|t| {
            let (e, g) = emotion_lookup(t).unwrap_or(("", ""));
            json!({"tag": t, "expression": e, "motion_group": g})
        })
        .collect();
    json!({
        "format": "persona-emotion/1",
        "tags": table,
        "hold_seconds": HOLD_SECONDS,
        "neutral": {"expression": NEUTRAL_EXPRESSION, "motion_group": NEUTRAL_MOTION_GROUP},
    })
}

/// Canonical bytes of a spec value: fixed key order, compact
/// separators, strings JSON-escaped. The sha256 over these
/// bytes is the spec's identity.
pub fn spec_canonical(spec: &Value) -> R<String> {
    let m = spec
        .as_object()
        .ok_or_else(|| domain("persona_spec_invalid", "spec must be a JSON object"))?;
    let tags = m
        .get("tags")
        .and_then(Value::as_array)
        .ok_or_else(|| domain("persona_spec_invalid", "spec: 'tags' must be an array"))?;
    let mut parts = Vec::new();
    for t in tags {
        let tm = t
            .as_object()
            .ok_or_else(|| domain("persona_spec_invalid", "spec: tag entries must be objects"))?;
        let get = |k: &str| -> R<String> {
            tm.get(k)
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| {
                    domain(
                        "persona_spec_invalid",
                        format!("spec: tag entry missing '{k}'"),
                    )
                })
        };
        parts.push(format!(
            "{{\"tag\":{},\"expression\":{},\"motion_group\":{}}}",
            serde_json::to_string(&get("tag")?).unwrap_or_default(),
            serde_json::to_string(&get("expression")?).unwrap_or_default(),
            serde_json::to_string(&get("motion_group")?).unwrap_or_default(),
        ));
    }
    let hold = m
        .get("hold_seconds")
        .and_then(Value::as_f64)
        .ok_or_else(|| {
            domain(
                "persona_spec_invalid",
                "spec: 'hold_seconds' must be a number",
            )
        })?;
    Ok(format!(
        "{{\"format\":\"persona-emotion/1\",\"tags\":[{}],\"hold_seconds\":{},\"neutral\":{{\"expression\":\"neutral\",\"motion_group\":\"Talking\"}}}}",
        parts.join(","),
        serde_json::to_string(&hold).unwrap_or_else(|_| "3.0".into()),
    ))
}

pub fn spec_sha256(spec: &Value) -> R<String> {
    let canonical = spec_canonical(spec)?;
    Ok(format!("{:x}", Sha256::digest(canonical.as_bytes())))
}

/// Validate a persona-emotion/1 spec against the closed set.
/// Named refusals: bad format, missing fields, hold <= 0,
/// duplicate tag, tag outside the closed set, or a mapping
/// that differs from the frozen table.
pub fn validate_spec(spec: &Value) -> R<Value> {
    let m = spec
        .as_object()
        .ok_or_else(|| domain("persona_spec_invalid", "spec must be a JSON object"))?;
    for k in m.keys() {
        if !["format", "tags", "hold_seconds", "neutral"].contains(&k.as_str()) {
            return Err(domain(
                "persona_spec_invalid",
                format!("spec: unknown field '{k}'"),
            ));
        }
    }
    if m.get("format").and_then(Value::as_str) != Some("persona-emotion/1") {
        return Err(domain(
            "persona_spec_invalid",
            "spec: format must be 'persona-emotion/1'",
        ));
    }
    let hold = m
        .get("hold_seconds")
        .and_then(Value::as_f64)
        .filter(|h| h.is_finite())
        .ok_or_else(|| {
            domain(
                "persona_spec_invalid",
                "spec: 'hold_seconds' must be a number",
            )
        })?;
    if hold <= 0.0 {
        return Err(domain(
            "persona_spec_invalid",
            format!("spec: hold_seconds must be > 0, got {hold}"),
        ));
    }
    let neutral = m
        .get("neutral")
        .and_then(Value::as_object)
        .ok_or_else(|| domain("persona_spec_invalid", "spec: 'neutral' must be an object"))?;
    if neutral.get("expression").and_then(Value::as_str) != Some(NEUTRAL_EXPRESSION)
        || neutral.get("motion_group").and_then(Value::as_str) != Some(NEUTRAL_MOTION_GROUP)
    {
        return Err(domain(
            "persona_spec_invalid",
            "spec: neutral must be expression 'neutral', motion_group 'Talking'",
        ));
    }
    let tags = m
        .get("tags")
        .and_then(Value::as_array)
        .ok_or_else(|| domain("persona_spec_invalid", "spec: 'tags' must be an array"))?;
    if tags.is_empty() {
        return Err(domain(
            "persona_spec_invalid",
            "spec: 'tags' must not be empty",
        ));
    }
    let mut seen: Vec<String> = Vec::new();
    for t in tags {
        let tm = t
            .as_object()
            .ok_or_else(|| domain("persona_spec_invalid", "spec: tag entries must be objects"))?;
        let tag = tm
            .get("tag")
            .and_then(Value::as_str)
            .ok_or_else(|| domain("persona_spec_invalid", "spec: tag entry missing 'tag'"))?;
        if seen.iter().any(|s| s == tag) {
            return Err(domain(
                "persona_spec_invalid",
                format!("spec: duplicate tag '{tag}'"),
            ));
        }
        seen.push(tag.to_string());
        let (e, g) = emotion_lookup(tag).ok_or_else(|| {
            domain(
                "persona_spec_invalid",
                format!("spec: tag '{tag}' is not in the closed persona-emotion/1 set"),
            )
        })?;
        if tm.get("expression").and_then(Value::as_str) != Some(e)
            || tm.get("motion_group").and_then(Value::as_str) != Some(g)
        {
            return Err(domain(
                "persona_spec_invalid",
                format!("spec: tag '{tag}' must map to expression '{e}', motion_group '{g}'"),
            ));
        }
    }
    Ok(json!({
        "format": "persona-emotion/1",
        "tag_count": seen.len(),
        "hold_seconds": hold,
        "sha256": spec_sha256(spec)?,
    }))
}

pub fn persona_emotion_spec_author(args: &Value) -> R<Value> {
    let m = obj(args)?;
    let mut tags: Vec<String> = EMOTION_MAP.iter().map(|(t, _, _)| t.to_string()).collect();
    if let Some(sel) = m.get("tags") {
        let arr = sel
            .as_array()
            .ok_or_else(|| params("persona_emotion_spec_author: 'tags' must be an array"))?;
        tags.clear();
        for v in arr {
            let t = v.as_str().ok_or_else(|| {
                params("persona_emotion_spec_author: tag entries must be strings")
            })?;
            if tags.iter().any(|x| x == t) {
                return Err(domain(
                    "persona_spec_invalid",
                    format!("spec: duplicate tag '{t}'"),
                ));
            }
            tags.push(t.to_string());
        }
    }
    let spec = spec_value(&tags);
    let verdict = validate_spec(&spec)?;
    Ok(json!({"spec": spec, "sha256": verdict["sha256"], "tag_count": verdict["tag_count"]}))
}

pub fn persona_emotion_spec_validate(args: &Value) -> R<Value> {
    let m = obj(args)?;
    let spec = req(&m, "spec", "persona_emotion_spec_validate")?;
    // A malformed-JSON spec arrives as a string: parse it here so
    // the refusal names the JSON fault, per the adversarial gate.
    let parsed;
    let spec = if let Some(s) = spec.as_str() {
        parsed = serde_json::from_str(s)
            .map_err(|e| domain("persona_spec_invalid", format!("spec: malformed JSON: {e}")))?;
        &parsed
    } else {
        spec
    };
    validate_spec(spec)
}

// ---------- B: [EMOTION:…] extraction + timing ----------

/// Extract tags: returns (clean_text, markers, warnings).
/// Offsets are character offsets in the cleaned text (Rust
/// `chars` count; the source counts UTF-16 units — identical
/// for BMP text, which authored dialogue is in practice).
pub fn extract_emotions(text: &str) -> (String, Vec<(usize, String)>, Vec<String>) {
    let mut clean = String::new();
    let mut markers = Vec::new();
    let mut warnings = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[EMOTION:") {
        clean.push_str(&rest[..start]);
        let after = &rest[start + "[EMOTION:".len()..];
        match after.find(']') {
            Some(end) => {
                let value = &after[..end];
                if value.trim().is_empty() {
                    warnings.push(format!(
                        "empty emotion tag at clean offset {} skipped",
                        clean.chars().count()
                    ));
                } else {
                    markers.push((clean.chars().count(), value.to_string()));
                }
                rest = &after[end + 1..];
            }
            None => {
                // Unterminated tag: not a tag — keep the text.
                clean.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
    }
    clean.push_str(rest);
    (clean, markers, warnings)
}

pub fn persona_emotion_map(args: &Value) -> R<Value> {
    let m = obj(args)?;
    let text = req(&m, "text", "persona_emotion_map")?
        .as_str()
        .ok_or_else(|| params("persona_emotion_map: 'text' must be a string"))?;
    let (clean, markers, warnings) = extract_emotions(text);
    for (_, tag) in &markers {
        if emotion_lookup(tag).is_none() {
            return Err(domain(
                "persona_emotion_unknown",
                format!("unknown emotion tag '{tag}' is not in the closed persona-emotion/1 set"),
            ));
        }
    }
    // Timing resolution over segments with a running cursor
    // (source PostProcess semantics).
    let mut timed: Vec<Value> = Vec::new();
    let mut unfired: Vec<Value> = Vec::new();
    if let Some(segs) = m.get("segments") {
        let segs = segs
            .as_array()
            .ok_or_else(|| params("persona_emotion_map: 'segments' must be an array"))?;
        let mut cursor: usize = 0;
        let mut idx = 0usize;
        for seg in segs {
            let tokens = seg
                .as_object()
                .and_then(|s| s.get("tokens"))
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    params("persona_emotion_map: each segment needs a 'tokens' array")
                })?;
            while idx < markers.len() && markers[idx].0 < cursor {
                idx += 1;
            }
            if idx >= markers.len() {
                break;
            }
            for tok in tokens {
                let tm = tok
                    .as_object()
                    .ok_or_else(|| params("persona_emotion_map: token entries must be objects"))?;
                let ttext = tm.get("text").and_then(Value::as_str).unwrap_or("");
                let ws = tm.get("whitespace").and_then(Value::as_str).unwrap_or("");
                let start_ts = tm.get("start_ts").and_then(Value::as_f64).unwrap_or(0.0);
                let token_end = cursor + ttext.chars().count() + ws.chars().count();
                while idx < markers.len() && markers[idx].0 < token_end {
                    let (off, tag) = &markers[idx];
                    let (e, g) = emotion_lookup(tag).unwrap_or(("", ""));
                    timed.push(json!({
                        "t": start_ts, "offset": off, "tag": tag,
                        "expression": e, "motion_group": g,
                        "priority": "force",
                    }));
                    idx += 1;
                }
                cursor = token_end;
            }
        }
        for (off, tag) in &markers[idx..] {
            unfired.push(json!({"offset": off, "tag": tag}));
        }
    } else {
        for (off, tag) in &markers {
            unfired.push(json!({"offset": off, "tag": tag}));
        }
    }
    // Hold/revert: an expression holds 3.0 s, then reverts to
    // neutral unless a newer tag has already overridden it.
    let mut events = timed.clone();
    for (i, ev) in timed.iter().enumerate() {
        let t = ev["t"].as_f64().unwrap_or(0.0);
        let next = timed.get(i + 1).and_then(|n| n["t"].as_f64());
        if next.map(|n| n > t + HOLD_SECONDS).unwrap_or(true) {
            events.push(json!({
                "t": t + HOLD_SECONDS, "offset": ev["offset"], "tag": Value::Null,
                "expression": NEUTRAL_EXPRESSION, "motion_group": NEUTRAL_MOTION_GROUP,
                "priority": "normal", "revert": true,
            }));
        }
    }
    events.sort_by(|a, b| {
        a["t"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&b["t"].as_f64().unwrap_or(0.0))
    });
    let marker_json: Vec<Value> = markers
        .iter()
        .map(|(off, tag)| {
            let (e, g) = emotion_lookup(tag).unwrap_or(("", ""));
            json!({"offset": off, "tag": tag, "expression": e, "motion_group": g})
        })
        .collect();
    Ok(json!({
        "clean_text": clean,
        "markers": marker_json,
        "events": events,
        "unfired": unfired,
        "warnings": warnings,
        "hold_seconds": HOLD_SECONDS,
    }))
}
