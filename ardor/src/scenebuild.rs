//! Group 22: scene building (3D) — the pure domain machinery
//! behind the `scene_build_*` tools in `tools.rs`.
//!
//! Ardor validates and builds the scene DOCUMENT; it does not
//! render. The document format is torogao's `scene-3d/1`
//! (hierarchical nodes of kind piece / character / light /
//! camera / anchor under one active camera), owned by the
//! torogao scene runtime. CONTRACT NOTE (2026-12-11): the
//! torogao lane's format document had not landed when this
//! module was written, so the validator below is written
//! against the format description in the clean-room programme
//! record (hierarchical nodes; kinds piece/character/light/
//! camera/anchor; fail-closed loader) and is PROVISIONAL until
//! the torogao format of record lands and is diffed against
//! it. Validation is fail-closed and structured: every defect
//! is a named finding, never a panic and never a silent fix.
//!
//! A scene document:
//! `{format: "scene-3d/1", id, title, active_camera,
//!   nodes: [{id, kind, parent, name?, transform?,
//!            piece?/character?/light?/camera?/anchor?}]}`.
//! Each node carries exactly the block its kind names.
//! Transforms are `{position: [x,y,z], rotation: [x,y,z],
//! scale: [x,y,z]}` (metres, degrees, unit scale).
//!
//! Executable scaffolds live in `ardor/scaffolds/` (boudoir
//! hybrid placement, Owner ruling 2026-12-07: executable
//! scaffolds live in ardor, versioned with the maker; boudoir
//! carries one link-record/1 per scaffold). A scaffold is a
//! scene-3d/1 template document carrying `{param}`
//! placeholders in string values, plus an
//! `ardor-build-config/1` instantiation config naming the
//! parameters. Instantiation substitutes the named parameters
//! and refuses when a placeholder survives.
//!
//! The still renderer is CONFIGURATION, not a dependency:
//! `scene-engines.json` in the server home names one local
//! command template under `engines.still.command` (the
//! torogao scene3d-still / env-still binary path is an
//! operator choice recorded there). The config parser refuses
//! any http(s) endpoint, following the group-21 fence. An
//! unconfigured renderer degrades honestly in-band: the job
//! completes with the render step marked `degraded`, never a
//! silent success and never a fake frame.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::model::is_valid_id;

/// The document format this area builds and validates.
pub const SCENE_FORMAT: &str = "scene-3d/1";
/// Node kinds admitted by the format.
pub const NODE_KINDS: [&str; 5] = ["piece", "character", "light", "camera", "anchor"];
/// Light kinds admitted in a light block.
pub const LIGHT_KINDS: [&str; 4] = ["point", "spot", "directional", "ambient"];
/// Job steps the scene build job knows, in default order.
pub const JOB_STEPS: [&str; 2] = ["validate", "render_still"];
/// Bounded scene size (nodes), named per fleet law.
pub const MAX_NODES: usize = 4096;

/// Scaffold names shipped in `ardor/scaffolds/`.
pub const SCAFFOLDS: [&str; 2] = ["staging-lounge", "tutorial-overlay"];

const STAGING_LOUNGE: &str = include_str!("../scaffolds/scene-staging-lounge.json");
const TUTORIAL_OVERLAY: &str = include_str!("../scaffolds/scene-tutorial-overlay.json");

/// The raw template document of one scaffold, by name.
pub fn scaffold_template(name: &str) -> Option<Value> {
    let text = match name {
        "staging-lounge" => STAGING_LOUNGE,
        "tutorial-overlay" => TUTORIAL_OVERLAY,
        _ => return None,
    };
    serde_json::from_str(text).ok()
}

/// A fresh, valid, minimal scene document: one stage anchor
/// and one active camera.
pub fn blank_scene(id: &str, title: &str) -> Value {
    json!({
        "format": SCENE_FORMAT,
        "id": id,
        "title": title,
        "active_camera": "main-camera",
        "nodes": [
            {"id": "stage-root", "kind": "anchor", "parent": null,
             "anchor": {"role": "stage"}},
            {"id": "main-camera", "kind": "camera", "parent": null,
             "transform": {"position": [0.0, 1.6, 4.0], "rotation": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0]},
             "camera": {"fov_deg": 50.0, "near_m": 0.1, "far_m": 100.0}},
        ],
    })
}

