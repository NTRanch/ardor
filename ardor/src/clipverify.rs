//! Clip verification: the ardor-verify kit, generalized.
//!
//! Freeze check: a frozen clip carries a `freeze.sha256` over
//! its canonical form — the raw clip text with the whole
//! `"freeze":{...}` member removed (span located by a
//! string-aware brace scan; preceding comma, or trailing comma
//! when freeze is the first member) and at most one trailing
//! newline stripped. This is torogao-format's h0
//! canonicalisation; it is the spec of record and is cited, not
//! forked — see MAPPING.md fork F-1. A freeze that does not
//! recompute is a tampered clip, full stop.
//!
//! Bind check: a bind report's twin frames and loop-closure
//! frames must diff at exactly what gates.json claims for the
//! clip (differing px, max channel delta, pixel count) —
//! recomputed from the pixels, never from file identity
//! (rig-lessons L-37).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::pngcodec::pixel_diff;

// ------------------------------------------------------------------
// freeze
// ------------------------------------------------------------------

/// Locate the raw `"freeze":{...}` span in clip text (string-
/// aware brace scan). The span includes the preceding comma, or
/// the trailing comma when freeze is the first member.
pub fn freeze_span(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    // The kit searches for the exact bytes `"freeze":{`.
    let needle = b"\"freeze\":{";
    let key = find_subslice(bytes, needle)?;
    let brace = key + needle.len() - 1;
    let mut depth = 0i64;
    let mut in_str = false;
    let mut esc = false;
    let mut i = brace;
    let end = loop {
        if i >= bytes.len() {
            return None;
        }
        let c = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
        } else if c == b'"' {
            in_str = true;
        } else if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth -= 1;
            if depth == 0 {
                break i + 1;
            }
        }
        i += 1;
    };
    // Span: from the preceding comma (or the key) to the object
    // end (or past a trailing comma when freeze came first).
    let mut start = key;
    let mut j = key;
    while j > 0 {
        j -= 1;
        if !(bytes[j] as char).is_whitespace() {
            break;
        }
    }
    // j now indexes the significant char before the key (or the
    // key itself when the key is at offset 0).
    let mut span_end = end;
    if j < key && bytes[j] == b',' {
        start = j;
    } else {
        // Freeze is the first member: absorb a trailing comma.
        let mut k = end;
        while k < bytes.len() && (bytes[k] as char).is_whitespace() {
            k += 1;
        }
        if k < bytes.len() && bytes[k] == b',' {
            span_end = k + 1;
        }
    }
    Some((start, span_end))
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Recompute a clip's freeze hash from its raw bytes. Returns
/// (recomputed, recorded), or None when the clip carries no
/// verifiable freeze member.
pub fn freeze_recompute(raw: &[u8]) -> Option<(String, String)> {
    let text = std::str::from_utf8(raw).ok()?;
    let (start, end) = freeze_span(text)?;
    let parsed: Value = serde_json::from_str(text).ok()?;
    let recorded = parsed.get("freeze")?.get("sha256")?.as_str()?.to_string();
    let mut canon = String::with_capacity(text.len());
    canon.push_str(&text[..start]);
    canon.push_str(&text[end..]);
    if canon.ends_with('\n') {
        canon.pop();
        if canon.ends_with('\r') {
            canon.pop();
        }
    }
    let recomputed = format!("{:x}", Sha256::digest(canon.as_bytes()));
    Some((recomputed, recorded))
}

/// One file's freeze outcome.
pub struct FreezeOutcome {
    pub path: String,
    /// pass | mismatch | no_freeze | unreadable
    pub status: String,
    pub recomputed: Option<String>,
    pub recorded: Option<String>,
    pub claim_match: Option<bool>,
}

pub fn check_freeze_file(path: &Path, claim: Option<&str>) -> FreezeOutcome {
    let base = FreezeOutcome {
        path: path.to_string_lossy().to_string(),
        status: String::new(),
        recomputed: None,
        recorded: None,
        claim_match: None,
    };
    let raw = match std::fs::read(path) {
        Ok(r) => r,
        Err(_) => {
            return FreezeOutcome {
                status: "unreadable".to_string(),
                ..base
            };
        }
    };
    match freeze_recompute(&raw) {
        None => FreezeOutcome {
            status: "no_freeze".to_string(),
            ..base
        },
        Some((recomputed, recorded)) => {
            let status = if recomputed.eq_ignore_ascii_case(&recorded) {
                "pass"
            } else {
                "mismatch"
            };
            let claim_match = claim.map(|c| recomputed.eq_ignore_ascii_case(c));
            FreezeOutcome {
                status: status.to_string(),
                recomputed: Some(recomputed),
                recorded: Some(recorded),
                claim_match,
                ..base
            }
        }
    }
}

// ------------------------------------------------------------------
// bind
// ------------------------------------------------------------------

struct Gates {
    clips: Value,
}

fn find_gates(dir: &Path) -> Option<Gates> {
    let mut cur = Some(dir);
    for _ in 0..3 {
        let d = cur?;
        let candidate = d.join("gates.json");
        if candidate.is_file() {
            let text = std::fs::read_to_string(&candidate).ok()?;
            let parsed: Value = serde_json::from_str(&text).ok()?;
            return Some(Gates {
                clips: parsed.get("clips").cloned().unwrap_or(Value::Null),
            });
        }
        cur = d.parent();
    }
    None
}

/// One pair check inside a bind report.
pub struct BindCheck {
    pub kind: String, // twin | loop_closure
    /// pass | mismatch | unclaimed | skipped
    pub status: String,
    pub differing: Option<u64>,
    pub pixels: Option<u64>,
    pub max_delta: Option<u32>,
    pub claimed_differing: Option<Value>,
    pub claimed_max_delta: Option<Value>,
    pub note: Option<String>,
}

