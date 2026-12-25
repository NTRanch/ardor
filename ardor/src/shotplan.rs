//! Group 23: the anime production workflow spine — production
//! state (the nine steps with their gate records), the step-3
//! shot table with routes and hold spans, and the step-9
//! review-loop protocol, all as data over server-held
//! production documents (`shotplans/<id>.json` in the store).
//!
//! Production workflow adapted from anime-studio by
//! seeconever (MIT) — mechanisms re-expressed as data, no
//! source text carried. The spine owns no pixels: it plans,
//! accounts, gates, and reviews. Generation stays in the
//! engines under the frozen-spec law.
//!
//! The enforcement the source runbook lacked is state
//! transitions: a step is `Drafted` only when its deliverable
//! exists, a gate step is `Approved` only with a gate record
//! naming the artefact that was shown, and the review loop
//! approves only at round >= 3 with zero Fail and zero NotRun
//! items — a check not run blocks exactly as a check failed.
//! Routing admits only the three estate routes; a foreign
//! route is refused by name (`NoRouteForShot`), never silently
//! substituted.

use serde_json::{Map, Value, json};

use crate::model::is_valid_id;

/// The nine steps, in pipeline order. Gates sit after steps
/// 3 (shots), 4 (keys), and 5 (colour).
pub const STEP_IDS: [&str; 9] = [
    "idea", "script", "shots", "keys", "colour", "motion", "cleanup", "sound", "edit",
];

/// 1-based step numbers that are gates.
pub const GATE_STEPS: [u64; 3] = [3, 4, 5];

/// The only motion routes a shot may declare (SPEC §3). There
/// is no fourth route.
pub const ROUTES: [&str; 3] = ["LayeredCode", "SpecTimeline", "Stage3D"];

/// The review checklist (SPEC §7), by stable item id. Every
/// item is decided every round: Pass, Fail, or NotRun.
pub const CHECKLIST: [&str; 13] = [
    "first_frame_holds",
    "silhouette_reads",
    "fast_on_twos",
    "windup_and_rest",
    "impact_frame",
    "identity_consistent",
    "hands_and_feet",
    "lines_do_not_crawl",
    "single_key_light",
    "mouth_shut_when_silent",
    "cuts_on_beat",
    "no_broken_letters",
    "deliverable_spec_measured",
];

/// Bounds (Tiger Style): productions and their parts are
/// finite, named, and checked at the door.
pub const MAX_SHOTS: usize = 512;
pub const MAX_IDENTITY_BLOCKS: usize = 8;
pub const MAX_FRAMES_PER_SHOT: u64 = 24 * 600;
pub const MAX_FPS: u64 = 240;
pub const MIN_REVIEW_ROUNDS: u64 = 3;
pub const MAX_WEAK: usize = 3;

/// A typed shotplan refusal: a stable code plus a human
/// message, in the store layer's shape.
#[derive(Debug)]
pub struct ShotError {
    pub code: &'static str,
    pub message: String,
}

type R<T> = Result<T, ShotError>;

fn err(code: &'static str, message: impl Into<String>) -> ShotError {
    ShotError {
        code,
        message: message.into(),
    }
}

