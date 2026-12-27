//! Sprite pipeline sync (group 25): the export → register →
//! re-sync loop over assembled sprite sets, as host file tools.
//!
//! A sprite set is the assembler's output directory
//! (`game-2d-assemble-sprite-sheets`): a `manifest.json` in the
//! assembly-manifest form plus the sheet PNG it names, optionally
//! with the frozen `pixel-sprite-spec/1` spec alongside. This
//! module checks a set's readiness, exports it into a project
//! under `<project>/sprites/<set_id>/`, records it in the
//! project registry (`ardor-sprite-registry/1`), and re-syncs it
//! when the source is revised: changed files only, hash-verified
//! copies, recorded stale files removed, and a byte-exact no-op
//! when nothing changed.
//!
//! Determinism: no timestamps anywhere — a revision is its
//! hashes. The registry is pretty-printed with sorted keys and
//! written atomically (temp file + rename in the same directory).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::loc::{sha256_bytes, sha256_file};
use crate::pngcodec::decode_png_rgba;

pub const REGISTRY_FORMAT: &str = "ardor-sprite-registry/1";
const MANIFEST_NAME: &str = "manifest.json";
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_SPEC_BYTES: u64 = 1024 * 1024;
const MAX_FRAMES: usize = 8192;
const MAX_GRID_AXIS: u64 = 1024;

/// A domain failure: stable code + message, in the house
/// taxonomy (tools.rs maps it to `ToolFailure::domain`).
pub struct SyncFailure {
    pub code: String,
    pub message: String,
}

