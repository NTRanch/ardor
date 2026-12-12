//! Localization intake (group 21, tool `loc_intake_scan`): the
//! ardor side of the `fathom-translation-cue/1` handoff, joined
//! into the localization programme's group 21 on
//! `pax/ardor-localization-20261211` (the fathom-cue JOIN; the
//! staged module was adopted whole from
//! `pax/ardor-translation-intake-20261211` @ `a01ed66` and the
//! tool renamed from `localization_intake_scan` into the group
//! `loc_*` idiom).
//!
//! When fathom's extraction of a game completes and is placed +
//! manifest-recorded with an S3 CLEARED gate, fathom emits one
//! cue file per manifest line into a durable spool directory.
//! This module scans that spool, validates each cue (format
//! string exact, required fields present, `s3_status` CLEARED,
//! and `cue_id` recomputed over the canonical payload — a cue
//! that fails integrity is refused by name, never ingested), and
//! materializes one work item per cue under the work directory.
//! The intake never starts translation work: the work item
//! (format `ardor-translation-work/1`, state
//! `intake/census-pending`) is the durable seed the localization
//! playbook then drives.
//!
//! Standing clearance note: this module was built in a clone of
//! the Owner's own repo (NTRanch/ardor) on primo under the
//! Owner's own-repo clone pre-clearance (Matt, 2026-11-30,
//! extended 2026-12-10, class-coverage clause 2026-12-10).
//!
//! Idempotency mirrors the spool: an existing work item with the
//! same `cue_id` reports `already_present` and is left untouched;
//! a different `cue_id` for the same slug reports `conflict` and
//! is left untouched. Writes follow the store discipline:
//! write-temp-then-rename, so a crash never leaves a torn file.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::model::{canonical, is_valid_id, sha256_hex};

/// The cue format this intake accepts, exactly.
pub const CUE_FORMAT: &str = "fathom-translation-cue/1";
/// The work-item format this intake writes.
pub const WORK_FORMAT: &str = "ardor-translation-work/1";
/// The state every freshly materialized work item carries.
pub const INTAKE_STATE: &str = "intake/census-pending";

/// One refused cue file: its spool file name, a stable code, and
/// a human message. Refusals are evidence, never panics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub file: String,
    pub code: &'static str,
    pub message: String,
}

fn refuse(file: &str, code: &'static str, message: impl Into<String>) -> Refusal {
    Refusal {
        file: file.to_string(),
        code,
        message: message.into(),
    }
}

/// The default ardor data home, following the server's own idiom
/// (see `main.rs`): `$ARDOR_HOME`, else `$XDG_DATA_HOME/ardor`,
/// else `$HOME/.local/share/ardor`.
pub fn default_data_home() -> PathBuf {
    if let Ok(dir) = std::env::var("ARDOR_HOME")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    if let Ok(dir) = std::env::var("XDG_DATA_HOME")
        && !dir.is_empty()
    {
        return PathBuf::from(dir).join("ardor");
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("ardor")
}

/// Default cue spool: `<data home>/translation-cues`.
pub fn default_spool_dir() -> PathBuf {
    default_data_home().join("translation-cues")
}

/// Default work directory: `<data home>/translation-work`.
pub fn default_work_dir() -> PathBuf {
    default_data_home().join("translation-work")
}

/// Recompute a cue's `cue_id`: SHA-256 of the canonical payload —
/// every field except `cue_id` and `emitted_unix`, keys sorted
/// alphabetically at every level, compact (the crate's
/// `model::canonical`).
pub fn recompute_cue_id(cue: &Value) -> Option<String> {
    let object = cue.as_object()?;
    let mut payload = serde_json::Map::new();
    for (key, value) in object {
        if key != "cue_id" && key != "emitted_unix" {
            payload.insert(key.clone(), value.clone());
        }
    }
    Some(sha256_hex(&canonical(&Value::Object(payload))))
}

fn require<'a>(cue: &'a Value, file: &str, field: &str) -> Result<&'a Value, Refusal> {
    cue.get(field).ok_or_else(|| {
        refuse(
            file,
            "cue_missing_field",
            format!("cue is missing required field: {field}"),
        )
    })
}

fn require_str<'a>(cue: &'a Value, file: &str, field: &str) -> Result<&'a str, Refusal> {
    match require(cue, file, field)?.as_str() {
        Some(s) if !s.is_empty() => Ok(s),
        _ => Err(refuse(
            file,
            "cue_invalid_field",
            format!("cue field {field} must be a non-empty string"),
        )),
    }
}