fn is_hex_colour(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

fn step_state(doc: &Value, step: u64) -> &str {
    doc["steps"][(step - 1) as usize]["state"]
        .as_str()
        .unwrap_or("NotStarted")
}

fn set_step_state(doc: &mut Value, step: u64, state: &str) {
    doc["steps"][(step - 1) as usize]["state"] = json!(state);
}

/// Validate one identity block (SPEC §1): exactly six lines
/// (age/build, hair, eyes, clothes top-to-bottom, one odd
/// detail) and a palette of exactly five `#RRGGBB` colours.
/// The block is carried byte-identical into every generation
/// step; no step may derive identity from a previous step's
/// output.
fn validate_identity_block(block: &Value, index: usize) -> R<Value> {
    let Some(obj) = block.as_object() else {
        return Err(err(
            "identity_block_invalid",
            format!("identity block {index} must be an object with lines and palette"),
        ));
    };
    let lines = obj.get("lines").and_then(Value::as_array);
    match lines {
        Some(lines) if lines.len() == 6 => {
            for (i, line) in lines.iter().enumerate() {
                match line.as_str() {
                    Some(s) if !s.trim().is_empty() => {}
                    _ => {
                        return Err(err(
                            "identity_lines_invalid",
                            format!(
                                "identity block {index} line {} must be a non-empty string",
                                i + 1
                            ),
                        ));
                    }
                }
            }
        }
        _ => {
            return Err(err(
                "identity_lines_invalid",
                format!(
                    "identity block {index} must carry exactly 6 lines (age/build, hair, eyes, clothes, odd detail); got {}",
                    lines.map_or(0, |l| l.len())
                ),
            ));
        }
    }
    let palette = obj.get("palette").and_then(Value::as_array);
    match palette {
        Some(colours) if colours.len() == 5 => {
            for (i, colour) in colours.iter().enumerate() {
                match colour.as_str() {
                    Some(s) if is_hex_colour(s) => {}
                    _ => {
                        return Err(err(
                            "identity_palette_invalid",
                            format!(
                                "identity block {index} palette colour {} must be a #RRGGBB hex colour",
                                i + 1
                            ),
                        ));
                    }
                }
            }
        }
        _ => {
            return Err(err(
                "identity_palette_invalid",
                format!(
                    "identity block {index} must carry exactly 5 palette colours; got {}",
                    palette.map_or(0, |p| p.len())
                ),
            ));
        }
    }
    if let Some(sheet) = obj.get("sheet_ref")
        && !sheet.is_string()
        && !sheet.is_null()
    {
        return Err(err(
            "identity_block_invalid",
            format!("identity block {index} sheet_ref must be a string"),
        ));
    }
    Ok(block.clone())
}

/// Build a fresh production document. `identity` is the array
/// of identity blocks (one per hero, 1..=8).
pub fn new_production(
    id: &str,
    title: &str,
    fps: u64,
    identity: &Value,
    bpm: Option<f64>,
    audio_duration_s: Option<f64>,
) -> R<Value> {
    if fps == 0 || fps > MAX_FPS {
        return Err(err(
            "fps_invalid",
            format!("fps must be in 1..={MAX_FPS}; got {fps}"),
        ));
    }
    let Some(blocks) = identity.as_array() else {
        return Err(err(
            "identity_block_invalid",
            "identity must be an array of identity blocks",
        ));
    };
    if blocks.is_empty() || blocks.len() > MAX_IDENTITY_BLOCKS {
        return Err(err(
            "identity_block_invalid",
            format!(
                "a production carries 1..={MAX_IDENTITY_BLOCKS} identity blocks; got {}",
                blocks.len()
            ),
        ));
    }
    let mut validated = Vec::with_capacity(blocks.len());
    for (i, block) in blocks.iter().enumerate() {
        validated.push(validate_identity_block(block, i)?);
    }
    if let Some(b) = bpm
        && (!b.is_finite() || b <= 0.0)
    {
        return Err(err("sound_grid_invalid", "bpm must be a positive number"));
    }
    if let Some(d) = audio_duration_s
        && (!d.is_finite() || d <= 0.0)
    {
        return Err(err(
            "sound_grid_invalid",
            "audio_duration_s must be a positive number",
        ));
    }
    let steps: Vec<Value> = STEP_IDS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            json!({
                "step": i + 1,
                "id": name,
                "state": "NotStarted",
                "gate": Value::Null,
            })
        })
        .collect();
    Ok(json!({
        "id": id,
        "title": title,
        "fps": fps,
        "identity": validated,
        "sound_grid": {"bpm": bpm, "audio_duration_s": audio_duration_s},
        "steps": steps,
        "gates": [],
        "shots": [],
        "review": {"rounds": 0, "history": []},
        "status": "InProduction",
    }))
}

/// The frame count a shot occupies at the production's fps:
/// `round(seconds * fps)`, checked against the spec bounds.
fn shot_frames(shot_id: &str, seconds: f64, fps: u64) -> R<u64> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err(err(
            "shot_invalid",
            format!("shot {shot_id}: seconds must be a positive number"),
        ));
    }
    let frames = (seconds * fps as f64).round() as u64;
    if frames == 0 || frames > MAX_FRAMES_PER_SHOT {
        return Err(err(
            "shot_invalid",
            format!(
                "shot {shot_id}: {seconds}s at {fps} fps is {frames} frames; a shot carries 1..={MAX_FRAMES_PER_SHOT} frames"
            ),
        ));
    }
    Ok(frames)
}