impl SyncFailure {
    fn domain(code: &str, message: impl Into<String>) -> SyncFailure {
        SyncFailure {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

type R<T> = Result<T, SyncFailure>;

/// A set id becomes a directory name: 1–64 chars of
/// `[A-Za-z0-9._-]`, never dot-leading, never `.` or `..`.
pub fn valid_set_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A recorded file entry must be a plain file name — anything
/// with a separator or a parent hop is registry corruption,
/// refused before any write or delete is planned from it.
fn plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
}

/// One animation derived from the manifest's frames, with the
/// spec's fps/loop joined when a matching spec travels with
/// the set (both null when it does not — never guessed).
#[derive(Clone)]
struct Animation {
    name: String,
    frames: usize,
    fps: Option<u64>,
    loop_: Option<bool>,
}

impl Animation {
    fn to_json(&self) -> Value {
        json!({
            "frames": self.frames,
            "fps": self.fps,
            "loop": self.loop_,
            "name": self.name,
        })
    }
}

/// A fully inspected, ready set: everything registration
/// records, derived from the source — never from the caller.
struct SetData {
    set_id: String,
    spec_id: String,
    spec_sha256: String,
    sheet_file: String,
    sheet_width: u64,
    sheet_height: u64,
    sheet_sha256: String,
    manifest_sha256: String,
    animations: Vec<Animation>,
    frames: Vec<Value>,
}

struct Inspection {
    data: Option<SetData>,
    failures: Vec<String>,
    // Partial facts for the check report when inspection fails.
    spec_id: Option<String>,
    spec_sha256: Option<String>,
    sheet: Option<Value>,
    animations: Vec<Animation>,
    frame_count: usize,
}

fn str_field(obj: &Map<String, Value>, key: &str) -> Option<String> {
    obj.get(key).and_then(Value::as_str).map(str::to_string)
}

fn u64_field(obj: &Map<String, Value>, key: &str) -> Option<u64> {
    obj.get(key).and_then(Value::as_u64)
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64
        && s.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Read and inspect a source set directory. Every problem is a
/// named failure; `data` is present only when `failures` is
/// empty.
fn inspect(source_dir: &Path) -> Inspection {
    let mut failures: Vec<String> = Vec::new();
    let mut partial = Inspection {
        data: None,
        failures: Vec::new(),
        spec_id: None,
        spec_sha256: None,
        sheet: None,
        animations: Vec::new(),
        frame_count: 0,
    };
    let fail = |failures: &mut Vec<String>, msg: String| failures.push(msg);

    let manifest_path = source_dir.join(MANIFEST_NAME);
    let manifest_bytes = match fs::metadata(&manifest_path) {
        Ok(meta) if meta.is_file() => {
            if meta.len() > MAX_MANIFEST_BYTES {
                fail(
                    &mut failures,
                    format!(
                        "manifest.json is {} bytes, over the {MAX_MANIFEST_BYTES}-byte bound",
                        meta.len()
                    ),
                );
                partial.failures = failures;
                return partial;
            }
            match fs::read(&manifest_path) {
                Ok(bytes) => bytes,
                Err(e) => {
                    fail(
                        &mut failures,
                        format!("manifest.json is unreadable: {e}"),
                    );
                    partial.failures = failures;
                    return partial;
                }
            }
        }
        _ => {
            fail(
                &mut failures,
                format!("no manifest.json in {}", source_dir.display()),
            );
            partial.failures = failures;
            return partial;
        }
    };
    let manifest_sha256 = sha256_bytes(&manifest_bytes);
    let manifest: Value = match serde_json::from_slice(&manifest_bytes) {
        Ok(v) => v,
        Err(e) => {
            fail(&mut failures, format!("manifest.json does not parse: {e}"));
            partial.failures = failures;
            return partial;
        }
    };
    let Some(mobj) = manifest.as_object() else {
        fail(&mut failures, "manifest.json is not a JSON object".into());
        partial.failures = failures;
        return partial;
    };

    let spec_id = str_field(mobj, "spec_id");
    let spec_sha256 = str_field(mobj, "spec_sha256");
    match &spec_id {
        Some(id) if valid_set_id(id) => {}
        Some(id) => fail(
            &mut failures,
            format!("spec_id '{id}' is not a valid set id (1-64 chars of [A-Za-z0-9._-], not dot-leading)"),
        ),
        None => fail(&mut failures, "manifest has no string spec_id".into()),
    }
    match &spec_sha256 {
        Some(h) if is_hex64(h) => {}
        _ => fail(
            &mut failures,
            "manifest spec_sha256 is missing or not a lowercase hex SHA-256".into(),
        ),
    }
    partial.spec_id = spec_id.clone();
    partial.spec_sha256 = spec_sha256.clone();

    // --- the sheet ---
    let sheet_obj = mobj.get("sheet").and_then(Value::as_object);
    let (sheet_file, sheet_w, sheet_h, sheet_sha) = match sheet_obj {
        Some(s) => (
            str_field(s, "file"),
            u64_field(s, "width"),
            u64_field(s, "height"),
            str_field(s, "sha256"),
        ),
        None => {
            fail(&mut failures, "manifest has no sheet object".into());
            (None, None, None, None)
        }
    };
    if let Some(f) = &sheet_file {
        if !plain_file_name(f) || f == MANIFEST_NAME {
            fail(
                &mut failures,
                format!("sheet file '{f}' is not a plain file name distinct from manifest.json"),
            );
        }
    } else if sheet_obj.is_some() {
        fail(&mut failures, "manifest sheet has no string file".into());
    }
    if sheet_obj.is_some() && (sheet_w.is_none() || sheet_h.is_none()) {
        fail(
            &mut failures,
            "manifest sheet width/height are missing or not unsigned integers".into(),
        );
    }
    if let Some(h) = &sheet_sha {
        if !is_hex64(h) {
            fail(
                &mut failures,
                "manifest sheet sha256 is not a lowercase hex SHA-256".into(),
            );
        }
    } else if sheet_obj.is_some() {
        fail(&mut failures, "manifest sheet has no sha256".into());
    }

    let mut sheet_verified: Option<(String, u64, u64, String)> = None;
    if let (Some(file), Some(w), Some(h), Some(sha)) =
        (&sheet_file, sheet_w, sheet_h, &sheet_sha)
    {
        if plain_file_name(file) && file != MANIFEST_NAME {
            let sheet_path = source_dir.join(file);
            match fs::read(&sheet_path) {
                Ok(bytes) => {
                    let actual = sha256_bytes(&bytes);
                    if actual != *sha {
                        fail(
                            &mut failures,
                            format!(
                                "sheet {file} hashes to {actual}, manifest records {sha}"
                            ),
                        );
                    }
                    match decode_png_rgba(&bytes) {
                        Ok(png) => {
                            if u64::from(png.width) != w || u64::from(png.height) != h {
                                fail(
                                    &mut failures,
                                    format!(
                                        "sheet {file} is {}x{} px, manifest records {w}x{h}",
                                        png.width, png.height
                                    ),
                                );
                            }
                        }
                        Err(e) => fail(
                            &mut failures,
                            format!("sheet {file} is not a readable PNG: {e}"),
                        ),
                    }
                    sheet_verified = Some((file.clone(), w, h, sha.clone()));
                }
                Err(e) => fail(
                    &mut failures,
                    format!("sheet {file} is unreadable: {e}"),
                ),
            }
        }
        partial.sheet = Some(json!({
            "file": file,
            "height": h,
            "sha256": sha,
            "width": w,
        }));
    }

    // --- grid + frames ---
    let grid = mobj.get("grid").and_then(Value::as_object);
    let (cols, rows) = match grid {
        Some(g) => (u64_field(g, "columns"), u64_field(g, "rows")),
        None => {
            fail(&mut failures, "manifest has no grid object".into());
            (None, None)
        }
    };
    if let (Some(c), Some(r)) = (cols, rows) {
        if c == 0 || r == 0 || c > MAX_GRID_AXIS || r > MAX_GRID_AXIS {
            fail(
                &mut failures,
                format!("grid {c}x{r} is outside 1..={MAX_GRID_AXIS} per axis"),
            );
        }
    }

    let mut frames_out: Vec<Value> = Vec::new();
    let mut groups: Vec<((String, String), usize)> = Vec::new();
    match mobj.get("frames").and_then(Value::as_array) {
        Some(frames) => {
            partial.frame_count = frames.len();
            if frames.is_empty() {
                fail(&mut failures, "manifest frames list is empty".into());
            }
            if frames.len() > MAX_FRAMES {
                fail(
                    &mut failures,
                    format!(
                        "manifest lists {} frames, over the {MAX_FRAMES} bound",
                        frames.len()
                    ),
                );
            }
            let mut ids: Vec<String> = Vec::new();
            let mut cells: Vec<(u64, u64)> = Vec::new();
            for (i, frame) in frames.iter().enumerate() {
                let Some(fobj) = frame.as_object() else {
                    fail(&mut failures, format!("frames[{i}] is not an object"));
                    continue;
                };
                let id = str_field(fobj, "id");
                let role = str_field(fobj, "role");
                let state = str_field(fobj, "state");
                let fsha = str_field(fobj, "sha256");
                let cx = u64_field(fobj, "cell_x");
                let cy = u64_field(fobj, "cell_y");
                match &id {
                    Some(id) if !id.is_empty() => {
                        if ids.contains(id) {
                            fail(&mut failures, format!("duplicate frame id '{id}'"));
                        }
                        ids.push(id.clone());
                    }
                    _ => fail(
                        &mut failures,
                        format!("frames[{i}] has no non-empty string id"),
                    ),
                }
                if role.is_none() || state.is_none() {
                    fail(
                        &mut failures,
                        format!("frames[{i}] is missing a string role or state"),
                    );
                }
                match &fsha {
                    Some(h) if is_hex64(h) => {}
                    _ => fail(
                        &mut failures,
                        format!("frames[{i}] sha256 is missing or not a lowercase hex SHA-256"),
                    ),
                }
                if let (Some(cx), Some(cy), Some(c), Some(r)) = (cx, cy, cols, rows) {
                    if cx >= c || cy >= r {
                        fail(
                            &mut failures,
                            format!(
                                "frames[{i}] cell ({cx},{cy}) is outside the {c}x{r} grid"
                            ),
                        );
                    } else if cells.contains(&(cx, cy)) {
                        fail(
                            &mut failures,
                            format!("frames[{i}] cell ({cx},{cy}) is claimed by another frame"),
                        );
                    } else {
                        cells.push((cx, cy));
                    }
                } else if cx.is_none() || cy.is_none() {
                    fail(
                        &mut failures,
                        format!("frames[{i}] cell_x/cell_y are missing or not unsigned integers"),
                    );
                }
                if let (Some(id), Some(sha)) = (&id, &fsha) {
                    frames_out.push(json!({"id": id, "sha256": sha}));
                }
                if let (Some(role), Some(state)) = (&role, &state) {
                    let key = (role.clone(), state.clone());
                    match groups.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, n)) => *n += 1,
                        None => groups.push((key, 1)),
                    }
                }
            }
        }
        None => fail(&mut failures, "manifest has no frames array".into()),
    }

