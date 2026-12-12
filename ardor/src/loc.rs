//! Group 21: localization — the pure domain machinery behind
//! the `loc_*` tools in `tools.rs`.
//!
//! A localization workspace is server-held state (one JSON
//! document per workspace in the server home, persisted by
//! `store::Store` under the same write-temp-then-rename
//! discipline as every other ardor document). It holds the
//! carrier census, the string inventory (carrier + scope tags,
//! translation status split draft/reviewed as a hard line), the
//! glossary, the image ledger (every OCR'd or pipeline-processed
//! image recorded by SHA-256), the artifact ledger, and the cue
//! intake items backed by the Tasks store (`tasks.rs`).
//!
//! Engine fencing (design §1.4): translation / OCR / pipeline
//! stages are operator-configured LOCAL commands only, named in
//! `loc-engines.json` in the server home. The config parser
//! refuses any entry naming an http(s) endpoint — at load, in
//! code — so no paid or hosted API can become load-bearing
//! through configuration drift. The server holds no model and
//! no key; it shells the configured command and records what
//! came back. Unconfigured engine = named refusal, never a
//! silent fallback.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::model::{canonical, sha256_hex};

/// Workspace document schema stamp.
pub const WORKSPACE_SCHEMA: &str = "ardor-localization/1";
/// Default overflow flag ratio (target chars / source chars).
pub const DEFAULT_OVERFLOW_RATIO: f64 = 1.5;
/// Bounded census walk (files visited), named per fleet law.
pub const MAX_CENSUS_FILES: usize = 100_000;
/// Image extensions the pipeline job processes.
pub const IMAGE_EXTS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];
/// Pipeline stage order (design §1.2): detect -> OCR ->
/// translate -> inpaint -> re-typeset.
pub const PIPELINE_STAGES: [&str; 5] = ["detect", "ocr", "translate", "inpaint", "typeset"];

/// A fresh workspace document over a build root.
pub fn blank_workspace(id: &str, build_root: &str, fingerprint: &Value) -> Value {
    json!({
        "schema": WORKSPACE_SCHEMA,
        "id": id,
        "build_root": build_root,
        "fingerprint": fingerprint,
        "census": null,
        "inventory": [],
        "glossary": [],
        "cues": [],
        "jobs": [],
        "images": [],
        "artifacts": [],
    })
}

/// SHA-256 of a file's bytes, hex — the ledger pin. Never taken
/// from the caller.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(sha256_bytes(&bytes))
}

/// SHA-256 of raw bytes, hex (file bytes may not be UTF-8, so
/// the text hasher in `model` cannot serve here).
pub fn sha256_bytes(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Engine fingerprint from build evidence (design §1.2,
/// `loc_open`): Unity Mono (a `Managed/` directory of managed
/// assemblies), Unity IL2CPP (`GameAssembly.dll` or an
/// `il2cpp_data` directory), Unity of unknown flavour
/// (`UnityPlayer.dll`), or other.
pub fn fingerprint(root: &Path) -> Value {
    let mut evidence: Vec<String> = Vec::new();
    let mut kind = "other";
    if root.join("GameAssembly.dll").is_file() {
        kind = "unity_il2cpp";
        evidence.push("GameAssembly.dll".to_string());
    }
    // A *_Data directory carrying il2cpp_data is IL2CPP evidence
    // even without the native library beside it.
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with("_Data") && entry.path().join("il2cpp_data").is_dir() {
                kind = "unity_il2cpp";
                evidence.push(format!("{name}/il2cpp_data"));
            }
        }
    }
    if kind == "other" {
        // Managed assemblies anywhere within two levels (the
        // usual <Game>_Data/Managed layout).
        if has_managed_dll(root, 0) {
            kind = "unity_mono";
            evidence.push("Managed/*.dll".to_string());
        } else if root.join("UnityPlayer.dll").is_file() {
            kind = "unity";
            evidence.push("UnityPlayer.dll".to_string());
        }
    }
    if kind == "unity_mono" && root.join("UnityPlayer.dll").is_file() {
        evidence.push("UnityPlayer.dll".to_string());
    }
    json!({"kind": kind, "evidence": evidence})
}