/// Validate one parsed cue. On success returns the fields the
/// materialization needs: (slug, manifest line, cue_id).
/// Checks run in contract order — shape, format, required
/// fields, the S3 gate, then integrity — so a refusal names the
/// first thing that is wrong.
pub fn validate_cue(cue: &Value, file: &str) -> Result<(String, u64, String), Refusal> {
    let Some(object) = cue.as_object() else {
        return Err(refuse(file, "cue_not_object", "cue must be a JSON object"));
    };
    let _ = object;
    match cue.get("format").and_then(Value::as_str) {
        None => {
            return Err(refuse(
                file,
                "cue_missing_field",
                "cue is missing required field: format",
            ));
        }
        Some(f) if f != CUE_FORMAT => {
            return Err(refuse(
                file,
                "cue_wrong_format",
                format!("cue format must be {CUE_FORMAT}, got: {f}"),
            ));
        }
        Some(_) => {}
    }
    let slug = require_str(cue, file, "slug")?;
    if !is_valid_id(slug) {
        return Err(refuse(
            file,
            "cue_invalid_field",
            format!("cue field slug must be a lowercase slug: {slug}"),
        ));
    }
    let manifest = require(cue, file, "manifest")?;
    let Some(manifest_obj) = manifest.as_object() else {
        return Err(refuse(
            file,
            "cue_invalid_field",
            "cue field manifest must be an object with line and path",
        ));
    };
    let line = match manifest_obj.get("line").and_then(Value::as_u64) {
        Some(n) if n >= 1 => n,
        _ => {
            return Err(refuse(
                file,
                "cue_invalid_field",
                "cue field manifest.line must be a positive integer",
            ));
        }
    };
    match manifest_obj.get("path").and_then(Value::as_str) {
        Some(p) if !p.is_empty() => {}
        _ => {
            return Err(refuse(
                file,
                "cue_invalid_field",
                "cue field manifest.path must be a non-empty string",
            ));
        }
    }
    require_str(cue, file, "game_dir")?;
    let cue_id = require_str(cue, file, "cue_id")?.to_string();
    match require(cue, file, "census")? {
        v if v.is_object() => {}
        _ => {
            return Err(refuse(
                file,
                "cue_invalid_field",
                "cue field census must be an object",
            ));
        }
    }
    match require(cue, file, "engine")? {
        v if v.is_object() => {}
        _ => {
            return Err(refuse(
                file,
                "cue_invalid_field",
                "cue field engine must be an object",
            ));
        }
    }
    match require(cue, file, "s3_status")?.as_str() {
        Some("CLEARED") => {}
        Some(other) => {
            return Err(refuse(
                file,
                "cue_s3_not_cleared",
                format!("cue s3_status must be CLEARED, got: {other}"),
            ));
        }
        None => {
            return Err(refuse(
                file,
                "cue_invalid_field",
                "cue field s3_status must be a string",
            ));
        }
    }
    let expected = recompute_cue_id(cue).expect("object checked above");
    if expected != cue_id {
        return Err(refuse(
            file,
            "cue_id_mismatch",
            format!(
                "cue_id does not match the canonical payload: cue carries {cue_id}, recomputed {expected}"
            ),
        ));
    }
    Ok((slug.to_string(), line, cue_id))
}

/// Build the work item for one validated cue. `seeded` carries
/// the cue payload verbatim; the history's `unix` is the cue's
/// own `emitted_unix` (this crate keeps no wall clock of its own
/// in stored records — see `model`).
pub fn work_item(cue: &Value, slug: &str, manifest_line: u64, cue_id: &str) -> Value {
    let unix = cue.get("emitted_unix").cloned().unwrap_or(json!(0));
    json!({
        "format": WORK_FORMAT,
        "slug": slug,
        "manifest_line": manifest_line,
        "cue_id": cue_id,
        "state": INTAKE_STATE,
        "origin": "spool",
        "seeded": cue,
        "history": [
            {"event": "cued", "unix": unix, "cue_id": cue_id}
        ],
    })
}

/// Write one JSON document write-temp-then-rename (the store
/// discipline), pretty-printed with a trailing newline.
fn write_atomic(dir: &Path, name: &str, value: &Value) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let text = serde_json::to_string_pretty(value).expect("values serialize");
    let tmp = dir.join(format!(".{name}.tmp"));
    let target = dir.join(name);
    fs::write(&tmp, format!("{text}\n"))
        .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &target).map_err(|e| format!("cannot replace {}: {e}", target.display()))?;
    Ok(())
}

/// Read one work item from the shared store by slug.
pub fn read_work_item(work_dir: &Path, slug: &str) -> Option<Value> {
    let text = fs::read_to_string(work_dir.join(format!("{slug}.json"))).ok()?;
    let item: Value = serde_json::from_str(&text).ok()?;
    if item.get("format").and_then(Value::as_str) == Some(WORK_FORMAT) {
        Some(item)
    } else {
        None
    }
}

/// Find a work item in the shared store by manifest line — the
/// cross-shape idempotency key both entry shapes agree on
/// (design §2.4's (programme, line), the programme being the
/// manifest the cue's `manifest` object names). Returns the
/// item and its slug.
pub fn find_work_item_by_line(work_dir: &Path, line: u64) -> Option<(String, Value)> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(work_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".json") && !name.starts_with('.') {
                names.push(name);
            }
        }
    }
    names.sort();
    for name in names {
        let slug = name.trim_end_matches(".json").to_string();
        if let Some(item) = read_work_item(work_dir, &slug)
            && item.get("manifest_line").and_then(Value::as_u64) == Some(line)
        {
            return Some((slug, item));
        }
    }
    None
}