    // --- animations: group by (role, state), name by what varies ---
    let roles: Vec<&str> = {
        let mut v: Vec<&str> = Vec::new();
        for ((r, _), _) in &groups {
            if !v.contains(&r.as_str()) {
                v.push(r.as_str());
            }
        }
        v
    };
    let states: Vec<&str> = {
        let mut v: Vec<&str> = Vec::new();
        for ((_, s), _) in &groups {
            if !v.contains(&s.as_str()) {
                v.push(s.as_str());
            }
        }
        v
    };
    let vary_role = roles.len() > 1;
    let vary_state = states.len() > 1;
    let mut animations: Vec<Animation> = groups
        .iter()
        .map(|((role, state), n)| {
            let name = match (vary_role, vary_state) {
                (true, true) => format!("{role}/{state}"),
                (true, false) => role.clone(),
                (false, true) => state.clone(),
                (false, false) => {
                    if !role.is_empty() {
                        role.clone()
                    } else if !state.is_empty() {
                        state.clone()
                    } else {
                        "main".to_string()
                    }
                }
            };
            Animation {
                name,
                frames: *n,
                fps: None,
                loop_: None,
            }
        })
        .collect();

    // --- spec join: fps/loop from a travelling frozen spec ---
    if let Some(id) = &spec_id {
        if let Some(loops) = find_spec_loops(source_dir, id) {
            for anim in &mut animations {
                if let Some(entry) = loops.iter().find(|l| l.0 == anim.name) {
                    anim.fps = entry.1;
                    anim.loop_ = entry.2;
                }
            }
        }
    }
    partial.animations = animations.clone();