fn has_managed_dll(dir: &Path, depth: usize) -> bool {
    if depth > 2 {
        return false;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() == "Managed"
                && let Ok(inner) = fs::read_dir(&path)
                && inner
                    .flatten()
                    .any(|f| f.path().extension().is_some_and(|e| e == "dll"))
            {
                return true;
            }
            if has_managed_dll(&path, depth + 1) {
                return true;
            }
        }
    }
    false
}

/// One file's carrier class, from its path (design §1.2 census):
/// `assembly` (Managed/*.dll), `serialized_asset`
/// (*_Data/*.assets + .resS), `loose_text` (text files outside
/// the managed/data trees), `data_file` (anything else under a
/// *_Data directory), or `other`.
pub fn classify(rel: &Path) -> &'static str {
    let components: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    let ext = rel
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let in_managed = components.iter().any(|c| c == "Managed");
    let in_data = components.iter().any(|c| c.ends_with("_Data"));
    if in_managed && ext == "dll" {
        return "assembly";
    }
    if in_data && (ext == "assets" || ext == "ress") {
        return "serialized_asset";
    }
    if !in_managed
        && !in_data
        && matches!(
            ext.as_str(),
            "txt" | "json" | "xml" | "csv" | "tsv" | "ini" | "md"
        )
    {
        return "loose_text";
    }
    if in_data {
        return "data_file";
    }
    "other"
}

/// Whether a file can bear textures (serialized assets and
/// their resource streams, plus loose image files).
fn texture_bearing(rel: &Path) -> bool {
    let ext = rel
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "assets" | "ress") || IMAGE_EXTS.contains(&ext.as_str())
}

/// The filesystem carrier census over a build root (design
/// §1.2): classify + count + bytes per carrier, texture-bearing
/// file count, and the engine fingerprint. Pure filesystem
/// work; it does not parse Unity serialization.
pub fn census(root: &Path) -> Result<Value, String> {
    if !root.is_dir() {
        return Err(format!("build root is not a directory: {}", root.display()));
    }
    let mut carriers: BTreeMap<&'static str, (u64, u64)> = BTreeMap::new();
    let mut total_files: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut texture_files: u64 = 0;
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                if total_files as usize >= MAX_CENSUS_FILES {
                    return Err(format!(
                        "census bound exceeded: more than {MAX_CENSUS_FILES} files"
                    ));
                }
                let rel = path.strip_prefix(root).unwrap_or(&path);
                let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let carrier = classify(rel);
                let slot = carriers.entry(carrier).or_default();
                slot.0 += 1;
                slot.1 += bytes;
                total_files += 1;
                total_bytes += bytes;
                if texture_bearing(rel) {
                    texture_files += 1;
                }
            }
        }
    }
    let carrier_rows: Vec<Value> = carriers
        .iter()
        .map(|(name, (files, bytes))| json!({"carrier": name, "files": files, "bytes": bytes}))
        .collect();
    Ok(json!({
        "build_root": root.display().to_string(),
        "fingerprint": fingerprint(root),
        "carriers": carrier_rows,
        "total_files": total_files,
        "total_bytes": total_bytes,
        "texture_bearing_files": texture_files,
    }))
}

// ---------- engine configuration (design §1.4) ----------

/// One configured engine: a local command template plus its
/// kind (`translate`, `ocr`, `detect`, `inpaint`, `typeset`,
/// or the generic `stage`).
#[derive(Clone, Debug)]
pub struct Engine {
    pub name: String,
    pub kind: String,
    pub command: Vec<String>,
}

/// The parsed engines config. Empty = nothing configured.
#[derive(Clone, Debug, Default)]
pub struct EngineConfig {
    pub engines: Vec<Engine>,
}

pub const ENGINE_KINDS: [&str; 6] = ["translate", "ocr", "detect", "inpaint", "typeset", "stage"];