/// One bind report's outcome.
pub struct BindOutcome {
    pub path: String,
    pub clip: String,
    /// pass | mismatch | no_checks | unreadable
    pub status: String,
    pub checks: Vec<BindCheck>,
}

pub fn check_bind_file(path: &Path) -> BindOutcome {
    let unreadable = |clip: &str| BindOutcome {
        path: path.to_string_lossy().to_string(),
        clip: clip.to_string(),
        status: "unreadable".to_string(),
        checks: Vec::new(),
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return unreadable("?"),
    };
    let report: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return unreadable("?"),
    };
    let clip = report
        .get("clip")
        .and_then(Value::as_str)
        .unwrap_or("?")
        .to_string();
    let renders: Vec<String> = report
        .get("renders")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|r| r.get("file").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let frames_bound: Vec<u64> = report
        .get("frames_bound")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    if report.get("renders").is_none() || report.get("frames_bound").is_none() {
        return unreadable(&clip);
    }
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let gates = find_gates(&dir);
    let claim = gates
        .as_ref()
        .and_then(|g| g.clips.get(&clip))
        .cloned()
        .unwrap_or(Value::Null);
    let by_file: BTreeSet<&str> = renders.iter().map(String::as_str).collect();
    let front = |f: u64| -> Option<PathBuf> {
        let name = format!("bind_f{f:03}_front.png");
        if by_file.contains(name.as_str()) {
            Some(dir.join(name))
        } else {
            None
        }
    };
    let mut pairs: Vec<(String, PathBuf, PathBuf, Value)> = Vec::new();
    let twin_a = renders.iter().find(|f| f.ends_with("_twinA.png"));
    let twin_b = renders.iter().find(|f| f.ends_with("_twinB.png"));
    if let (Some(a), Some(b)) = (twin_a, twin_b) {
        pairs.push((
            "twin".to_string(),
            dir.join(a),
            dir.join(b),
            claim.get("twin").cloned().unwrap_or(Value::Null),
        ));
    }
    if frames_bound.len() >= 2 {
        let (lo, hi) = (frames_bound[0], frames_bound[frames_bound.len() - 1]);
        if lo != hi
            && let (Some(a), Some(b)) = (front(lo), front(hi))
        {
            pairs.push((
                "loop_closure".to_string(),
                a,
                b,
                claim.get("loop_closure").cloned().unwrap_or(Value::Null),
            ));
        }
    }
    let mut checks = Vec::new();
    for (kind, a, b, pair_claim) in pairs {
        let mut check = BindCheck {
            kind,
            status: String::new(),
            differing: None,
            pixels: None,
            max_delta: None,
            claimed_differing: None,
            claimed_max_delta: None,
            note: None,
        };
        if !a.is_file() || !b.is_file() {
            check.status = "skipped".to_string();
            check.note = Some("frames missing on disk".to_string());
            checks.push(check);
            continue;
        }
        let bytes_a = std::fs::read(&a).unwrap_or_default();
        let bytes_b = std::fs::read(&b).unwrap_or_default();
        match pixel_diff(&bytes_a, &bytes_b) {
            Err(e) => {
                check.status = "mismatch".to_string();
                check.note = Some(format!("pixel diff failed: {e}"));
            }
            Ok((differing, pixels, max_delta)) => {
                check.differing = Some(differing);
                check.pixels = Some(pixels);
                check.max_delta = Some(max_delta);
                if pair_claim.is_null() {
                    check.status = "unclaimed".to_string();
                } else {
                    check.claimed_differing = pair_claim.get("differing").cloned();
                    check.claimed_max_delta = pair_claim.get("max_channel_delta").cloned();
                    let ok = check.claimed_differing.as_ref().and_then(Value::as_u64)
                        == Some(differing)
                        && pair_claim
                            .get("max_channel_delta")
                            .and_then(Value::as_u64)
                            .is_none_or(|v| v == max_delta as u64)
                        && pair_claim
                            .get("pixels")
                            .and_then(Value::as_u64)
                            .is_none_or(|v| v == pixels);
                    check.status = if ok { "pass" } else { "mismatch" }.to_string();
                }
            }
        }
        checks.push(check);
    }
    let status = if checks.is_empty() {
        "no_checks"
    } else if checks.iter().any(|c| c.status == "mismatch") {
        "mismatch"
    } else if checks.iter().any(|c| c.status == "pass") {
        "pass"
    } else {
        "no_checks"
    };
    BindOutcome {
        path: path.to_string_lossy().to_string(),
        clip,
        status: status.to_string(),
        checks,
    }
}

// ------------------------------------------------------------------
// target collection + tool payloads
// ------------------------------------------------------------------

/// Expand file/dir arguments into .json targets: directories are
/// walked recursively; explicit files are taken as named.
/// Returns (targets, explicit_file_count).
pub fn collect_targets(paths: &[String]) -> (Vec<PathBuf>, usize) {
    let mut targets: Vec<PathBuf> = Vec::new();
    let mut explicit = 0usize;
    for p in paths {
        let path = PathBuf::from(p);
        if path.is_dir() {
            let mut found = Vec::new();
            collect_json(&path, &mut found);
            found.sort();
            targets.extend(found);
        } else {
            explicit += 1;
            targets.push(path);
        }
    }
    (targets, explicit)
}

fn collect_json(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            collect_json(&entry, out);
        } else if entry.extension().is_some_and(|x| x == "json") {
            out.push(entry);
        }
    }
}

struct Tallies {
    passed: u64,
    mismatched: u64,
    skipped: u64,
    unreadable: u64,
}