/// Persist one work item into the shared store (atomic).
pub fn write_work_item(work_dir: &Path, item: &Value) -> Result<(), String> {
    let slug = item
        .get("slug")
        .and_then(Value::as_str)
        .ok_or_else(|| "work item has no slug".to_string())?;
    write_atomic(work_dir, &format!("{slug}.json"), item)
}

/// Stamp the backing Tasks-store id into a work item that does
/// not carry one yet; an item already stamped keeps its id
/// (re-ingestion never duplicates the Task). Returns the id in
/// force, or None when the item does not exist.
pub fn stamp_task_id(work_dir: &Path, slug: &str, task_id: &str) -> Option<String> {
    let mut item = read_work_item(work_dir, slug)?;
    if let Some(existing) = item.get("task_id").and_then(Value::as_str) {
        return Some(existing.to_string());
    }
    item["task_id"] = json!(task_id);
    write_work_item(work_dir, &item).ok()?;
    Some(task_id.to_string())
}

/// Build the work item for a direct `loc_intake_cue` payload
/// (design §2.4's field shape). The durable form is the same
/// `ardor-translation-work/1` the spool scan writes; `seeded`
/// carries the delivered payload verbatim plus the cue-shape
/// manifest mapping (programme <-> manifest {line, path}), and
/// the item's `cue_id` is the canonical hash of that seeded
/// payload — a direct item has no emitter-signed cue_id, so its
/// integrity key is derived, and its `origin` says so.
pub fn direct_work_item(
    programme: &str,
    line: u64,
    slug: &str,
    placed_path: &str,
    census: &Value,
    engine: &str,
    s3_status: &str,
    task_id: &str,
) -> Value {
    let seeded = json!({
        "programme": programme,
        "manifest": {"line": line, "path": programme},
        "slug": slug,
        "placed_path": placed_path,
        "census": census,
        "engine": engine,
        "s3_status": s3_status,
    });
    let cue_id = sha256_hex(&canonical(&seeded));
    json!({
        "format": WORK_FORMAT,
        "slug": slug,
        "manifest_line": line,
        "cue_id": cue_id,
        "state": INTAKE_STATE,
        "origin": "direct",
        "task_id": task_id,
        "seeded": seeded,
        "history": [
            {"event": "cued", "unix": 0, "cue_id": cue_id}
        ],
    })
}

/// Scan the spool directory and materialize work items.
///
/// Report shape: `{ingested: [slug...], already_present:
/// [slug...], conflicts: [slug...], refused: [{file, code,
/// message}]}`. A missing spool directory is an empty report,
/// not an error — no cues yet is a normal state.
pub fn scan(spool_dir: &Path, work_dir: &Path) -> Value {
    let mut ingested: Vec<String> = Vec::new();
    let mut already_present: Vec<String> = Vec::new();
    let mut conflicts: Vec<String> = Vec::new();
    let mut refused: Vec<Refusal> = Vec::new();

    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(spool_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("cue-") && name.ends_with(".json") {
                names.push(name);
            }
        }
    }
    names.sort();

    for name in &names {
        let path = spool_dir.join(name);
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                refused.push(refuse(
                    name,
                    "cue_read_error",
                    format!("cannot read cue: {e}"),
                ));
                continue;
            }
        };
        let cue: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                refused.push(refuse(
                    name,
                    "cue_malformed_json",
                    format!("cue is not valid JSON: {e}"),
                ));
                continue;
            }
        };
        let (slug, line, cue_id) = match validate_cue(&cue, name) {
            Ok(triple) => triple,
            Err(r) => {
                refused.push(r);
                continue;
            }
        };
        let work_path = work_dir.join(format!("{slug}.json"));
        if work_path.is_file() {
            let existing = fs::read_to_string(&work_path)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            let existing_id = existing
                .as_ref()
                .and_then(|v| v.get("cue_id").and_then(Value::as_str).map(str::to_string));
            let cross_shape = existing.as_ref().is_some_and(|v| {
                v.get("origin").and_then(Value::as_str) == Some("direct")
                    && v.get("manifest_line").and_then(Value::as_u64) == Some(line)
            });
            match existing_id {
                Some(id) if id == cue_id => already_present.push(slug),
                _ if cross_shape => already_present.push(slug),
                _ => conflicts.push(slug),
            }
            continue;
        }
        let item = work_item(&cue, &slug, line, &cue_id);
        match write_atomic(work_dir, &format!("{slug}.json"), &item) {
            Ok(()) => ingested.push(slug),
            Err(message) => refused.push(refuse(name, "cue_write_error", message)),
        }
    }

    json!({
        "ingested": ingested,
        "already_present": already_present,
        "conflicts": conflicts,
        "refused": refused.iter().map(|r| json!({
            "file": r.file,
            "code": r.code,
            "message": r.message,
        })).collect::<Vec<_>>(),
    })
}