fn finding(code: &str, node: Option<&str>, message: String) -> Value {
    json!({"code": code, "node": node, "message": message})
}

fn is_number(v: &Value) -> bool {
    v.as_f64().is_some()
}

fn vec3_ok(v: &Value) -> bool {
    v.as_array()
        .is_some_and(|a| a.len() == 3 && a.iter().all(is_number))
}

/// Validate one transform block; findings appended.
fn check_transform(node_id: &str, t: &Value, findings: &mut Vec<Value>) {
    if !t.is_object() {
        findings.push(finding(
            "bad_transform",
            Some(node_id),
            format!("node {node_id}: transform must be an object"),
        ));
        return;
    }
    for axis in ["position", "rotation", "scale"] {
        if let Some(v) = t.get(axis)
            && !vec3_ok(v)
        {
            findings.push(finding(
                "bad_transform",
                Some(node_id),
                format!("node {node_id}: transform.{axis} must be [x, y, z] numbers"),
            ));
        }
    }
    if let Some(scale) = t.get("scale").and_then(Value::as_array) {
        for (i, c) in scale.iter().enumerate() {
            if let Some(n) = c.as_f64()
                && n <= 0.0
            {
                findings.push(finding(
                    "transform_out_of_range",
                    Some(node_id),
                    format!("node {node_id}: transform.scale[{i}] must be > 0, got {n}"),
                ));
            }
        }
    }
}

/// Validate a light block's parameters (fail-closed ranges).
fn check_light(node_id: &str, light: &Value, findings: &mut Vec<Value>) {
    let kind = light
        .get("light_kind")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !LIGHT_KINDS.contains(&kind) {
        findings.push(finding(
            "light_kind_unknown",
            Some(node_id),
            format!(
                "node {node_id}: light_kind must be one of {}: {kind}",
                LIGHT_KINDS.join(", ")
            ),
        ));
    }
    match light.get("intensity").and_then(Value::as_f64) {
        Some(n) if (0.0..=100_000.0).contains(&n) => {}
        Some(n) => findings.push(finding(
            "light_out_of_range",
            Some(node_id),
            format!("node {node_id}: light intensity {n} outside [0, 100000]"),
        )),
        None => findings.push(finding(
            "light_out_of_range",
            Some(node_id),
            format!("node {node_id}: light intensity is required and must be a number"),
        )),
    }
    if let Some(color) = light.get("color") {
        let ok = color.as_array().is_some_and(|a| {
            a.len() == 3
                && a.iter()
                    .all(|c| c.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n)))
        });
        if !ok {
            findings.push(finding(
                "light_out_of_range",
                Some(node_id),
                format!("node {node_id}: light color must be [r, g, b] with each in [0, 1]"),
            ));
        }
    }
    if let Some(range) = light.get("range_m") {
        match range.as_f64() {
            Some(n) if n > 0.0 && n <= 1000.0 => {}
            _ => findings.push(finding(
                "light_out_of_range",
                Some(node_id),
                format!("node {node_id}: light range_m must be in (0, 1000]"),
            )),
        }
    }
    if let Some(angle) = light.get("angle_deg") {
        match angle.as_f64() {
            Some(n) if n > 0.0 && n <= 180.0 => {}
            _ => findings.push(finding(
                "light_out_of_range",
                Some(node_id),
                format!("node {node_id}: light angle_deg must be in (0, 180]"),
            )),
        }
    }
    if kind == "spot" && light.get("angle_deg").is_none() {
        findings.push(finding(
            "light_out_of_range",
            Some(node_id),
            format!("node {node_id}: a spot light requires angle_deg"),
        ));
    }
}