impl Tallies {
    fn new() -> Tallies {
        Tallies {
            passed: 0,
            mismatched: 0,
            skipped: 0,
            unreadable: 0,
        }
    }
    fn ok(&self, explicit_files: usize) -> bool {
        self.mismatched == 0 && self.unreadable == 0 && (self.passed > 0 || explicit_files == 0)
    }
    fn json(&self) -> Value {
        json!({
            "passed": self.passed,
            "mismatched": self.mismatched,
            "skipped": self.skipped,
            "unreadable": self.unreadable,
        })
    }
}

/// clip_verify_freeze payload.
pub fn run_freeze(paths: &[String], claim: Option<&str>) -> Value {
    let (targets, explicit) = collect_targets(paths);
    let mut tallies = Tallies::new();
    let mut files = Vec::new();
    for target in &targets {
        let outcome = check_freeze_file(target, claim);
        match outcome.status.as_str() {
            "pass" => tallies.passed += 1,
            "mismatch" => tallies.mismatched += 1,
            "no_freeze" => tallies.skipped += 1,
            _ => tallies.unreadable += 1,
        }
        if let Some(m) = outcome.claim_match {
            if m {
                tallies.passed += 1;
            } else {
                tallies.mismatched += 1;
            }
        }
        files.push(json!({
            "path": outcome.path,
            "status": outcome.status,
            "recomputed": outcome.recomputed,
            "recorded": outcome.recorded,
            "claim_match": outcome.claim_match,
        }));
    }
    json!({
        "files": files,
        "summary": tallies.json(),
        "ok": tallies.ok(explicit),
    })
}

/// clip_verify_bind payload.
pub fn run_bind(paths: &[String]) -> Value {
    let (targets, explicit) = collect_targets(paths);
    let mut tallies = Tallies::new();
    let mut reports = Vec::new();
    for target in &targets {
        if target.file_name().is_some_and(|n| n == "bind_report.json") {
            let outcome = check_bind_file(target);
            if outcome.status == "unreadable" {
                tallies.unreadable += 1;
            } else if outcome.checks.is_empty() {
                tallies.skipped += 1;
            } else {
                for c in &outcome.checks {
                    match c.status.as_str() {
                        "pass" => tallies.passed += 1,
                        "mismatch" => tallies.mismatched += 1,
                        _ => tallies.skipped += 1,
                    }
                }
            }
            reports.push(json!({
                "path": outcome.path,
                "clip": outcome.clip,
                "status": outcome.status,
                "checks": outcome.checks.iter().map(|c| json!({
                    "kind": c.kind,
                    "status": c.status,
                    "differing": c.differing,
                    "pixels": c.pixels,
                    "max_delta": c.max_delta,
                    "claimed_differing": c.claimed_differing,
                    "claimed_max_delta": c.claimed_max_delta,
                    "note": c.note,
                })).collect::<Vec<_>>(),
            }));
        }
    }
    json!({
        "reports": reports,
        "summary": tallies.json(),
        "ok": tallies.ok(explicit),
    })
}

/// clip_verify_corpus payload: freeze over every clip JSON, bind
/// over every bind_report.json, one combined verdict.
pub fn run_corpus(paths: &[String], claim: Option<&str>) -> Value {
    let freeze = run_freeze(paths, claim);
    let bind = run_bind(paths);
    let (fs, bs) = (&freeze["summary"], &bind["summary"]);
    let combined = json!({
        "passed": fs["passed"].as_u64().unwrap_or(0) + bs["passed"].as_u64().unwrap_or(0),
        "mismatched": fs["mismatched"].as_u64().unwrap_or(0) + bs["mismatched"].as_u64().unwrap_or(0),
        "skipped": fs["skipped"].as_u64().unwrap_or(0) + bs["skipped"].as_u64().unwrap_or(0),
        "unreadable": fs["unreadable"].as_u64().unwrap_or(0) + bs["unreadable"].as_u64().unwrap_or(0),
    });
    let ok = freeze["ok"].as_bool().unwrap_or(false) && bind["ok"].as_bool().unwrap_or(false);
    json!({
        "freeze": freeze,
        "bind": bind,
        "summary": combined,
        "ok": ok,
    })
}

// ------------------------------------------------------------------
// faceparams: estate-faceparams/1 EXTENDED take verification
// (VTuber grill item 3, ardor leg)
// ------------------------------------------------------------------
//
// The authoring-side verify surface for the shared contract of
// record (C4-DESIGN amendment 2026-12-28; executable spec
// `facetrack/groups.py` GROUP_SPEC): the header declares the
// flat face `params` plus `groups: [{id, channels:[{id, min,
// max, default}]}]`; frames carry group channels under `g`
// (distinct from flat face `p`; an absent group = block not
// present that frame) and may carry `gestures` events. Every
// defect is named in the report by code and frame; a clean take
// verifies clean. Verify only — no puppet driver, registry, or
// injection host lives here (item 1 covers the host contract).

/// MediaPipe pose landmarks, topology order (groups.py).
const POSE_LANDMARKS: [&str; 33] = [
    "nose",
    "left_eye_inner",
    "left_eye",
    "left_eye_outer",
    "right_eye_inner",
    "right_eye",
    "right_eye_outer",
    "left_ear",
    "right_ear",
    "mouth_left",
    "mouth_right",
    "left_shoulder",
    "right_shoulder",
    "left_elbow",
    "right_elbow",
    "left_wrist",
    "right_wrist",
    "left_pinky",
    "right_pinky",
    "left_index",
    "right_index",
    "left_thumb",
    "right_thumb",
    "left_hip",
    "right_hip",
    "left_knee",
    "right_knee",
    "left_ankle",
    "right_ankle",
    "left_heel",
    "right_heel",
    "left_foot_index",
    "right_foot_index",
];