    partial.failures = failures;
    if partial.failures.is_empty() {
        if let (Some(id), Some(spec_sha), Some((file, w, h, sha))) =
            (spec_id, spec_sha256, sheet_verified)
        {
            partial.data = Some(SetData {
                set_id: id.clone(),
                spec_id: id,
                spec_sha256: spec_sha,
                sheet_file: file,
                sheet_width: w,
                sheet_height: h,
                sheet_sha256: sha,
                manifest_sha256,
                animations,
                frames: frames_out,
            });
        }
    }
    partial
}

/// Scan the set directory for a `*.spec.json` whose `spec_id`
/// matches; return its loops as (name, fps, loop) triples.
fn find_spec_loops(source_dir: &Path, spec_id: &str) -> Option<Vec<(String, Option<u64>, Option<bool>)>> {
    let entries = fs::read_dir(source_dir).ok()?;
    let mut names: Vec<PathBuf> = entries
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".spec.json"))
        })
        .collect();
    names.sort();
    for path in names {
        let Ok(meta) = fs::metadata(&path) else { continue };
        if meta.len() > MAX_SPEC_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(spec) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        if spec.get("spec_id").and_then(Value::as_str) != Some(spec_id) {
            continue;
        }
        let loops = spec.get("loops").and_then(Value::as_array)?;
        let out = loops
            .iter()
            .filter_map(|l| {
                let name = l.get("name").and_then(Value::as_str)?.to_string();
                let fps = l.get("fps").and_then(Value::as_u64);
                let loop_ = l.get("loop").and_then(Value::as_bool);
                Some((name, fps, loop_))
            })
            .collect();
        return Some(out);
    }
    None
}

/// The readiness report (`sprite_set_check`).
pub fn check(source_dir: &Path) -> Value {
    let insp = inspect(source_dir);
    let (ready, set_id) = match &insp.data {
        Some(d) => (true, Value::String(d.set_id.clone())),
        None => (false, Value::Null),
    };
    json!({
        "animations": insp.animations.iter().map(Animation::to_json).collect::<Vec<_>>(),
        "failures": insp.failures,
        "frames": insp.frame_count,
        "ready": ready,
        "set_id": set_id,
        "sheet": insp.sheet.clone().unwrap_or(Value::Null),
        "spec_id": insp.spec_id.clone().map_or(Value::Null, Value::String),
        "spec_sha256": insp.spec_sha256.clone().map_or(Value::Null, Value::String),
    })
}

// ---------- the project registry ----------

fn sprites_dir(project_dir: &Path) -> PathBuf {
    project_dir.join("sprites")
}

fn registry_path(project_dir: &Path) -> PathBuf {
    sprites_dir(project_dir).join("registry.json")
}