/// Validate and install the step-3 shot table. Every shot's
/// hold spans must be contiguous from frame 0 and sum exactly
/// to the shot's frame count — checked arithmetically, not by
/// eye. Returns a per-shot accounting summary.
pub fn set_shots(doc: &mut Value, shots: &Value) -> R<Value> {
    if step_state(doc, 3) == "Approved" {
        return Err(err(
            "shots_locked",
            "the shot table is already gated (step 3 approved); it cannot be replaced",
        ));
    }
    let fps = doc["fps"].as_u64().unwrap_or(24);
    let Some(list) = shots.as_array() else {
        return Err(err(
            "shot_invalid",
            "shots must be an array of shot records",
        ));
    };
    if list.len() > MAX_SHOTS {
        return Err(err(
            "shot_invalid",
            format!(
                "a production carries at most {MAX_SHOTS} shots; got {}",
                list.len()
            ),
        ));
    }
    let mut seen: Vec<&str> = Vec::with_capacity(list.len());
    let mut summary = Vec::with_capacity(list.len());
    let mut total_frames: u64 = 0;
    for shot in list {
        let Some(obj) = shot.as_object() else {
            return Err(err("shot_invalid", "each shot must be an object"));
        };
        let Some(id) = obj.get("id").and_then(Value::as_str) else {
            return Err(err("shot_invalid", "each shot requires a string id"));
        };
        if !is_valid_id(id) {
            return Err(err(
                "shot_invalid",
                format!("shot id must be a lowercase slug: {id}"),
            ));
        }
        if seen.contains(&id) {
            return Err(err("shot_invalid", format!("duplicate shot id: {id}")));
        }
        seen.push(id);
        for field in ["size", "camera", "novelty"] {
            match obj.get(field).and_then(Value::as_str) {
                Some(s) if !s.is_empty() => {}
                _ => {
                    return Err(err(
                        "shot_invalid",
                        format!("shot {id}: {field} must be a non-empty string"),
                    ));
                }
            }
        }
        let route = obj.get("route").and_then(Value::as_str).unwrap_or("");
        if !ROUTES.contains(&route) {
            return Err(err(
                "NoRouteForShot",
                format!(
                    "shot {id}: route '{route}' is not an estate route (LayeredCode, SpecTimeline, Stage3D); a shot no route can carry is cut or re-staged at the step-3 gate"
                ),
            ));
        }
        let seconds = obj.get("seconds").and_then(Value::as_f64).unwrap_or(0.0);
        let frames = shot_frames(id, seconds, fps)?;
        if let Some(keys) = obj.get("keys") {
            let Some(keys) = keys.as_array() else {
                return Err(err(
                    "shot_invalid",
                    format!("shot {id}: keys must be an array"),
                ));
            };
            for key in keys {
                let kind = key.get("kind").and_then(Value::as_str).unwrap_or("");
                if !["First", "Extreme", "Last"].contains(&kind) {
                    return Err(err(
                        "shot_invalid",
                        format!(
                            "shot {id}: key kind must be First, Extreme, or Last; got '{kind}'"
                        ),
                    ));
                }
                match key.get("drawing_ref").and_then(Value::as_str) {
                    Some(s) if !s.is_empty() => {}
                    _ => {
                        return Err(err(
                            "shot_invalid",
                            format!("shot {id}: each key requires a drawing_ref"),
                        ));
                    }
                }
            }
        }
        let Some(holds) = obj.get("holds").and_then(Value::as_array) else {
            return Err(err(
                "shot_invalid",
                format!("shot {id}: holds must be an array of hold spans"),
            ));
        };
        if holds.is_empty() {
            return Err(err(
                "hold_sum_mismatch",
                format!(
                    "shot {id}: holds sum to 0 frames but round({seconds}s x {fps} fps) = {frames} frames"
                ),
            ));
        }
        let mut cursor: u64 = 0;
        let mut parts: Vec<String> = Vec::with_capacity(holds.len());
        for span in holds {
            let from = span.get("from_frame").and_then(Value::as_u64);
            let len = span.get("frames").and_then(Value::as_u64);
            let (Some(from), Some(len)) = (from, len) else {
                return Err(err(
                    "shot_invalid",
                    format!("shot {id}: each hold span requires integer from_frame and frames"),
                ));
            };
            if span.get("drawing").and_then(Value::as_u64).is_none() {
                return Err(err(
                    "shot_invalid",
                    format!("shot {id}: each hold span requires an integer drawing"),
                ));
            }
            if len == 0 {
                return Err(err(
                    "shot_invalid",
                    format!("shot {id}: a hold span carries at least 1 frame"),
                ));
            }
            if from != cursor {
                return Err(err(
                    "hold_span_gap",
                    format!(
                        "shot {id}: hold spans must be contiguous from frame 0; span at from_frame {from} follows spans ending at frame {cursor}"
                    ),
                ));
            }
            cursor += len;
            parts.push(len.to_string());
        }
        if cursor != frames {
            return Err(err(
                "hold_sum_mismatch",
                format!(
                    "shot {id}: holds sum to {cursor} frames ({}) but round({seconds}s x {fps} fps) = {frames} frames",
                    parts.join(" + ")
                ),
            ));
        }
        total_frames += frames;
        summary.push(json!({"id": id, "route": route, "frames": frames}));
    }
    doc["shots"] = Value::Array(list.clone());
    if step_state(doc, 3) == "NotStarted" {
        set_step_state(doc, 3, "Drafted");
    }
    Ok(json!({
        "shots": summary,
        "count": summary.len(),
        "total_frames": total_frames,
    }))
}