/// MediaPipe hand landmarks, topology order (groups.py).
const HAND_LANDMARKS: [&str; 21] = [
    "wrist",
    "thumb_cmc",
    "thumb_mcp",
    "thumb_ip",
    "thumb_tip",
    "index_finger_mcp",
    "index_finger_pip",
    "index_finger_dip",
    "index_finger_tip",
    "middle_finger_mcp",
    "middle_finger_pip",
    "middle_finger_dip",
    "middle_finger_tip",
    "ring_finger_mcp",
    "ring_finger_pip",
    "ring_finger_dip",
    "ring_finger_tip",
    "pinky_mcp",
    "pinky_pip",
    "pinky_dip",
    "pinky_tip",
];

/// Gesture Recognizer canned categories that are events. The
/// category "None" is never an event (gesture_none_not_event).
const GESTURE_TYPES: [&str; 7] = [
    "Closed_Fist",
    "Open_Palm",
    "Pointing_Up",
    "Thumb_Down",
    "Thumb_Up",
    "Victory",
    "ILoveYou",
];

fn pascal(snake: &str) -> String {
    snake
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// (group id, channels as (id, min, max, default)) — GROUP_SPEC
/// generated by the one naming rule: PascalCased landmark + "_"
/// + axis; pose X -1..3, Y -1..6, Z -5..5, V 0..1 (pose landmarks
/// are an extrapolated body estimate, not frame coordinates);
/// hands X/Y 0..1, Z -2..2; defaults 0.0.
fn group_spec() -> Vec<(&'static str, Vec<(String, f64, f64, f64)>)> {
    let pose_axes: [(&str, f64, f64); 4] = [
        ("X", -1.0, 3.0),
        ("Y", -1.0, 6.0),
        ("Z", -5.0, 5.0),
        ("V", 0.0, 1.0),
    ];
    let hand_axes: [(&str, f64, f64); 3] = [("X", 0.0, 1.0), ("Y", 0.0, 1.0), ("Z", -2.0, 2.0)];
    let build = |landmarks: &[&str], axes: &[(&str, f64, f64)]| -> Vec<(String, f64, f64, f64)> {
        let mut out = Vec::new();
        for lm in landmarks {
            for (axis, lo, hi) in axes {
                out.push((format!("{}_{axis}", pascal(lm)), *lo, *hi, 0.0));
            }
        }
        out
    };
    vec![
        ("pose", build(&POSE_LANDMARKS, &pose_axes)),
        ("hand_left", build(&HAND_LANDMARKS, &hand_axes)),
        ("hand_right", build(&HAND_LANDMARKS, &hand_axes)),
    ]
}

/// One named defect in a take.
pub struct TakeDefect {
    /// Stable code, e.g. `unknown_group_id`.
    pub code: String,
    /// Frame index `i` when the defect is in a frame, else None.
    pub frame: Option<Value>,
    pub detail: String,
}

impl TakeDefect {
    fn new(code: &str, frame: Option<Value>, detail: impl Into<String>) -> Self {
        TakeDefect {
            code: code.to_string(),
            frame,
            detail: detail.into(),
        }
    }
    fn json(&self) -> Value {
        json!({"code": self.code, "frame": self.frame, "detail": self.detail})
    }
}

/// One take file's verification outcome.
pub struct TakeOutcome {
    pub path: String,
    /// pass | defects | unreadable
    pub status: String,
    pub frames: u64,
    pub defects: Vec<TakeDefect>,
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite())
}

fn spec_entry<'a>(
    spec: &'a [(String, f64, f64, f64)],
    id: &str,
) -> Option<&'a (String, f64, f64, f64)> {
    spec.iter().find(|c| c.0 == id)
}

fn check_spec_entry(
    entry: &Value,
    spec: &(String, f64, f64, f64),
    mismatch_code: &str,
    what: &str,
    defects: &mut Vec<TakeDefect>,
) {
    let (id, lo, hi, default) = spec;
    let got = (
        entry.get("min").and_then(num),
        entry.get("max").and_then(num),
        entry.get("default").and_then(num),
    );
    if got != (Some(*lo), Some(*hi), Some(*default)) {
        defects.push(TakeDefect::new(
            mismatch_code,
            None,
            format!(
                "{what} '{id}': header declares min/max/default {got:?}, spec of record is ({lo}, {hi}, {default})"
            ),
        ));
    }
}