fn load_registry(project_dir: &Path) -> R<Value> {
    let path = registry_path(project_dir);
    if !path.exists() {
        return Ok(json!({"format": REGISTRY_FORMAT, "sets": {}}));
    }
    let bytes = fs::read(&path)
        .map_err(|e| SyncFailure::domain("sprite_registry_unreadable", format!("cannot read {}: {e}", path.display())))?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|e| {
        SyncFailure::domain("sprite_registry_corrupt", format!("registry does not parse: {e}"))
    })?;
    if value.get("format").and_then(Value::as_str) != Some(REGISTRY_FORMAT) {
        return Err(SyncFailure::domain(
            "sprite_registry_corrupt",
            format!("registry format is not {REGISTRY_FORMAT}"),
        ));
    }
    if !value.get("sets").is_some_and(Value::is_object) {
        return Err(SyncFailure::domain(
            "sprite_registry_corrupt",
            "registry sets is not an object",
        ));
    }
    Ok(value)
}

fn save_registry(project_dir: &Path, registry: &Value) -> R<()> {
    let dir = sprites_dir(project_dir);
    fs::create_dir_all(&dir).map_err(|e| {
        SyncFailure::domain("sprite_sync_io", format!("cannot create {}: {e}", dir.display()))
    })?;
    let text = serde_json::to_string_pretty(registry).map_err(|e| {
        SyncFailure::domain("sprite_registry_corrupt", format!("registry does not serialize: {e}"))
    })?;
    let tmp = dir.join("registry.json.tmp");
    fs::write(&tmp, format!("{text}\n")).map_err(|e| {
        SyncFailure::domain("sprite_sync_io", format!("cannot write {}: {e}", tmp.display()))
    })?;
    fs::rename(&tmp, registry_path(project_dir)).map_err(|e| {
        SyncFailure::domain(
            "sprite_sync_io",
            format!("cannot rename registry into place: {e}"),
        )
    })?;
    Ok(())
}

/// Copy one file and prove the copy by hash; a mismatch removes
/// the partial copy and fails.
fn copy_verified(src: &Path, dst: &Path, expected_sha: &str) -> R<()> {
    fs::copy(src, dst).map_err(|e| {
        SyncFailure::domain(
            "sprite_sync_io",
            format!("cannot copy {} to {}: {e}", src.display(), dst.display()),
        )
    })?;
    match sha256_file(dst) {
        Ok(actual) if actual == expected_sha => Ok(()),
        Ok(actual) => {
            let _ = fs::remove_file(dst);
            Err(SyncFailure::domain(
                "sprite_sync_copy_mismatch",
                format!(
                    "copy of {} hashes to {actual}, expected {expected_sha}; partial copy removed",
                    src.display()
                ),
            ))
        }
        Err(e) => {
            let _ = fs::remove_file(dst);
            Err(SyncFailure::domain("sprite_sync_io", e))
        }
    }
}

fn file_hash_is(path: &Path, expected: &str) -> bool {
    sha256_file(path).is_ok_and(|h| h == expected)
}

fn entry_for(data: &SetData, source_dir: &Path) -> Value {
    let mut files = vec![MANIFEST_NAME.to_string(), data.sheet_file.clone()];
    files.sort();
    json!({
        "animations": data.animations.iter().map(Animation::to_json).collect::<Vec<_>>(),
        "files": files,
        "frames": data.frames,
        "manifest_sha256": data.manifest_sha256,
        "sheet": {
            "file": data.sheet_file,
            "height": data.sheet_height,
            "sha256": data.sheet_sha256,
            "width": data.sheet_width,
        },
        "source_dir": source_dir.to_string_lossy(),
        "spec_id": data.spec_id,
        "spec_sha256": data.spec_sha256,
    })
}

fn outcome(
    status: &str,
    data: &SetData,
    project_dir: &Path,
    copied: Vec<String>,
    removed: Vec<String>,
) -> Value {
    json!({
        "animations": data.animations.iter().map(Animation::to_json).collect::<Vec<_>>(),
        "copied": copied,
        "dest_dir": sprites_dir(project_dir).join(&data.set_id).to_string_lossy(),
        "manifest_sha256": data.manifest_sha256,
        "removed": removed,
        "set_id": data.set_id,
        "sheet_sha256": data.sheet_sha256,
        "status": status,
    })
}

fn sets_mut(registry: &mut Value) -> R<&mut Map<String, Value>> {
    registry
        .get_mut("sets")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| {
            SyncFailure::domain("sprite_registry_corrupt", "registry sets is not an object")
        })
}