/// Advance one step (1-based) to Approved, in order. Gate
/// steps (3, 4, 5) require the artefact that was shown and a
/// gate note, and record a gate record; step 9 is the review
/// tool's act alone. No artefact, no advance.
pub fn advance(
    doc: &mut Value,
    step: u64,
    artefact_ref: Option<&str>,
    gate_note: Option<&str>,
    decided_by: Option<&str>,
) -> R<Value> {
    if step == 0 || step > 9 {
        return Err(err(
            "step_invalid",
            format!("step must be in 1..=9; got {step}"),
        ));
    }
    if step == 9 {
        return Err(err(
            "review_only",
            "step 9 (edit) is approved only by the review loop (shotplan_review)",
        ));
    }
    if step_state(doc, step) == "Approved" {
        return Err(err(
            "step_already_approved",
            format!(
                "step {step} ({}) is already approved",
                STEP_IDS[(step - 1) as usize]
            ),
        ));
    }
    for earlier in 1..step {
        if step_state(doc, earlier) != "Approved" {
            return Err(err(
                "step_skip_refused",
                format!(
                    "steps advance in order: step {earlier} ({}) is not approved yet",
                    STEP_IDS[(earlier - 1) as usize]
                ),
            ));
        }
    }
    if step == 3 && doc["shots"].as_array().is_none_or(|s| s.is_empty()) {
        return Err(err(
            "shots_missing",
            "step 3 (shots) cannot advance before the shot table is set (shotplan_shots_set)",
        ));
    }
    let is_gate = GATE_STEPS.contains(&step);
    if is_gate {
        let Some(artefact) = artefact_ref.filter(|s| !s.is_empty()) else {
            return Err(err(
                "gate_artefact_required",
                format!(
                    "step {step} ({}) is a gate: it approves only with the artefact_ref that was shown",
                    STEP_IDS[(step - 1) as usize]
                ),
            ));
        };
        let Some(note) = gate_note.filter(|s| !s.is_empty()) else {
            return Err(err(
                "gate_note_required",
                format!(
                    "step {step} ({}) is a gate: it approves only with a gate_note",
                    STEP_IDS[(step - 1) as usize]
                ),
            ));
        };
        let record = json!({
            "step": step,
            "step_id": STEP_IDS[(step - 1) as usize],
            "artefact": artefact,
            "decided_by": decided_by.unwrap_or("gate"),
            "note": note,
        });
        doc["steps"][(step - 1) as usize]["gate"] = record.clone();
        doc["gates"]
            .as_array_mut()
            .expect("gates is an array")
            .push(record);
    }
    set_step_state(doc, step, "Approved");
    Ok(json!({
        "step": step,
        "step_id": STEP_IDS[(step - 1) as usize],
        "state": "Approved",
        "gate": is_gate,
    }))
}