/// Verify one extended take's text. Pure; never panics on
/// malformed input — every problem is a named defect.
pub fn verify_take_text(text: &str) -> (u64, Vec<TakeDefect>) {
    let mut defects: Vec<TakeDefect> = Vec::new();
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(header_line) = lines.next() else {
        defects.push(TakeDefect::new(
            "truncated_frame",
            None,
            "take is empty: no header line",
        ));
        return (0, defects);
    };
    let header: Value = match serde_json::from_str(header_line) {
        Ok(v) => v,
        Err(e) => {
            defects.push(TakeDefect::new(
                "truncated_frame",
                None,
                format!("header line is not valid JSON: {e}"),
            ));
            return (0, defects);
        }
    };
    if header.get("format").and_then(Value::as_str) != Some("estate-faceparams/1") {
        defects.push(TakeDefect::new(
            "header_format_invalid",
            None,
            format!(
                "header format is {:?}, expected \"estate-faceparams/1\"",
                header.get("format")
            ),
        ));
    }
    // Header face params against the fixed 11-id spec of
    // record: declared ids are spec-checked, but completeness
    // is NOT required (Owner ruling 2026-12-28) — a groups-only
    // take declares none, matching the Python, torogao and
    // lumen readers.
    let face_spec: Vec<(String, f64, f64, f64)> = crate::osf::PARAM_SPEC
        .iter()
        .map(|(id, lo, hi, d)| (id.to_string(), *lo as f64, *hi as f64, *d as f64))
        .collect();
    match header.get("params").and_then(Value::as_array) {
        None => defects.push(TakeDefect::new(
            "missing_face_params",
            None,
            "header carries no `params` array",
        )),
        Some(entries) => {
            for entry in entries {
                let Some(id) = entry.get("id").and_then(Value::as_str) else {
                    defects.push(TakeDefect::new(
                        "unknown_face_param",
                        None,
                        format!("header param entry without a string id: {entry}"),
                    ));
                    continue;
                };
                match spec_entry(&face_spec, id) {
                    None => defects.push(TakeDefect::new(
                        "unknown_face_param",
                        None,
                        format!("header param '{id}' is not in the estate-faceparams/1 face set"),
                    )),
                    Some(spec) => check_spec_entry(
                        entry,
                        spec,
                        "face_param_spec_mismatch",
                        "header param",
                        &mut defects,
                    ),
                }
            }
        }
    }
    // Header groups against GROUP_SPEC.
    let groups = group_spec();
    match header.get("groups").and_then(Value::as_array) {
        None => defects.push(TakeDefect::new(
            "missing_group_declaration",
            None,
            "header carries no `groups` array (an extended take declares its groups)",
        )),
        Some(entries) => {
            for entry in entries {
                let Some(gid) = entry.get("id").and_then(Value::as_str) else {
                    defects.push(TakeDefect::new(
                        "unknown_group_id",
                        None,
                        format!("header group entry without a string id: {entry}"),
                    ));
                    continue;
                };
                let Some((_, spec_channels)) = groups.iter().find(|(id, _)| *id == gid) else {
                    defects.push(TakeDefect::new(
                        "unknown_group_id",
                        None,
                        format!("header group '{gid}' is not in GROUP_SPEC"),
                    ));
                    continue;
                };
                let channels = entry
                    .get("channels")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for ch in &channels {
                    let Some(cid) = ch.get("id").and_then(Value::as_str) else {
                        defects.push(TakeDefect::new(
                            "unknown_group_channel",
                            None,
                            format!("header group '{gid}' channel entry without a string id: {ch}"),
                        ));
                        continue;
                    };
                    match spec_entry(spec_channels, cid) {
                        None => defects.push(TakeDefect::new(
                            "unknown_group_channel",
                            None,
                            format!("header group '{gid}' channel '{cid}' is not in GROUP_SPEC"),
                        )),
                        Some(spec) => check_spec_entry(
                            ch,
                            spec,
                            "group_spec_mismatch",
                            &format!("header group '{gid}' channel"),
                            &mut defects,
                        ),
                    }
                }
                for spec in spec_channels {
                    if !channels
                        .iter()
                        .any(|c| c.get("id").and_then(Value::as_str) == Some(spec.0.as_str()))
                    {
                        defects.push(TakeDefect::new(
                            "group_spec_mismatch",
                            None,
                            format!("header group '{gid}' does not declare channel '{}'", spec.0),
                        ));
                    }
                }
            }
            for (gid, _) in &groups {
                if !entries
                    .iter()
                    .any(|e| e.get("id").and_then(Value::as_str) == Some(gid))
                {
                    defects.push(TakeDefect::new(
                        "missing_group_declaration",
                        None,
                        format!("header does not declare group '{gid}'"),
                    ));
                }
            }
        }
    }
    // Frames.
    let mut frames = 0u64;
    for (line_no, line) in lines.enumerate() {
        let frame: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                defects.push(TakeDefect::new(
                    "truncated_frame",
                    Some(json!(line_no + 1)),
                    format!("frame line {} is not valid JSON: {e}", line_no + 2),
                ));
                continue;
            }
        };
        frames += 1;
        let fi = frame.get("i").cloned().unwrap_or(Value::Null);
        let Some(obj) = frame.as_object() else {
            defects.push(TakeDefect::new(
                "malformed_frame",
                Some(fi),
                "frame is not a JSON object",
            ));
            continue;
        };
        if let Some(p) = obj.get("p") {
            match p.as_object() {
                None => defects.push(TakeDefect::new(
                    "malformed_frame",
                    Some(fi.clone()),
                    "frame `p` is not an object",
                )),
                Some(p) => {
                    for (pid, v) in p {
                        match spec_entry(&face_spec, pid) {
                            None => defects.push(TakeDefect::new(
                                "unknown_face_param",
                                Some(fi.clone()),
                                format!("frame p names unknown face param '{pid}'"),
                            )),
                            Some((_, lo, hi, _)) => match num(v) {
                                None => defects.push(TakeDefect::new(
                                    "param_not_numeric",
                                    Some(fi.clone()),
                                    format!("frame p '{pid}' is not a finite number: {v}"),
                                )),
                                Some(n) if n < *lo || n > *hi => defects.push(TakeDefect::new(
                                    "param_out_of_range",
                                    Some(fi.clone()),
                                    format!("frame p '{pid}'={n} outside {lo}..{hi}"),
                                )),
                                _ => {}
                            },
                        }
                    }
                }
            }
        }
        if let Some(g) = obj.get("g") {
            match g.as_object() {
                None => defects.push(TakeDefect::new(
                    "malformed_frame",
                    Some(fi.clone()),
                    "frame `g` is not an object",
                )),
                Some(g) => {
                    for (gid, block) in g {
                        let Some((_, spec_channels)) = groups.iter().find(|(id, _)| id == gid)
                        else {
                            defects.push(TakeDefect::new(
                                "unknown_group_id",
                                Some(fi.clone()),
                                format!("frame g names unknown group '{gid}'"),
                            ));
                            continue;
                        };
                        let Some(block) = block.as_object() else {
                            defects.push(TakeDefect::new(
                                "malformed_frame",
                                Some(fi.clone()),
                                format!("frame g '{gid}' is not an object"),
                            ));
                            continue;
                        };
                        for (cid, v) in block {
                            match spec_entry(spec_channels, cid) {
                                None => defects.push(TakeDefect::new(
                                    "unknown_group_channel",
                                    Some(fi.clone()),
                                    format!("frame g '{gid}' names unknown channel '{cid}'"),
                                )),
                                Some((_, lo, hi, _)) => match num(v) {
                                    None => defects.push(TakeDefect::new(
                                        "group_channel_not_numeric",
                                        Some(fi.clone()),
                                        format!(
                                            "frame g '{gid}/{cid}' is not a finite number: {v}"
                                        ),
                                    )),
                                    Some(n) if n < *lo || n > *hi => defects.push(TakeDefect::new(
                                        "group_channel_out_of_range",
                                        Some(fi.clone()),
                                        format!("frame g '{gid}/{cid}'={n} outside {lo}..{hi}"),
                                    )),
                                    _ => {}
                                },
                            }
                        }
                    }
                }
            }
        }
        if let Some(events) = obj.get("gestures") {
            match events.as_array() {
                None => defects.push(TakeDefect::new(
                    "malformed_frame",
                    Some(fi.clone()),
                    "frame `gestures` is not an array",
                )),
                Some(events) => {
                    for ev in events {
                        match ev.get("type").and_then(Value::as_str) {
                            Some("None") => defects.push(TakeDefect::new(
                                "gesture_none_not_event",
                                Some(fi.clone()),
                                "gesture event type \"None\" is never an event",
                            )),
                            Some(t) if GESTURE_TYPES.contains(&t) => {}
                            other => defects.push(TakeDefect::new(
                                "unknown_gesture_type",
                                Some(fi.clone()),
                                format!(
                                    "gesture event type {other:?} is not in the closed gesture set"
                                ),
                            )),
                        }
                        if !matches!(
                            ev.get("hand").and_then(Value::as_str),
                            Some("L") | Some("R")
                        ) {
                            defects.push(TakeDefect::new(
                                "gesture_unknown_hand",
                                Some(fi.clone()),
                                format!(
                                    "gesture event hand is {:?}, expected \"L\" or \"R\"",
                                    ev.get("hand")
                                ),
                            ));
                        }
                        match ev.get("score").and_then(num) {
                            Some(s) if (0.0..=1.0).contains(&s) => {}
                            other => defects.push(TakeDefect::new(
                                "gesture_score_out_of_range",
                                Some(fi.clone()),
                                format!("gesture event score is {other:?}, expected 0..1"),
                            )),
                        }
                        match ev.get("t").and_then(num) {
                            Some(t) if t >= 0.0 => {}
                            other => defects.push(TakeDefect::new(
                                "gesture_time_invalid",
                                Some(fi.clone()),
                                format!(
                                    "gesture event t is {other:?}, expected a non-negative frame time in seconds"
                                ),
                            )),
                        }
                    }
                }
            }
        }
    }
    (frames, defects)
}