/// Parse `loc-engines.json`. The fence (design §1.4): any entry
/// naming an http(s) endpoint — an `endpoint` field, or a
/// command argument that is an http(s) URL — refuses the WHOLE
/// config at load. Only local commands exist here.
pub fn parse_engines(text: &str) -> Result<EngineConfig, String> {
    let parsed: Value = serde_json::from_str(text)
        .map_err(|e| format!("loc-engines.json is not valid JSON: {e}"))?;
    let Some(table) = parsed.get("engines").and_then(Value::as_object) else {
        return Err("loc-engines.json must hold an 'engines' object".to_string());
    };
    let mut engines = Vec::new();
    for (name, entry) in table {
        if entry.get("endpoint").is_some() {
            return Err(format!(
                "engine '{name}' names an endpoint: hosted engines are refused — local commands only"
            ));
        }
        let kind = entry
            .get("kind")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("engine '{name}' has no 'kind'"))?;
        if !ENGINE_KINDS.contains(&kind) {
            return Err(format!(
                "engine '{name}' kind must be one of {}: {kind}",
                ENGINE_KINDS.join(", ")
            ));
        }
        let Some(command) = entry.get("command").and_then(Value::as_array) else {
            return Err(format!("engine '{name}' must name a local 'command' array"));
        };
        let mut argv: Vec<String> = Vec::new();
        for arg in command {
            let Some(arg) = arg.as_str() else {
                return Err(format!("engine '{name}' command arguments must be strings"));
            };
            if arg.starts_with("http://") || arg.starts_with("https://") {
                return Err(format!(
                    "engine '{name}' names an http(s) endpoint: hosted engines are refused — local commands only"
                ));
            }
            argv.push(arg.to_string());
        }
        if argv.is_empty() {
            return Err(format!("engine '{name}' command must not be empty"));
        }
        engines.push(Engine {
            name: name.clone(),
            kind: kind.to_string(),
            command: argv,
        });
    }
    Ok(EngineConfig { engines })
}

impl EngineConfig {
    /// Look an engine up by its configured name.
    pub fn by_name(&self, name: &str) -> Option<&Engine> {
        self.engines.iter().find(|e| e.name == name)
    }
    /// The first engine of a kind (pipeline stage resolution).
    pub fn by_kind(&self, kind: &str) -> Option<&Engine> {
        self.engines.iter().find(|e| e.kind == kind)
    }
}

/// Substitute `{key}` placeholders in one argument.
fn substitute(arg: &str, vars: &BTreeMap<&str, String>) -> String {
    let mut out = arg.to_string();
    for (key, value) in vars {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// Run one configured local command. Placeholders: `{file}`,
/// `{dir}`, `{out}`, `{text}`, `{id}`, `{source}`, `{target}`.
/// Optional stdin payload; stdout returned as text. A non-zero
/// exit is an error naming the engine — never a silent fallback.
pub fn run_engine(
    engine: &Engine,
    vars: &BTreeMap<&str, String>,
    stdin_payload: Option<&str>,
) -> Result<String, String> {
    let argv: Vec<String> = engine.command.iter().map(|a| substitute(a, vars)).collect();
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_payload.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "engine '{}' failed to start ({}): {e}",
            engine.name, argv[0]
        )
    })?;
    if let Some(payload) = stdin_payload {
        let mut stdin = child.stdin.take().expect("stdin piped");
        stdin
            .write_all(payload.as_bytes())
            .map_err(|e| format!("engine '{}' stdin write failed: {e}", engine.name))?;
        drop(stdin);
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("engine '{}' wait failed: {e}", engine.name))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "engine '{}' exited {}: {}",
            engine.name,
            output.status,
            stderr.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// The translation engine protocol (documented contract for
/// operator commands): stdin lines `id<TAB>source`, stdout
/// lines `id<TAB>target`. Returns id -> target for the lines
/// the engine answered.
pub fn run_translate_engine(
    engine: &Engine,
    entries: &[(String, String)],
) -> Result<BTreeMap<String, String>, String> {
    let mut payload = String::new();
    for (id, source) in entries {
        payload.push_str(id);
        payload.push('\t');
        payload.push_str(&source.replace(['\t', '\n'], " "));
        payload.push('\n');
    }
    let vars = BTreeMap::new();
    let stdout = run_engine(engine, &vars, Some(&payload))?;
    let mut out = BTreeMap::new();
    for line in stdout.lines() {
        if let Some((id, target)) = line.split_once('\t') {
            out.insert(id.to_string(), target.to_string());
        }
    }
    Ok(out)
}