fn require_project(project_dir: &Path) -> R<()> {
    if project_dir.is_dir() {
        Ok(())
    } else {
        Err(SyncFailure::domain(
            "sprite_project_not_found",
            format!("project directory does not exist: {}", project_dir.display()),
        ))
    }
}

fn require_ready(source_dir: &Path) -> R<SetData> {
    let insp = inspect(source_dir);
    match insp.data {
        Some(data) if insp.failures.is_empty() => Ok(data),
        _ => Err(SyncFailure::domain(
            "sprite_set_not_ready",
            format!(
                "sprite set at {} is not ready: {}",
                source_dir.display(),
                insp.failures.join("; ")
            ),
        )),
    }
}

/// Export + register a set into a project (`sprite_set_register`).
pub fn register(project_dir: &Path, source_dir: &Path) -> R<Value> {
    require_project(project_dir)?;
    let data = require_ready(source_dir)?;
    let mut registry = load_registry(project_dir)?;
    let dest_dir = sprites_dir(project_dir).join(&data.set_id);
    let sets = sets_mut(&mut registry)?;
    if let Some(existing) = sets.get(&data.set_id) {
        let same = existing.get("manifest_sha256").and_then(Value::as_str)
            == Some(data.manifest_sha256.as_str())
            && existing
                .get("sheet")
                .and_then(|s| s.get("sha256"))
                .and_then(Value::as_str)
                == Some(data.sheet_sha256.as_str());
        if !same {
            return Err(SyncFailure::domain(
                "sprite_set_already_registered",
                format!(
                    "set {} is already registered with a different revision; land the revision through sprite_set_resync",
                    data.set_id
                ),
            ));
        }
        // Identical revision: verify the project's copies; a
        // drifted copy is repaired, a sound one is a true no-op.
        let mut copied: Vec<String> = Vec::new();
        let dest_manifest = dest_dir.join(MANIFEST_NAME);
        let dest_sheet = dest_dir.join(&data.sheet_file);
        if !file_hash_is(&dest_manifest, &data.manifest_sha256) {
            fs::create_dir_all(&dest_dir).map_err(|e| {
                SyncFailure::domain("sprite_sync_io", format!("cannot create {}: {e}", dest_dir.display()))
            })?;
            copy_verified(&source_dir.join(MANIFEST_NAME), &dest_manifest, &data.manifest_sha256)?;
            copied.push(MANIFEST_NAME.to_string());
        }
        if !file_hash_is(&dest_sheet, &data.sheet_sha256) {
            copy_verified(&source_dir.join(&data.sheet_file), &dest_sheet, &data.sheet_sha256)?;
            copied.push(data.sheet_file.clone());
        }
        if copied.is_empty() {
            return Ok(outcome("unchanged", &data, project_dir, copied, Vec::new()));
        }
        sets_mut(&mut registry)?.insert(data.set_id.clone(), entry_for(&data, source_dir));
        save_registry(project_dir, &registry)?;
        return Ok(outcome("updated", &data, project_dir, copied, Vec::new()));
    }

    fs::create_dir_all(&dest_dir).map_err(|e| {
        SyncFailure::domain("sprite_sync_io", format!("cannot create {}: {e}", dest_dir.display()))
    })?;
    let copied = vec![MANIFEST_NAME.to_string(), data.sheet_file.clone()];
    if let Err(e) = copy_verified(
        &source_dir.join(MANIFEST_NAME),
        &dest_dir.join(MANIFEST_NAME),
        &data.manifest_sha256,
    )
    .and_then(|()| {
        copy_verified(
            &source_dir.join(&data.sheet_file),
            &dest_dir.join(&data.sheet_file),
            &data.sheet_sha256,
        )
    }) {
        let _ = fs::remove_dir_all(&dest_dir);
        return Err(e);
    }
    sets_mut(&mut registry)?.insert(data.set_id.clone(), entry_for(&data, source_dir));
    save_registry(project_dir, &registry)?;
    Ok(outcome("registered", &data, project_dir, copied, Vec::new()))
}