/// Record one review round (SPEC §6): the 13-item checklist,
/// each item Pass / Fail / NotRun, the weakest things (at most
/// three), and the evidence strip. The production is Approved
/// — and step 9 with it — only when rounds >= 3 and the latest
/// round carries zero Fail and zero NotRun. The answer names
/// every blocking item.
pub fn review(
    doc: &mut Value,
    items: &Value,
    weakest: &Value,
    strip_ref: &str,
    verdict_refs: &Value,
) -> R<Value> {
    if doc["status"].as_str() == Some("Approved") {
        return Err(err(
            "production_already_approved",
            "this production is already Approved; the review loop has exited",
        ));
    }
    for earlier in 1..9 {
        if step_state(doc, earlier) != "Approved" {
            return Err(err(
                "review_step_locked",
                format!(
                    "the review loop runs at step 9: step {earlier} ({}) is not approved yet",
                    STEP_IDS[(earlier - 1) as usize]
                ),
            ));
        }
    }
    if strip_ref.is_empty() {
        return Err(err(
            "review_strip_required",
            "a review round requires its evidence strip (strip_ref)",
        ));
    }
    let Some(items_obj) = items.as_object() else {
        return Err(err(
            "review_item_missing",
            "items must be an object over the 13 checklist items",
        ));
    };
    let mut blocking: Vec<String> = Vec::new();
    let mut recorded = Map::new();
    for item in CHECKLIST {
        let Some(value) = items_obj.get(item) else {
            return Err(err(
                "review_item_missing",
                format!("checklist item {item} has no verdict this round"),
            ));
        };
        let Some(verdict) = value.as_str() else {
            return Err(err(
                "review_verdict_invalid",
                format!("checklist item {item} must be Pass, Fail, or NotRun"),
            ));
        };
        if !["Pass", "Fail", "NotRun"].contains(&verdict) {
            return Err(err(
                "review_verdict_invalid",
                format!("checklist item {item} must be Pass, Fail, or NotRun; got '{verdict}'"),
            ));
        }
        match verdict {
            "Fail" => blocking.push(format!("fail: {item}")),
            "NotRun" => blocking.push(format!("not_run: {item}")),
            _ => {}
        }
        recorded.insert(item.to_string(), json!(verdict));
    }
    let Some(weak_list) = weakest.as_array() else {
        return Err(err(
            "review_weakest_invalid",
            "weakest must be an array of at most 3 strings",
        ));
    };
    if weak_list.len() > MAX_WEAK || weak_list.iter().any(|w| !w.is_string()) {
        return Err(err(
            "review_weakest_invalid",
            format!("weakest must be an array of at most {MAX_WEAK} strings"),
        ));
    }
    if !verdict_refs.is_array() {
        return Err(err(
            "review_verdict_invalid",
            "verdict_refs must be an array of strings",
        ));
    }
    let rounds = doc["review"]["rounds"].as_u64().unwrap_or(0) + 1;
    doc["review"]["rounds"] = json!(rounds);
    doc["review"]["history"]
        .as_array_mut()
        .expect("history is an array")
        .push(json!({
            "round": rounds,
            "items": Value::Object(recorded),
            "weakest": weakest.clone(),
            "strip_ref": strip_ref,
            "verdict_refs": verdict_refs.clone(),
        }));
    if rounds < MIN_REVIEW_ROUNDS {
        blocking.insert(
            0,
            format!("round_count: {rounds} of {MIN_REVIEW_ROUNDS} rounds recorded"),
        );
    }
    let approved = blocking.is_empty();
    if approved {
        doc["status"] = json!("Approved");
        set_step_state(doc, 9, "Approved");
    }
    Ok(json!({
        "round": rounds,
        "status": if approved { "Approved" } else { "InReview" },
        "blocking": blocking,
    }))
}

/// A read view of a production: header, step states, shot
/// accounting, and review state (the create/advance/review
/// answers embed it).
pub fn view(doc: &Value) -> Value {
    json!({
        "production": doc["id"],
        "title": doc["title"],
        "fps": doc["fps"],
        "status": doc["status"],
        "steps": doc["steps"],
        "gates": doc["gates"],
        "shots": doc["shots"].as_array().map_or(0, |s| s.len()),
        "review_rounds": doc["review"]["rounds"],
    })
}