// ---------- inventory / coverage helpers ----------

/// `{0}`-style format placeholders in a string, in order.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{'
            && let Some(end) = text[i..].find('}')
        {
            let inner = &text[i + 1..i + end];
            if !inner.is_empty()
                && inner
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == ',' || c == ':')
            {
                out.push(text[i..=i + end].to_string());
                i += end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// TMP / rich-text tags in a string (`<b>`, `</color>`, ...),
/// normalized to the tag name, in order.
pub fn tmp_tags(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let raw = &rest[start + 1..start + end];
        let name = raw
            .trim_start_matches('/')
            .split(['=', ' '])
            .next()
            .unwrap_or("");
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            let closing = raw.starts_with('/');
            out.push(if closing {
                format!("</{name}>")
            } else {
                format!("<{name}>")
            });
        }
        rest = &rest[start + end + 1..];
    }
    out
}

fn sorted(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values
}

/// Template-integrity defects between a source string and its
/// translation: `{0}` placeholder multiset and TMP tag multiset
/// must match exactly — a mismatch is a defect, not a warning
/// (design §1.2, `loc_coverage`).
pub fn template_defects(id: &str, source: &str, target: &str) -> Vec<Value> {
    let mut defects = Vec::new();
    if sorted(placeholders(source)) != sorted(placeholders(target)) {
        defects.push(json!({
            "entry": id,
            "kind": "placeholder_mismatch",
            "source_placeholders": placeholders(source),
            "target_placeholders": placeholders(target),
        }));
    }
    if sorted(tmp_tags(source)) != sorted(tmp_tags(target)) {
        defects.push(json!({
            "entry": id,
            "kind": "tmp_tag_mismatch",
            "source_tags": tmp_tags(source),
            "target_tags": tmp_tags(target),
        }));
    }
    defects
}

/// The inventory hash a pack manifest pins: canonical JSON of
/// the inventory array, SHA-256.
pub fn inventory_hash(inventory: &Value) -> String {
    sha256_hex(&canonical(inventory))
}

/// Coverage accounting over a workspace's inventory (design
/// §1.2): every entry accounted by status, carrier and scope;
/// template-integrity defects; overflow flags at the stated
/// ratio.
pub fn coverage(workspace: &Value, overflow_ratio: f64) -> Value {
    let empty: Vec<Value> = Vec::new();
    let inventory = workspace
        .get("inventory")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut by_status: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_carrier: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_scope: BTreeMap<String, u64> = BTreeMap::new();
    let mut defects: Vec<Value> = Vec::new();
    let mut overflow: Vec<Value> = Vec::new();
    let mut missing_player_facing: Vec<String> = Vec::new();
    for entry in inventory {
        let status = entry
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("missing");
        *by_status.entry(status.to_string()).or_default() += 1;
        if let Some(carrier) = entry.get("carrier").and_then(Value::as_str) {
            *by_carrier.entry(carrier.to_string()).or_default() += 1;
        }
        if let Some(scope) = entry.get("scope").and_then(Value::as_str) {
            *by_scope.entry(scope.to_string()).or_default() += 1;
        }
        let id = entry.get("id").and_then(Value::as_str).unwrap_or("");
        let source = entry.get("source").and_then(Value::as_str).unwrap_or("");
        if status == "missing"
            && entry.get("scope").and_then(Value::as_str) == Some("player_facing")
        {
            missing_player_facing.push(id.to_string());
        }
        if let Some(target) = entry.get("target").and_then(Value::as_str) {
            defects.extend(template_defects(id, source, target));
            let source_chars = source.chars().count();
            let target_chars = target.chars().count();
            if source_chars > 0 {
                let ratio = target_chars as f64 / source_chars as f64;
                if ratio > overflow_ratio {
                    overflow.push(json!({
                        "entry": id,
                        "ratio": (ratio * 100.0).round() / 100.0,
                        "source_chars": source_chars,
                        "target_chars": target_chars,
                    }));
                }
            }
        }
    }
    let total = inventory.len() as u64;
    let accounted: u64 = by_status.values().sum();
    json!({
        "total_entries": total,
        "accounted": accounted,
        "by_status": by_status,
        "by_carrier": by_carrier,
        "by_scope": by_scope,
        "missing_player_facing": missing_player_facing,
        "defects": defects,
        "defect_count": defects.len(),
        "overflow_ratio": overflow_ratio,
        "overflow_flags": overflow,
        "verdict": if defects.is_empty() && missing_player_facing.is_empty() { "complete" } else { "incomplete" },
    })
}