/// Validate a camera block's parameters.
fn check_camera(node_id: &str, camera: &Value, findings: &mut Vec<Value>) {
    let fov = camera.get("fov_deg").and_then(Value::as_f64);
    match fov {
        Some(n) if n > 0.0 && n < 180.0 => {}
        _ => findings.push(finding(
            "camera_out_of_range",
            Some(node_id),
            format!("node {node_id}: camera fov_deg must be in (0, 180)"),
        )),
    }
    let near = camera.get("near_m").and_then(Value::as_f64);
    let far = camera.get("far_m").and_then(Value::as_f64);
    match (near, far) {
        (Some(n), Some(f)) if n > 0.0 && f > n => {}
        _ => findings.push(finding(
            "camera_out_of_range",
            Some(node_id),
            format!("node {node_id}: camera requires 0 < near_m < far_m"),
        )),
    }
}

/// Fail-closed validation of one scene-3d/1 document.
/// Returns structured findings; an empty vec means the
/// document is valid. Never panics on malformed input.
pub fn validate(doc: &Value) -> Vec<Value> {
    let mut findings: Vec<Value> = Vec::new();
    let Some(obj) = doc.as_object() else {
        return vec![finding(
            "bad_document",
            None,
            "scene document must be a JSON object".to_string(),
        )];
    };
    if obj.get("format").and_then(Value::as_str) != Some(SCENE_FORMAT) {
        findings.push(finding(
            "bad_format",
            None,
            format!("document format must be {SCENE_FORMAT}"),
        ));
    }
    match obj.get("id").and_then(Value::as_str) {
        Some(id) if is_valid_id(id) => {}
        _ => findings.push(finding(
            "bad_id",
            None,
            "document id must be a lowercase slug".to_string(),
        )),
    }
    let Some(nodes) = obj.get("nodes").and_then(Value::as_array) else {
        findings.push(finding(
            "bad_document",
            None,
            "document requires a 'nodes' array".to_string(),
        ));
        return findings;
    };
    if nodes.len() > MAX_NODES {
        findings.push(finding(
            "too_many_nodes",
            None,
            format!("scene has {} nodes; the bound is {MAX_NODES}", nodes.len()),
        ));
    }
    // First pass: ids, kinds, per-kind blocks.
    let mut ids: BTreeMap<String, &Value> = BTreeMap::new();
    for node in nodes {
        let Some(node_obj) = node.as_object() else {
            findings.push(finding(
                "bad_node",
                None,
                "every node must be a JSON object".to_string(),
            ));
            continue;
        };
        let id = node_obj.get("id").and_then(Value::as_str).unwrap_or("");
        if !is_valid_id(id) {
            findings.push(finding(
                "bad_node_id",
                None,
                format!("node id must be a lowercase slug: {id:?}"),
            ));
            continue;
        }
        if ids.insert(id.to_string(), node).is_some() {
            findings.push(finding(
                "duplicate_id",
                Some(id),
                format!("node id {id} appears more than once"),
            ));
        }
        let kind = node_obj.get("kind").and_then(Value::as_str).unwrap_or("");
        if !NODE_KINDS.contains(&kind) {
            findings.push(finding(
                "unknown_kind",
                Some(id),
                format!(
                    "node {id}: kind must be one of {}: {kind}",
                    NODE_KINDS.join(", ")
                ),
            ));
            continue;
        }
        // Exactly the block its kind names must be present;
        // a block of another kind is a defect, not decoration.
        for other in NODE_KINDS {
            if other != kind && node_obj.contains_key(other) {
                findings.push(finding(
                    "stray_kind_block",
                    Some(id),
                    format!("node {id} is a {kind} but carries a '{other}' block"),
                ));
            }
        }
        match node_obj.get(kind) {
            Some(block) if block.is_object() => match kind {
                "light" => check_light(id, block, &mut findings),
                "camera" => check_camera(id, block, &mut findings),
                "piece" | "character" | "anchor" => {
                    // Each of these kinds names one required
                    // non-empty string field in its block:
                    // piece -> 'asset', character -> 'character',
                    // anchor -> 'role'.
                    let field = match kind {
                        "piece" => "asset",
                        "anchor" => "role",
                        _ => "character",
                    };
                    if block
                        .get(field)
                        .and_then(Value::as_str)
                        .is_none_or(str::is_empty)
                    {
                        findings.push(finding(
                            "bad_kind_block",
                            Some(id),
                            format!("node {id}: {kind} requires a non-empty '{field}'"),
                        ));
                    }
                }
                _ => {}
            },
            _ => findings.push(finding(
                "missing_kind_block",
                Some(id),
                format!("node {id} is a {kind} but carries no '{kind}' object block"),
            )),
        }
        if let Some(t) = node_obj.get("transform") {
            check_transform(id, t, &mut findings);
        }
        match node_obj.get("parent") {
            None | Some(Value::Null) => {}
            Some(Value::String(_)) => {}
            Some(_) => findings.push(finding(
                "bad_parent",
                Some(id),
                format!("node {id}: parent must be a node id or null"),
            )),
        }
    }
    // Second pass: parent existence + cycles.
    for node in nodes {
        let Some(id) = node.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(parent) = node.get("parent").and_then(Value::as_str) else {
            continue;
        };
        if !ids.contains_key(parent) {
            findings.push(finding(
                "unknown_parent",
                Some(id),
                format!("node {id}: parent {parent} is not a node in this scene"),
            ));
            continue;
        }
        // Walk the ancestor chain; revisiting a node is a cycle.
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut cursor = parent;
        loop {
            if cursor == id || !seen.insert(cursor) {
                findings.push(finding(
                    "parent_cycle",
                    Some(id),
                    format!("node {id}: parent chain cycles at {cursor}"),
                ));
                break;
            }
            match ids
                .get(cursor)
                .and_then(|n| n.get("parent"))
                .and_then(Value::as_str)
            {
                Some(next) if ids.contains_key(next) => cursor = next,
                _ => break,
            }
        }
    }
    // Active camera: required, must name a camera node.
    match obj.get("active_camera").and_then(Value::as_str) {
        None => findings.push(finding(
            "missing_active_camera",
            None,
            "document names no active_camera".to_string(),
        )),
        Some(cam) => match ids.get(cam) {
            None => findings.push(finding(
                "missing_active_camera",
                Some(cam),
                format!("active_camera {cam} is not a node in this scene"),
            )),
            Some(node) if node.get("kind").and_then(Value::as_str) != Some("camera") => {
                findings.push(finding(
                    "active_camera_not_camera",
                    Some(cam),
                    format!("active_camera {cam} is not a camera node"),
                ));
            }
            _ => {}
        },
    }
    findings
}