/// Re-sync a registered set from its recorded source
/// (`sprite_set_resync`).
pub fn resync(project_dir: &Path, set_id: &str) -> R<Value> {
    if !valid_set_id(set_id) {
        return Err(SyncFailure::domain(
            "sprite_set_id_invalid",
            format!("set id '{set_id}' is not a valid set id"),
        ));
    }
    require_project(project_dir)?;
    let mut registry = load_registry(project_dir)?;
    let entry = registry
        .get("sets")
        .and_then(|s| s.get(set_id))
        .cloned()
        .ok_or_else(|| {
            SyncFailure::domain(
                "sprite_set_not_registered",
                format!("set {set_id} is not registered in this project"),
            )
        })?;
    let source_dir = entry
        .get("source_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| {
            SyncFailure::domain(
                "sprite_registry_corrupt",
                format!("registry entry for {set_id} has no source_dir"),
            )
        })?;
    // Every recorded file name is validated before it can steer
    // a copy or a delete.
    let recorded_files: Vec<String> = entry
        .get("files")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|f| f.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if recorded_files.iter().any(|f| !plain_file_name(f)) {
        return Err(SyncFailure::domain(
            "sprite_registry_corrupt",
            format!("registry entry for {set_id} records a non-plain file name"),
        ));
    }
    let data = require_ready(&source_dir)?;
    if data.set_id != set_id {
        return Err(SyncFailure::domain(
            "sprite_set_id_mismatch",
            format!(
                "source for {set_id} now carries spec_id {}; a renamed set is a new registration",
                data.set_id
            ),
        ));
    }
    let dest_dir = sprites_dir(project_dir).join(set_id);
    let old_manifest_sha = entry
        .get("manifest_sha256")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let old_sheet_sha = entry
        .get("sheet")
        .and_then(|s| s.get("sha256"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    let mut copied: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    let dest_manifest = dest_dir.join(MANIFEST_NAME);
    let dest_sheet = dest_dir.join(&data.sheet_file);

    if old_manifest_sha == data.manifest_sha256 && old_sheet_sha == data.sheet_sha256 {
        // Same revision: the only possible work is repairing a
        // drifted project copy. Sound copies = a true no-op.
        if !file_hash_is(&dest_manifest, &data.manifest_sha256) {
            fs::create_dir_all(&dest_dir).map_err(|e| {
                SyncFailure::domain("sprite_sync_io", format!("cannot create {}: {e}", dest_dir.display()))
            })?;
            copy_verified(&source_dir.join(MANIFEST_NAME), &dest_manifest, &data.manifest_sha256)?;
            copied.push(MANIFEST_NAME.to_string());
        }
        if !file_hash_is(&dest_sheet, &data.sheet_sha256) {
            copy_verified(&source_dir.join(&data.sheet_file), &dest_sheet, &data.sheet_sha256)?;
            copied.push(data.sheet_file.clone());
        }
        if copied.is_empty() {
            return Ok(outcome("unchanged", &data, project_dir, copied, removed));
        }
        sets_mut(&mut registry)?.insert(set_id.to_string(), entry_for(&data, &source_dir));
        save_registry(project_dir, &registry)?;
        return Ok(outcome("updated", &data, project_dir, copied, removed));
    }

    // A new revision: stale recorded files go first (a renamed
    // sheet), then the changed files land, each hash-verified.
    let new_files: Vec<String> = vec![MANIFEST_NAME.to_string(), data.sheet_file.clone()];
    fs::create_dir_all(&dest_dir).map_err(|e| {
        SyncFailure::domain("sprite_sync_io", format!("cannot create {}: {e}", dest_dir.display()))
    })?;
    for f in &recorded_files {
        if !new_files.contains(f) {
            let stale = dest_dir.join(f);
            if stale.exists() {
                fs::remove_file(&stale).map_err(|e| {
                    SyncFailure::domain(
                        "sprite_sync_io",
                        format!("cannot remove stale {}: {e}", stale.display()),
                    )
                })?;
                removed.push(f.clone());
            }
        }
    }
    if old_sheet_sha != data.sheet_sha256 || !file_hash_is(&dest_sheet, &data.sheet_sha256) {
        copy_verified(&source_dir.join(&data.sheet_file), &dest_sheet, &data.sheet_sha256)?;
        copied.push(data.sheet_file.clone());
    }
    if old_manifest_sha != data.manifest_sha256 {
        copy_verified(&source_dir.join(MANIFEST_NAME), &dest_manifest, &data.manifest_sha256)?;
        copied.push(MANIFEST_NAME.to_string());
    }
    sets_mut(&mut registry)?.insert(set_id.to_string(), entry_for(&data, &source_dir));
    save_registry(project_dir, &registry)?;
    Ok(outcome("updated", &data, project_dir, copied, removed))
}