/// Whether an entry counts as player-facing for pack gating.
fn is_player_facing(entry: &Value) -> bool {
    entry.get("scope").and_then(Value::as_str) == Some("player_facing")
}

/// Assemble the XUnity pack (design §1.2): the AutoTranslator
/// translation file (exact source -> target lines, templates in
/// `{0}` form as extracted), a BepInEx config with live MT
/// disabled/local-only, and a pack manifest. Refuses on
/// incomplete player-facing coverage unless `allow_partial`;
/// drafts are packed only under `include_drafts`, and the
/// manifest states both facts.
pub fn pack_xunity(
    workspace: &Value,
    out_dir: &Path,
    include_drafts: bool,
    allow_partial: bool,
) -> Result<Value, String> {
    let empty: Vec<Value> = Vec::new();
    let inventory = workspace
        .get("inventory")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut lines: Vec<String> = Vec::new();
    let mut packed_reviewed: u64 = 0;
    let mut packed_drafts: u64 = 0;
    let mut gaps: Vec<String> = Vec::new();
    for entry in inventory {
        let id = entry.get("id").and_then(Value::as_str).unwrap_or("");
        let status = entry
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("missing");
        let packable = status == "reviewed" || (include_drafts && status == "draft");
        if packable {
            let source = entry.get("source").and_then(Value::as_str).unwrap_or("");
            let target = entry.get("target").and_then(Value::as_str).unwrap_or("");
            // One line per entry: newlines cannot ride the
            // AutoTranslator line format, so they flatten to
            // spaces in the packed line only (the store keeps
            // the exact strings).
            let flat = |s: &str| s.replace(['\r', '\n'], " ");
            lines.push(format!("{}={}", flat(source), flat(target)));
            if status == "reviewed" {
                packed_reviewed += 1;
            } else {
                packed_drafts += 1;
            }
        } else if is_player_facing(entry) {
            gaps.push(id.to_string());
        }
    }
    if !gaps.is_empty() && !allow_partial {
        return Err(format!(
            "player-facing coverage incomplete: {} entr{} unpacked ({}); pass allow_partial to pack anyway",
            gaps.len(),
            if gaps.len() == 1 { "y" } else { "ies" },
            gaps.join(", ")
        ));
    }
    let text_dir = out_dir.join("Translation").join("en").join("Text");
    fs::create_dir_all(&text_dir)
        .map_err(|e| format!("cannot create {}: {e}", text_dir.display()))?;
    let text_path = text_dir.join("_AutoGeneratedTranslations.txt");
    fs::write(&text_path, format!("{}\n", lines.join("\n")))
        .map_err(|e| format!("cannot write {}: {e}", text_path.display()))?;
    let config_dir = out_dir.join("BepInEx").join("config");
    fs::create_dir_all(&config_dir)
        .map_err(|e| format!("cannot create {}: {e}", config_dir.display()))?;
    let config_path = config_dir.join("AutoTranslatorConfig.ini");
    // Live MT is OFF: no endpoint is named anywhere in this
    // config, and fallback translation is disabled — the pack's
    // pre-populated text file is the only translation source.
    let config_text = "\
[General]\n\
Language=en\n\
FromLanguage=ja\n\
[Service]\n\
Endpoint=\n\
FallbackEndpoint=\n\
[Behaviour]\n\
EnableFallbackTranslation=False\n\
MaxCharactersPerTranslation=10000\n\
EnableIMGUI=False\n\
EnableTextMeshPro=False\n";
    fs::write(&config_path, config_text)
        .map_err(|e| format!("cannot write {}: {e}", config_path.display()))?;
    let manifest = json!({
        "format": "ardor-xunity-pack/1",
        "workspace": workspace.get("id"),
        "entries_packed": packed_reviewed + packed_drafts,
        "packed_reviewed": packed_reviewed,
        "packed_drafts": packed_drafts,
        "includes_drafts": include_drafts && packed_drafts > 0,
        "partial": !gaps.is_empty(),
        "gaps": gaps,
        "inventory_sha256": inventory_hash(&Value::Array(inventory.clone())),
        "files": [
            {"path": "Translation/en/Text/_AutoGeneratedTranslations.txt", "role": "translations"},
            {"path": "BepInEx/config/AutoTranslatorConfig.ini", "role": "config", "live_mt": "off"},
        ],
        "image_override_slots": 1,
    });
    let manifest_path = out_dir.join("pack-manifest.json");
    fs::write(
        &manifest_path,
        format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).expect("manifest serializes")
        ),
    )
    .map_err(|e| format!("cannot write {}: {e}", manifest_path.display()))?;
    Ok(manifest)
}