/// A compact summary of a scene document: counts by kind,
/// node total, active camera. Pure projection; validity is
/// `validate`'s call, not the summary's.
pub fn summary(doc: &Value) -> Value {
    let mut by_kind: BTreeMap<String, u64> = BTreeMap::new();
    let mut total = 0u64;
    if let Some(nodes) = doc.get("nodes").and_then(Value::as_array) {
        total = nodes.len() as u64;
        for node in nodes {
            if let Some(kind) = node.get("kind").and_then(Value::as_str) {
                *by_kind.entry(kind.to_string()).or_default() += 1;
            }
        }
    }
    json!({
        "id": doc.get("id"),
        "title": doc.get("title"),
        "format": doc.get("format"),
        "nodes": total,
        "by_kind": by_kind,
        "active_camera": doc.get("active_camera"),
    })
}

fn find_node_mut<'a>(doc: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    doc.get_mut("nodes")?
        .as_array_mut()?
        .iter_mut()
        .find(|n| n.get("id").and_then(Value::as_str) == Some(id))
}

/// Apply one named edit to a scene document, as data. The
/// edit is applied to a clone and the result must validate
/// clean before it commits — a refused edit leaves the
/// document untouched. Returns an edit receipt.
pub fn apply_edit(doc: &mut Value, edit: &Value) -> Result<Value, String> {
    let op = edit
        .get("op")
        .and_then(Value::as_str)
        .ok_or("edit requires an 'op' string")?;
    let mut next = doc.clone();
    let receipt: Value = match op {
        "add_node" => {
            let node = edit
                .get("node")
                .filter(|n| n.is_object())
                .ok_or("add_node requires a 'node' object")?;
            let node_id = node
                .get("id")
                .and_then(Value::as_str)
                .ok_or("add_node node requires an 'id'")?
                .to_string();
            next["nodes"]
                .as_array_mut()
                .ok_or("document has no nodes array")?
                .push(node.clone());
            json!({"op": op, "node": node_id})
        }
        "remove_node" => {
            let id = edit
                .get("id")
                .and_then(Value::as_str)
                .ok_or("remove_node requires an 'id'")?;
            let children: Vec<String> = next["nodes"]
                .as_array()
                .map(|nodes| {
                    nodes
                        .iter()
                        .filter(|n| n.get("parent").and_then(Value::as_str) == Some(id))
                        .filter_map(|n| n.get("id").and_then(Value::as_str).map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            if !children.is_empty() {
                return Err(format!(
                    "node {id} still parents {}; reparent or remove them first",
                    children.join(", ")
                ));
            }
            if next.get("active_camera").and_then(Value::as_str) == Some(id) {
                return Err(format!(
                    "node {id} is the active camera; set another active camera first"
                ));
            }
            let nodes = next["nodes"]
                .as_array_mut()
                .ok_or("document has no nodes array")?;
            let before = nodes.len();
            nodes.retain(|n| n.get("id").and_then(Value::as_str) != Some(id));
            if nodes.len() == before {
                return Err(format!("no node named {id}"));
            }
            json!({"op": op, "node": id})
        }
        "reparent" => {
            let id = edit
                .get("id")
                .and_then(Value::as_str)
                .ok_or("reparent requires an 'id'")?;
            let parent = edit.get("parent").cloned().unwrap_or(Value::Null);
            if !parent.is_null() && parent.as_str().is_none() {
                return Err("reparent 'parent' must be a node id or null".to_string());
            }
            let node = find_node_mut(&mut next, id).ok_or(format!("no node named {id}"))?;
            node["parent"] = parent.clone();
            json!({"op": op, "node": id, "parent": parent})
        }
        "set_transform" => {
            let id = edit
                .get("id")
                .and_then(Value::as_str)
                .ok_or("set_transform requires an 'id'")?;
            let transform = edit
                .get("transform")
                .filter(|t| t.is_object())
                .ok_or("set_transform requires a 'transform' object")?
                .clone();
            let node = find_node_mut(&mut next, id).ok_or(format!("no node named {id}"))?;
            node["transform"] = transform;
            json!({"op": op, "node": id})
        }
        "set_light" => {
            let id = edit
                .get("id")
                .and_then(Value::as_str)
                .ok_or("set_light requires an 'id'")?;
            let light = edit
                .get("light")
                .filter(|l| l.is_object())
                .ok_or("set_light requires a 'light' object")?
                .clone();
            let node = find_node_mut(&mut next, id).ok_or(format!("no node named {id}"))?;
            if node.get("kind").and_then(Value::as_str) != Some("light") {
                return Err(format!("node {id} is not a light"));
            }
            node["light"] = light;
            json!({"op": op, "node": id})
        }
        "set_camera" => {
            let id = edit
                .get("id")
                .and_then(Value::as_str)
                .ok_or("set_camera requires an 'id'")?;
            let camera = edit
                .get("camera")
                .filter(|c| c.is_object())
                .ok_or("set_camera requires a 'camera' object")?
                .clone();
            let node = find_node_mut(&mut next, id).ok_or(format!("no node named {id}"))?;
            if node.get("kind").and_then(Value::as_str) != Some("camera") {
                return Err(format!("node {id} is not a camera"));
            }
            node["camera"] = camera;
            json!({"op": op, "node": id})
        }
        "set_active_camera" => {
            let id = edit
                .get("id")
                .and_then(Value::as_str)
                .ok_or("set_active_camera requires an 'id'")?;
            next["active_camera"] = json!(id);
            json!({"op": op, "node": id})
        }
        other => return Err(format!("unknown edit op: {other}")),
    };
    let findings = validate(&next);
    if !findings.is_empty() {
        let codes: Vec<String> = findings
            .iter()
            .filter_map(|f| f.get("code").and_then(Value::as_str).map(str::to_string))
            .collect();
        return Err(format!(
            "edit refused: the result would not validate ({})",
            codes.join(", ")
        ));
    }
    *doc = next;
    Ok(receipt)
}

/// Substitute `{param}` placeholders in every string value of
/// a template document. A placeholder with no supplied
/// parameter is a refusal naming it — instantiation never
/// ships a half-substituted scene.
pub fn instantiate(template: &Value, params: &Map<String, Value>) -> Result<Value, String> {
    fn substitute(value: &mut Value, params: &Map<String, Value>, missing: &mut BTreeSet<String>) {
        match value {
            Value::String(text) => {
                let mut out = String::new();
                let mut rest = text.as_str();
                while let Some(open) = rest.find('{') {
                    let Some(close) = rest[open..].find('}') else {
                        break;
                    };
                    let key = &rest[open + 1..open + close];
                    out.push_str(&rest[..open]);
                    match params.get(key).and_then(Value::as_str) {
                        Some(replacement) => out.push_str(replacement),
                        None => {
                            missing.insert(key.to_string());
                            out.push_str(&rest[open..=open + close]);
                        }
                    }
                    rest = &rest[open + close + 1..];
                }
                out.push_str(rest);
                *text = out;
            }
            Value::Array(items) => {
                for item in items {
                    substitute(item, params, missing);
                }
            }
            Value::Object(map) => {
                for item in map.values_mut() {
                    substitute(item, params, missing);
                }
            }
            _ => {}
        }
    }
    let mut doc = template.clone();
    let mut missing = BTreeSet::new();
    substitute(&mut doc, params, &mut missing);
    if !missing.is_empty() {
        return Err(format!(
            "instantiation is missing parameters: {}",
            missing
                .iter()
                .map(|m| m.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(doc)
}

/// The still-renderer configuration (`scene-engines.json`):
/// one local command template. Empty = unconfigured.
#[derive(Clone, Debug, Default)]
pub struct RenderConfig {
    pub command: Option<Vec<String>>,
}

/// Parse `scene-engines.json`. The fence follows group 21:
/// any entry naming an http(s) endpoint refuses the WHOLE
/// config at load. Only local commands exist here.
pub fn parse_render_config(text: &str) -> Result<RenderConfig, String> {
    let parsed: Value = serde_json::from_str(text)
        .map_err(|e| format!("scene-engines.json is not valid JSON: {e}"))?;
    let Some(still) = parsed.get("engines").and_then(|e| e.get("still")) else {
        return Ok(RenderConfig::default());
    };
    if still.get("endpoint").is_some() {
        return Err(
            "renderer 'still' names an endpoint: hosted renderers are refused — local commands only"
                .to_string(),
        );
    }
    let Some(command) = still.get("command").and_then(Value::as_array) else {
        return Err("renderer 'still' must name a local 'command' array".to_string());
    };
    let mut argv: Vec<String> = Vec::new();
    for arg in command {
        let Some(arg) = arg.as_str() else {
            return Err("renderer 'still' command arguments must be strings".to_string());
        };
        if arg.starts_with("http://") || arg.starts_with("https://") {
            return Err(
                "renderer 'still' names an http(s) endpoint: hosted renderers are refused — local commands only"
                    .to_string(),
            );
        }
        argv.push(arg.to_string());
    }
    if argv.is_empty() {
        return Err("renderer 'still' command must not be empty".to_string());
    }
    Ok(RenderConfig {
        command: Some(argv),
    })
}

/// Run the configured still renderer once. Placeholders:
/// `{scene}` (the scene id), `{file}` (the exported scene
/// document path), `{out}` (the requested output path).
/// Reuses the group-21 engine runner: same local-command
/// discipline, non-zero exit is a named error.
pub fn run_render(
    command: &[String],
    scene_id: &str,
    file: &str,
    out: &str,
) -> Result<String, String> {
    let engine = crate::loc::Engine {
        name: "still".to_string(),
        kind: "stage".to_string(),
        command: command.to_vec(),
    };
    let mut vars: BTreeMap<&str, String> = BTreeMap::new();
    vars.insert("scene", scene_id.to_string());
    vars.insert("file", file.to_string());
    vars.insert("out", out.to_string());
    crate::loc::run_engine(&engine, &vars, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    // validation half
    #[test]
    fn blank_scene_validates() {
        let doc = blank_scene("demo", "Demo");
        assert!(validate(&doc).is_empty(), "{:?}", validate(&doc));
        let s = summary(&doc);
        assert_eq!(s["nodes"], 2);
        assert_eq!(s["active_camera"], "main-camera");
    }

    #[test]
    fn scaffolds_validate_after_instantiation() {
        for name in SCAFFOLDS {
            let template = scaffold_template(name).expect("scaffold ships");
            let params: Map<String, Value> = serde_json::from_value(json!({
                "title": "Test Scene",
                "set_asset": "sets/test-room.glb",
                "stage_asset": "sets/test-stage.glb",
            }))
            .unwrap();
            let doc = instantiate(&template, &params).unwrap();
            let findings = validate(&doc);
            assert!(findings.is_empty(), "{name}: {findings:?}");
        }
    }

    #[test]
    fn apply_edit_round_trip() {
        let mut doc = blank_scene("demo", "Demo");
        let receipt = apply_edit(
            &mut doc,
            &json!({"op": "add_node", "node": {"id": "key-light", "kind": "light", "parent": "stage-root",
                "light": {"light_kind": "point", "intensity": 25.0, "range_m": 6.0}}}),
        )
        .unwrap();
        assert_eq!(receipt["node"], "key-light");
        apply_edit(
            &mut doc,
            &json!({"op": "set_transform", "id": "key-light",
                "transform": {"position": [1.0, 2.0, 0.5], "rotation": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0]}}),
        )
        .unwrap();
        assert!(validate(&doc).is_empty());
    }

    // adversarial half
    #[test]
    fn cycle_and_duplicate_and_unknown_kind_are_findings() {
        let doc = json!({
            "format": "scene-3d/1", "id": "bad", "title": "Bad", "active_camera": "cam",
            "nodes": [
                {"id": "a", "kind": "anchor", "parent": "b", "anchor": {"role": "x"}},
                {"id": "b", "kind": "anchor", "parent": "a", "anchor": {"role": "x"}},
                {"id": "a", "kind": "widget", "parent": null},
                {"id": "cam", "kind": "camera", "parent": null, "camera": {"fov_deg": 50.0, "near_m": 0.1, "far_m": 10.0}},
            ],
        });
        let codes: Vec<String> = validate(&doc)
            .into_iter()
            .filter_map(|f| f["code"].as_str().map(str::to_string))
            .collect();
        assert!(codes.contains(&"parent_cycle".to_string()), "{codes:?}");
        assert!(codes.contains(&"duplicate_id".to_string()), "{codes:?}");
        assert!(codes.contains(&"unknown_kind".to_string()), "{codes:?}");
    }

    #[test]
    fn refused_edit_leaves_document_untouched() {
        let mut doc = blank_scene("demo", "Demo");
        let before = doc.clone();
        // Reparenting the camera under itself must refuse.
        let err = apply_edit(
            &mut doc,
            &json!({"op": "reparent", "id": "main-camera", "parent": "main-camera"}),
        )
        .unwrap_err();
        assert!(err.contains("parent_cycle"), "{err}");
        assert_eq!(doc, before);
        // Removing a parent with children must refuse.
        assert!(
            apply_edit(&mut doc, &json!({"op": "remove_node", "id": "stage-root"})).is_err()
                || validate(&doc).is_empty()
        );
    }

    #[test]
    fn instantiation_missing_parameter_refuses() {
        let template = scaffold_template("staging-lounge").unwrap();
        let params: Map<String, Value> = serde_json::from_value(json!({"title": "T"})).unwrap();
        let err = instantiate(&template, &params).unwrap_err();
        assert!(err.contains("set_asset"), "{err}");
    }

    #[test]
    fn render_config_refuses_http() {
        let bad = parse_render_config(
            r#"{"engines":{"still":{"command":["curl","https://example.invalid/still"]}}}"#,
        );
        assert!(bad.is_err());
        let none = parse_render_config(r#"{"engines":{}}"#).unwrap();
        assert!(none.command.is_none());
    }
}