/// Verify one take file on disk.
pub fn check_take_file(path: &Path) -> TakeOutcome {
    let base = TakeOutcome {
        path: path.to_string_lossy().to_string(),
        status: String::new(),
        frames: 0,
        defects: Vec::new(),
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => {
            return TakeOutcome {
                status: "unreadable".to_string(),
                ..base
            };
        }
    };
    let (frames, defects) = verify_take_text(&text);
    TakeOutcome {
        status: if defects.is_empty() {
            "pass"
        } else {
            "defects"
        }
        .to_string(),
        frames,
        defects,
        ..base
    }
}

/// clip_verify_faceparams payload: verify estate-faceparams/1
/// extended takes named directly (JSONL files, not walked —
/// takes are `.jsonl`, outside the corpus walker's `.json` set).
pub fn run_faceparams(paths: &[String]) -> Value {
    let mut files = Vec::new();
    let (mut passed, mut defected, mut unreadable) = (0u64, 0u64, 0u64);
    for p in paths {
        let outcome = check_take_file(Path::new(p));
        match outcome.status.as_str() {
            "pass" => passed += 1,
            "defects" => defected += 1,
            _ => unreadable += 1,
        }
        files.push(json!({
            "path": outcome.path,
            "status": outcome.status,
            "frames": outcome.frames,
            "defects": outcome.defects.iter().map(TakeDefect::json).collect::<Vec<_>>(),
        }));
    }
    json!({
        "files": files,
        "summary": {"passed": passed, "defected": defected, "unreadable": unreadable},
        "ok": defected == 0 && unreadable == 0 && passed > 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pngcodec::encode_png_rgba;

    const CLIP: &str = include_str!("../tests/fixtures/frozen_clip.json");
    const CLIP_SHA: &str = "c889e0f47c02c764f451e5b135d89b3a56f35cf0d0fdde6c34fc6bf3b2d60f8d";

    fn tempdir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ardor-clipverify-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tempdir");
        dir
    }

    #[test]
    fn freeze_recompute_matches_kit() {
        // Ground truth: the ardor-verify kit over this real frozen
        // clip recomputes exactly the recorded hash.
        let (recomputed, recorded) = freeze_recompute(CLIP.as_bytes()).expect("freeze");
        assert_eq!(recomputed, CLIP_SHA);
        assert_eq!(recorded, CLIP_SHA);
    }

    #[test]
    fn freeze_tampered_channel_value_detected() {
        // Adversarial: flip one digit inside a channel value; the
        // recorded hash no longer recomputes.
        let at = CLIP.find("\"ease\"").unwrap_or(0);
        let mut tampered = CLIP.to_string();
        let digit_at = (at..tampered.len())
            .find(|&i| tampered.as_bytes()[i].is_ascii_digit())
            .expect("a digit");
        let b = tampered.as_bytes()[digit_at];
        let replacement = if b == b'9' { "8" } else { "9" };
        tampered.replace_range(digit_at..digit_at + 1, replacement);
        let (recomputed, recorded) = freeze_recompute(tampered.as_bytes()).expect("freeze");
        assert_ne!(recomputed, recorded);
    }

    #[test]
    fn freeze_tampered_recorded_hash_detected() {
        // Adversarial: corrupt one hex digit of the recorded hash.
        let tampered = CLIP.replacen("c889e0f47c02c764", "d889e0f47c02c764", 1);
        let (recomputed, recorded) = freeze_recompute(tampered.as_bytes()).expect("freeze");
        assert_ne!(recomputed, recorded);
        assert_eq!(recomputed, CLIP_SHA);
    }

    #[test]
    fn freeze_absent_is_no_freeze() {
        assert!(freeze_recompute(br#"{"name":"x","channels":{}}"#).is_none());
        assert!(freeze_recompute(b"not json at all").is_none());
    }

    #[test]
    fn freeze_span_handles_braces_inside_strings() {
        // A string value containing braces must not end the span.
        let text = r#"{"name":"a{b}c","freeze":{"sha256":"ab"},"x":1}"#;
        let (start, end) = freeze_span(text).expect("span");
        assert_eq!(&text[start..end], ",\"freeze\":{\"sha256\":\"ab\"}");
    }

    #[test]
    fn freeze_first_member_absorbs_trailing_comma() {
        let text = "{\"freeze\":{\"sha256\":\"ab\"},\"name\":\"x\"}";
        let (recomputed, recorded) = freeze_recompute(text.as_bytes()).expect("freeze");
        assert_eq!(recorded, "ab");
        let expect = format!("{:x}", Sha256::digest(br#"{"name":"x"}"#));
        assert_eq!(recomputed, expect);
    }

    #[test]
    fn bind_catches_one_pixel_corruption() {
        // Adversarial positive control: twin B differs from twin A
        // by one pixel (+17); gates claim 0 differing. The check
        // must report differing=1, max_delta=17, status mismatch.
        let dir = tempdir("bindcorrupt");
        let a: Vec<u8> = (0..16 * 4).map(|i| (i * 3 % 256) as u8).collect();
        let mut b = a.clone();
        b[0] = b[0].wrapping_add(17);
        std::fs::write(dir.join("x_twinA.png"), encode_png_rgba(4, 4, &a)).expect("write a");
        std::fs::write(dir.join("x_twinB.png"), encode_png_rgba(4, 4, &b)).expect("write b");
        std::fs::write(
            dir.join("bind_report.json"),
            r#"{"clip":"clip_x","frames_bound":[0,10],"renders":[{"file":"x_twinA.png"},{"file":"x_twinB.png"}]}"#,
        )
        .expect("write report");
        std::fs::write(
            dir.join("gates.json"),
            r#"{"clips":{"clip_x":{"twin":{"differing":0,"max_channel_delta":0,"pixels":16}}}}"#,
        )
        .expect("write gates");
        let outcome = check_bind_file(&dir.join("bind_report.json"));
        assert_eq!(outcome.status, "mismatch");
        assert_eq!(outcome.checks.len(), 1);
        let check = &outcome.checks[0];
        assert_eq!(check.differing, Some(1));
        assert_eq!(check.max_delta, Some(17));
        assert_eq!(check.status, "mismatch");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bind_identical_twins_pass_against_claim() {
        let dir = tempdir("bindpass");
        let a: Vec<u8> = (0..16 * 4).map(|i| (i * 7 % 256) as u8).collect();
        std::fs::write(dir.join("x_twinA.png"), encode_png_rgba(4, 4, &a)).expect("write a");
        std::fs::write(dir.join("x_twinB.png"), encode_png_rgba(4, 4, &a)).expect("write b");
        std::fs::write(
            dir.join("bind_report.json"),
            r#"{"clip":"clip_x","frames_bound":[0,10],"renders":[{"file":"x_twinA.png"},{"file":"x_twinB.png"}]}"#,
        )
        .expect("write report");
        std::fs::write(
            dir.join("gates.json"),
            r#"{"clips":{"clip_x":{"twin":{"differing":0,"max_channel_delta":0,"pixels":16}}}}"#,
        )
        .expect("write gates");
        let outcome = check_bind_file(&dir.join("bind_report.json"));
        assert_eq!(outcome.status, "pass");
        assert_eq!(outcome.checks[0].status, "pass");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bind_without_gates_claim_is_unclaimed() {
        let dir = tempdir("bindunclaimed");
        let a: Vec<u8> = vec![0u8; 16 * 4];
        std::fs::write(dir.join("x_twinA.png"), encode_png_rgba(4, 4, &a)).expect("write a");
        std::fs::write(dir.join("x_twinB.png"), encode_png_rgba(4, 4, &a)).expect("write b");
        std::fs::write(
            dir.join("bind_report.json"),
            r#"{"clip":"clip_x","frames_bound":[0,10],"renders":[{"file":"x_twinA.png"},{"file":"x_twinB.png"}]}"#,
        )
        .expect("write report");
        let outcome = check_bind_file(&dir.join("bind_report.json"));
        assert_eq!(outcome.checks[0].status, "unclaimed");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn corpus_walk_collects_json_recursively() {
        let dir = tempdir("walk");
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).expect("sub");
        std::fs::write(dir.join("a.json"), "{}").expect("a");
        std::fs::write(sub.join("b.json"), "{}").expect("b");
        std::fs::write(sub.join("c.txt"), "{}").expect("c");
        let (targets, explicit) = collect_targets(&[dir.to_string_lossy().to_string()]);
        assert_eq!(targets.len(), 2);
        assert_eq!(explicit, 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    const TAKE_CLEAN: &str = include_str!("../tests/fixtures/faceparams_extended_clean.jsonl");
    const TAKE_DEFECTS: &str = include_str!("../tests/fixtures/faceparams_extended_defects.jsonl");

    #[test]
    fn faceparams_clean_extended_take_verifies_clean() {
        // Fixture generated from groups.py GROUP_SPEC (pose 132 +
        // hand_left 63 + hand_right 63) and solve.py PARAM_SPEC.
        let (frames, defects) = verify_take_text(TAKE_CLEAN);
        assert_eq!(frames, 3);
        assert!(
            defects.is_empty(),
            "{:?}",
            defects.iter().map(|d| &d.code).collect::<Vec<_>>()
        );
    }

    #[test]
    fn faceparams_planted_defects_each_named_no_panic() {
        let (_, defects) = verify_take_text(TAKE_DEFECTS);
        let codes: Vec<&str> = defects.iter().map(|d| d.code.as_str()).collect();
        for expected in [
            "unknown_group_id",
            "unknown_group_channel",
            "group_channel_out_of_range",
            "unknown_gesture_type",
            "gesture_none_not_event",
            "param_out_of_range",
            "truncated_frame",
        ] {
            assert!(codes.contains(&expected), "missing {expected}: {codes:?}");
        }
    }

    #[test]
    fn faceparams_group_spec_shape() {
        let spec = group_spec();
        let counts: Vec<usize> = spec.iter().map(|(_, c)| c.len()).collect();
        assert_eq!(counts, vec![132, 63, 63]);
        let pose = &spec[0].1;
        assert_eq!(pose[0].0, "Nose_X");
        assert_eq!(pose[3], ("Nose_V".to_string(), 0.0, 1.0, 0.0));
        assert!(
            pose.iter()
                .any(|c| c.0 == "LeftFootIndex_Z" && c.1 == -5.0 && c.2 == 5.0)
        );
        let hand = &spec[1].1;
        assert!(hand.iter().any(|c| c.0 == "IndexFingerTip_Y"));
        assert!(hand.iter().all(|c| !c.0.ends_with("_V")));
    }

    #[test]
    fn faceparams_header_tamper_named() {
        // Altering one header channel range must be named against
        // GROUP_SPEC, and dropping the groups block is named too.
        let tampered = TAKE_CLEAN.replacen("\"min\": 0.0", "\"min\": 0.5", 1);
        let (_, defects) = verify_take_text(&tampered);
        assert!(
            defects
                .iter()
                .any(|d| d.code == "face_param_spec_mismatch" || d.code == "group_spec_mismatch")
        );
        let header: Value = serde_json::from_str(TAKE_CLEAN.lines().next().unwrap()).unwrap();
        let mut bare = header.clone();
        bare.as_object_mut().unwrap().remove("groups");
        let text = format!("{bare}\n{}", TAKE_CLEAN.lines().nth(1).unwrap());
        let (_, defects) = verify_take_text(&text);
        assert!(
            defects
                .iter()
                .any(|d| d.code == "missing_group_declaration")
        );
    }

    fn take_with_header_params(params: Value, keep_frame_p: bool) -> String {
        let mut lines: Vec<Value> = TAKE_CLEAN
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        lines[0]["params"] = params;
        if !keep_frame_p {
            for frame in lines.iter_mut().skip(1) {
                frame.as_object_mut().unwrap().remove("p");
            }
        }
        lines
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn defect_codes(text: &str) -> Vec<String> {
        let (_, defects) = verify_take_text(text);
        defects.iter().map(|d| d.code.clone()).collect()
    }

    #[test]
    fn faceparams_groups_only_take_verifies_clean() {
        // Owner ruling 2026-12-28: no completeness law over the
        // flat face set. A groups-only take (`params: []`, frames
        // carry no `p`) is the real Holistic producer shape.
        let text = take_with_header_params(json!([]), false);
        let (frames, defects) = verify_take_text(&text);
        assert_eq!(frames, 3);
        assert!(
            defects.is_empty(),
            "{:?}",
            defects.iter().map(|d| &d.code).collect::<Vec<_>>()
        );
    }

    #[test]
    fn faceparams_declared_params_still_spec_checked() {
        // A partial declaration is valid: declared ids are
        // checked, the full set is not required.
        let text = take_with_header_params(
            json!([{"id": "ParamAngleX", "min": -30.0, "max": 30.0, "default": 0.0}]),
            true,
        );
        assert!(defect_codes(&text).is_empty());
        // A declared param whose ranges disagree with the spec
        // is still named — and the old completeness code is gone.
        let text = take_with_header_params(
            json!([{"id": "ParamAngleX", "min": -30.0, "max": 31.0, "default": 0.0}]),
            true,
        );
        let codes = defect_codes(&text);
        assert!(
            codes.iter().any(|c| c == "face_param_spec_mismatch"),
            "{codes:?}"
        );
        assert!(
            !codes.iter().any(|c| c == "missing_face_param"),
            "{codes:?}"
        );
        // An unknown declared id is still named.
        let text = take_with_header_params(
            json!([{"id": "ParamCheekPuff", "min": 0.0, "max": 1.0, "default": 0.0}]),
            true,
        );
        assert!(
            defect_codes(&text)
                .iter()
                .any(|c| c == "unknown_face_param")
        );
    }
}