/// Ensure a workspace field holds an array; return it mutably.
pub fn array_mut<'a>(workspace: &'a mut Value, key: &str) -> &'a mut Vec<Value> {
    let object = workspace.as_object_mut().expect("workspace is an object");
    object
        .entry(key.to_string())
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("workspace field is an array")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ardor-loc-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Game_Data/Managed")).unwrap();
        fs::write(dir.join("Game_Data/Managed/Assembly-CSharp.dll"), b"MZ").unwrap();
        fs::write(dir.join("Game_Data/globalgamemanagers.assets"), b"unity").unwrap();
        fs::write(dir.join("Game_Data/globalgamemanagers.assets.resS"), b"res").unwrap();
        fs::write(dir.join("readme.txt"), b"hello").unwrap();
        dir
    }

    // validation half
    #[test]
    fn census_classifies_carriers_and_fingerprints_mono() {
        let root = fixture_root("census");
        let out = census(&root).unwrap();
        assert_eq!(out["fingerprint"]["kind"], "unity_mono");
        assert_eq!(out["total_files"], 4);
        assert_eq!(out["texture_bearing_files"], 2);
        let carriers = out["carriers"].as_array().unwrap();
        let by_name = |n: &str| {
            carriers
                .iter()
                .find(|c| c["carrier"] == n)
                .map(|c| c["files"].as_u64().unwrap())
        };
        assert_eq!(by_name("assembly"), Some(1));
        assert_eq!(by_name("serialized_asset"), Some(2));
        assert_eq!(by_name("loose_text"), Some(1));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn template_defects_match_placeholders_and_tags() {
        assert!(template_defects("a", "HP {0}", "HP {0}").is_empty());
        let defects = template_defects("a", "<b>{0}</b> left", "restant");
        assert_eq!(defects.len(), 2);
    }

    // adversarial half
    #[test]
    fn engine_config_refuses_http_endpoints() {
        let by_field = parse_engines(
            r#"{"engines":{"x":{"kind":"translate","endpoint":"https://example.invalid","command":["x"]}}}"#,
        );
        assert!(by_field.is_err());
        let by_arg = parse_engines(
            r#"{"engines":{"x":{"kind":"ocr","command":["curl","https://example.invalid/ocr"]}}}"#,
        );
        assert!(by_arg.is_err());
        let local =
            parse_engines(r#"{"engines":{"x":{"kind":"ocr","command":["/bin/echo","{file}"]}}}"#)
                .unwrap();
        assert_eq!(local.by_kind("ocr").unwrap().name, "x");
    }

    #[test]
    fn pack_refuses_incomplete_player_facing_coverage() {
        let ws = json!({
            "id": "demo",
            "inventory": [
                {"id": "a", "source": "yes", "target": "oui", "status": "reviewed", "scope": "player_facing", "carrier": "code"},
                {"id": "b", "source": "no", "status": "missing", "scope": "player_facing", "carrier": "code"}
            ]
        });
        let out = std::env::temp_dir().join(format!("ardor-loc-pack-{}", std::process::id()));
        let err = pack_xunity(&ws, &out, false, false).unwrap_err();
        assert!(err.contains("incomplete"), "{err}");
        let manifest = pack_xunity(&ws, &out, false, true).unwrap();
        assert_eq!(manifest["partial"], true);
        assert_eq!(manifest["gaps"], json!(["b"]));
        let _ = fs::remove_dir_all(&out);
    }
}
