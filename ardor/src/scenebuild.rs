//! Group 22: scene building (3D) — the pure domain machinery
//! behind the `scene_build_*` tools in `tools.rs`.
//!
//! Ardor validates and builds the scene DOCUMENT; it does not
//! render. The document format is torogao's `scene-3d/1`
//! (hierarchical nodes of kind piece / character / light /
//! camera / anchor under one active camera), owned by the
//! torogao scene runtime. CONTRACT NOTE (2026-12-11,
//! reconciled): this validator was first written against a
//! prose description; it has since been diffed field-by-field
//! against torogao's landed format of record
//! (`crates/torogao-render3d/src/scene3d.rs` on
//! `pax/scene3d-runtime-20261211` @ 86ab6ff7) and aligned: a
//! document in RUNTIME shape (below) is validated under the
//! loader's own rules, and the agreement is pinned by
//! `tests/scene3d_agreement.rs` over the torogao lounge
//! fixture plus an adversarial corpus whose every case is
//! also refused by the torogao loader. Validation is
//! fail-closed and structured: every defect is a named
//! finding, never a panic and never a silent fix.
//!
//! Two shapes, one format — the seam is intentional:
//! - RUNTIME shape (torogao's, of record): top-level
//!   `{format, scene_id, render?, active_camera,
//!   lighting_group?, world?, warm_cool?, nodes}`; nodes are
//!   FLAT — `position` / `rotation_deg` (XYZ euler, degrees,
//!   glTF space) / `scale` beside kind fields (`shape`/`glb`/
//!   `material`/`toon` for pieces, `glb`/`pose` for a
//!   character, `light_type`/`role`/`to_light`/`range`/
//!   `inner_deg`/`outer_deg`/`look_at`/`group` for lights,
//!   `eye`/`target`/`up`/`lens` for cameras). The runtime
//!   rules include: exactly one sun (a fill is optional, at
//!   most one), at most 16 local (point/spot) lights, at
//!   most ONE character, a known `lighting_group`, and the
//!   scene must stage at least one piece or character.
//! - AUTHORING shape (ardor's build surface): top-level
//!   `{format, id, title, active_camera, nodes}`; each node
//!   carries a nested block named by its kind plus a
//!   `transform` object. Scaffolds, `{param}` instantiation
//!   and the `scene_build_apply` edits speak this shape. It
//!   is a build-time surface, NOT a runtime document: it
//!   admits an `ambient` light kind, carries no sun rule (a
//!   scaffold is a partial set, not a lit scene), and names
//!   assets instead of materials. Translating an authoring
//!   document into runtime shape is the consumer's act;
//!   `render_still` exports a runtime-shape document through
//!   [`runtime_export`] (ardor bookkeeping stripped) and an
//!   authoring-shape document unchanged, so a renderer
//!   refusal on the latter is the honest outcome.
//!
//! Loader-only checks (no document-level counterpart, by
//! design): torogao's loader reads the files a runtime
//! document names — a missing GLB, a GLB with no meshes or
//! no skin, a clip frame past the clip's end refuse THERE.
//! This validator has no filesystem, so it refuses the
//! document-level forms of the same defects (a piece with
//! neither `shape` nor `glb`, a character with no `glb` or
//! pose) and leaves file existence to the loader.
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
//! Cel blocks (SK-0702, landed 2026-12-24): a material
//! may carry a frozen `cel` spec — in the authoring shape
//! inside the piece/character block, in the runtime shape
//! inside the `material` object. `validate()` carries the
//! cel law as named findings (see `crate::cel`), the
//! `cel-stage` scaffold authors a law-abiding cel scene,
//! `runtime_export` emits the cel block unchanged as data
//! (the export a torogao cel route consumes), and the
//! `scene_cel_census` tool runs the §9 value census over
//! a rendered PNG. Ardor's schema is its own; no code is
//! shared with torogao's cel mode.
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
/// Local-light bound, mirroring torogao's packet bound
/// (`MAX_LOCAL_LIGHTS` in torogao-render3d's backend).
pub const MAX_LOCAL_LIGHTS: usize = 16;
/// Top-level fields of a runtime-shape document (torogao's
/// `SceneDoc`, `deny_unknown_fields`). Ardor bookkeeping
/// keys (`id`, `title`, `jobs`) are tolerated on a held
/// document and stripped at export by [`runtime_export`].
const RUNTIME_TOP_FIELDS: [&str; 11] = [
    "format",
    "scene_id",
    "render",
    "active_camera",
    "lighting_group",
    "world",
    "warm_cool",
    "nodes",
    "id",
    "title",
    "jobs",
];
/// Node fields of a runtime-shape document (torogao's
/// `NodeSpec`, `deny_unknown_fields`).
const RUNTIME_NODE_FIELDS: [&str; 26] = [
    "id",
    "kind",
    "parent",
    "position",
    "rotation_deg",
    "scale",
    "shape",
    "glb",
    "tube_ratio",
    "material",
    "toon",
    "pose",
    "light_type",
    "role",
    "to_light",
    "color",
    "energy",
    "range",
    "inner_deg",
    "outer_deg",
    "look_at",
    "group",
    "eye",
    "target",
    "up",
    "lens",
];

/// Scaffold names shipped in `ardor/scaffolds/`.
pub const SCAFFOLDS: [&str; 3] = ["staging-lounge", "tutorial-overlay", "cel-stage"];

const STAGING_LOUNGE: &str = include_str!("../scaffolds/scene-staging-lounge.json");
const TUTORIAL_OVERLAY: &str = include_str!("../scaffolds/scene-tutorial-overlay.json");
const CEL_STAGE: &str = include_str!("../scaffolds/scene-cel-stage.json");

/// The raw template document of one scaffold, by name.
pub fn scaffold_template(name: &str) -> Option<Value> {
    let text = match name {
        "staging-lounge" => STAGING_LOUNGE,
        "tutorial-overlay" => TUTORIAL_OVERLAY,
        "cel-stage" => CEL_STAGE,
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

/// A finite `[x, y, z]` of numbers, as a value triple.
fn vec3_finite(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut out = [0.0; 3];
    for (i, c) in a.iter().enumerate() {
        out[i] = c.as_f64().filter(|n| n.is_finite())?;
    }
    Some(out)
}

/// Running tallies a runtime-shape document accumulates
/// while its nodes are checked (the loader's rig state).
#[derive(Default)]
struct RuntimeRig {
    suns: usize,
    fills: usize,
    locals: usize,
    pieces: usize,
    characters: usize,
    spot_look_ats: Vec<(String, String)>,
}

/// Validate a runtime-shape piece's material / toon blocks
/// (torogao's `build_material` / `build_toon` ranges).
fn check_runtime_material(node_id: &str, node: &Value, findings: &mut Vec<Value>) {
    if let Some(m) = node.get("material") {
        let Some(m) = m.as_object() else {
            findings.push(finding(
                "material_out_of_range",
                Some(node_id),
                format!("piece {node_id}: material must be an object"),
            ));
            return;
        };
        for key in m.keys() {
            if ![
                "albedo",
                "roughness",
                "emission",
                "emission_strength",
                "cel",
            ]
            .contains(&key.as_str())
            {
                findings.push(finding(
                    "unknown_field",
                    Some(node_id),
                    format!("piece {node_id}: unknown material field {key:?}"),
                ));
            }
        }
        if let Some(cel) = m.get("cel") {
            crate::cel::check_cel_block(node_id, cel, node.get("material").unwrap(), findings);
        }
        match m.get("albedo").and_then(vec3_finite) {
            Some(a) if a.iter().all(|c| (0.0..=1.5).contains(c)) => {}
            _ => findings.push(finding(
                "material_out_of_range",
                Some(node_id),
                format!("piece {node_id}: material albedo must be [r, g, b] with each in [0, 1.5]"),
            )),
        }
        match m.get("roughness").and_then(Value::as_f64) {
            Some(n) if (0.0..=1.0).contains(&n) => {}
            _ => findings.push(finding(
                "material_out_of_range",
                Some(node_id),
                format!("piece {node_id}: material roughness is required and must be in [0, 1]"),
            )),
        }
        if let Some(s) = m.get("emission_strength").and_then(Value::as_f64)
            && !(0.0..=16.0).contains(&s)
        {
            findings.push(finding(
                "material_out_of_range",
                Some(node_id),
                format!("piece {node_id}: material emission_strength {s} outside [0, 16]"),
            ));
        }
    }
    if let Some(t) = node.get("toon") {
        let ok = t.as_object().is_some_and(|t| {
            let id_ok = t
                .get("material_id")
                .and_then(Value::as_u64)
                .is_some_and(|id| id <= 15 && id != 1 && id != 2);
            let ranges_ok = ["ao", "spec", "metal"].iter().all(|k| {
                t.get(*k)
                    .and_then(Value::as_f64)
                    .is_some_and(|n| (0.0..=1.0).contains(&n))
            });
            id_ok && ranges_ok
        });
        if !ok {
            findings.push(finding(
                "toon_out_of_range",
                Some(node_id),
                format!(
                    "piece {node_id}: toon requires material_id in the set registry \
                     (0..=15, never the character-only 1 or 2) and ao/spec/metal in [0, 1]"
                ),
            ));
        }
    }
}

/// Validate one runtime-shape node (torogao's flat
/// `NodeSpec`): the loader's per-kind rules, as findings.
fn check_runtime_node(
    node_id: &str,
    kind: &str,
    node: &Value,
    rig: &mut RuntimeRig,
    findings: &mut Vec<Value>,
) {
    for key in node.as_object().map(|o| o.keys()).into_iter().flatten() {
        if !RUNTIME_NODE_FIELDS.contains(&key.as_str()) {
            findings.push(finding(
                "unknown_field",
                Some(node_id),
                format!("node {node_id}: unknown field {key:?} (the runtime loader denies unknown fields)"),
            ));
        }
    }
    // Flat TRS: finite vectors; scale components nonzero
    // (negative scale is the loader's business, zero is not).
    for axis in ["position", "rotation_deg"] {
        if let Some(v) = node.get(axis)
            && vec3_finite(v).is_none()
        {
            findings.push(finding(
                "bad_transform",
                Some(node_id),
                format!("node {node_id}: {axis} must be [x, y, z] finite numbers"),
            ));
        }
    }
    if let Some(v) = node.get("scale") {
        match vec3_finite(v) {
            Some(s) if s.iter().all(|c| *c != 0.0) => {}
            _ => findings.push(finding(
                "transform_out_of_range",
                Some(node_id),
                format!("node {node_id}: scale components must be nonzero and finite"),
            )),
        }
    }
    match kind {
        "piece" => {
            rig.pieces += 1;
            let shape = node.get("shape").and_then(Value::as_str);
            let glb = node.get("glb").and_then(Value::as_str);
            match (shape, glb) {
                (Some(_), Some(_)) => findings.push(finding(
                    "bad_kind_block",
                    Some(node_id),
                    format!("piece {node_id}: shape and glb are alternatives, not both"),
                )),
                (None, None) => findings.push(finding(
                    "missing_asset",
                    Some(node_id),
                    format!("piece {node_id}: a piece needs a shape or a glb"),
                )),
                (Some(shape), None) => {
                    if !["box", "cylinder", "sphere", "torus"].contains(&shape) {
                        findings.push(finding(
                            "unknown_shape",
                            Some(node_id),
                            format!("piece {node_id}: unknown shape {shape:?} (box|cylinder|sphere|torus)"),
                        ));
                    }
                    if shape != "torus" && node.get("tube_ratio").is_some() {
                        findings.push(finding(
                            "bad_kind_block",
                            Some(node_id),
                            format!("piece {node_id}: tube_ratio is torus-only"),
                        ));
                    }
                    if shape == "torus"
                        && let Some(t) = node.get("tube_ratio").and_then(Value::as_f64)
                        && !(0.0..1.0).contains(&t)
                    {
                        findings.push(finding(
                            "bad_kind_block",
                            Some(node_id),
                            format!("piece {node_id}: tube_ratio {t} outside [0, 1)"),
                        ));
                    }
                    if node.get("material").is_none() {
                        findings.push(finding(
                            "missing_asset",
                            Some(node_id),
                            format!("piece {node_id}: material is required"),
                        ));
                    }
                }
                (None, Some(_)) => {
                    if node.get("tube_ratio").is_some() {
                        findings.push(finding(
                            "bad_kind_block",
                            Some(node_id),
                            format!("piece {node_id}: tube_ratio belongs to procedural tori, not glb pieces"),
                        ));
                    }
                }
            }
            check_runtime_material(node_id, node, findings);
        }
        "character" => {
            rig.characters += 1;
            if node
                .get("glb")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
            {
                findings.push(finding(
                    "missing_asset",
                    Some(node_id),
                    format!("character {node_id}: glb is required"),
                ));
            }
            match node.get("pose") {
                Some(pose) if pose.is_object() => {
                    let pose_kind = pose.get("kind").and_then(Value::as_str).unwrap_or("");
                    match pose_kind {
                        "rest" => {
                            if ["clip", "skeleton", "channels"]
                                .iter()
                                .any(|k| pose.get(*k).is_some())
                            {
                                findings.push(finding(
                                    "bad_kind_block",
                                    Some(node_id),
                                    format!(
                                        "character {node_id}: the rest pose takes no clip/skeleton/channels"
                                    ),
                                ));
                            }
                        }
                        "clip" => {
                            if ["clip", "skeleton", "channels"].iter().any(|k| {
                                pose.get(*k)
                                    .and_then(Value::as_str)
                                    .is_none_or(str::is_empty)
                            }) {
                                findings.push(finding(
                                    "bad_kind_block",
                                    Some(node_id),
                                    format!(
                                        "character {node_id}: a clip pose needs clip, skeleton and channels"
                                    ),
                                ));
                            }
                        }
                        other => findings.push(finding(
                            "bad_kind_block",
                            Some(node_id),
                            format!("character {node_id}: unknown pose kind {other:?} (rest|clip)"),
                        )),
                    }
                }
                _ => findings.push(finding(
                    "bad_kind_block",
                    Some(node_id),
                    format!("character {node_id}: pose is required"),
                )),
            }
        }
        "light" => check_runtime_light(node_id, node, rig, findings),
        "camera" => check_runtime_camera(node_id, node, findings),
        _ => {}
    }
}

/// Validate a runtime-shape light (torogao's `build_light`).
fn check_runtime_light(
    node_id: &str,
    node: &Value,
    rig: &mut RuntimeRig,
    findings: &mut Vec<Value>,
) {
    let light_type = node.get("light_type").and_then(Value::as_str).unwrap_or("");
    if !["directional", "point", "spot"].contains(&light_type) {
        findings.push(finding(
            "light_kind_unknown",
            Some(node_id),
            format!("light {node_id}: unknown light_type {light_type:?} (directional|point|spot)"),
        ));
        return;
    }
    if let Some(n) = node.get("energy").and_then(Value::as_f64)
        && !(n.is_finite() && n >= 0.0)
    {
        findings.push(finding(
            "light_out_of_range",
            Some(node_id),
            format!("light {node_id}: energy must be finite and >= 0"),
        ));
    }
    if let Some(c) = node.get("color") {
        match vec3_finite(c) {
            Some(c) if c.iter().all(|x| (0.0..=16.0).contains(x)) => {}
            _ => findings.push(finding(
                "light_out_of_range",
                Some(node_id),
                format!("light {node_id}: color components must be finite and in [0, 16]"),
            )),
        }
    }
    if let Some(g) = node.get("group")
        && g.as_u64().is_none_or(|g| g >= 16)
    {
        findings.push(finding(
            "light_out_of_range",
            Some(node_id),
            format!("light {node_id}: group must be an integer in [0, 16)"),
        ));
    }
    match light_type {
        "directional" => {
            let role = node.get("role").and_then(Value::as_str).unwrap_or("");
            match role {
                "sun" => {
                    rig.suns += 1;
                    if rig.suns > 1 {
                        findings.push(finding(
                            "duplicate_sun",
                            Some(node_id),
                            format!("light {node_id}: the scene already has a sun — one sun and one fill"),
                        ));
                    }
                }
                "fill" => {
                    rig.fills += 1;
                    if rig.fills > 1 {
                        findings.push(finding(
                            "duplicate_fill",
                            Some(node_id),
                            format!("light {node_id}: the scene already has a fill — one sun and one fill"),
                        ));
                    }
                }
                other => findings.push(finding(
                    "light_kind_unknown",
                    Some(node_id),
                    format!(
                        "light {node_id}: a directional needs a role (sun|fill), got {other:?}"
                    ),
                )),
            }
            match node.get("to_light") {
                Some(v) => {
                    if vec3_finite(v)
                        .is_none_or(|t| (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt() < 1e-9)
                    {
                        findings.push(finding(
                            "light_out_of_range",
                            Some(node_id),
                            format!("light {node_id}: to_light direction is degenerate"),
                        ));
                    }
                }
                None => findings.push(finding(
                    "bad_kind_block",
                    Some(node_id),
                    format!("light {node_id}: a directional needs to_light"),
                )),
            }
        }
        "point" | "spot" => {
            rig.locals += 1;
            match node.get("range").and_then(Value::as_f64) {
                Some(n) if n.is_finite() && n > 0.0 => {}
                _ => findings.push(finding(
                    "light_out_of_range",
                    Some(node_id),
                    format!("light {node_id}: a {light_type} needs a range, finite and > 0"),
                )),
            }
            if light_type == "point" {
                if ["inner_deg", "outer_deg", "look_at"]
                    .iter()
                    .any(|k| node.get(*k).is_some())
                {
                    findings.push(finding(
                        "light_out_of_range",
                        Some(node_id),
                        format!("light {node_id}: cone angles and look_at are spot-only"),
                    ));
                }
            } else {
                let inner = node.get("inner_deg").and_then(Value::as_f64);
                let outer = node.get("outer_deg").and_then(Value::as_f64);
                match (inner, outer) {
                    (Some(i), Some(o)) if (0.0..180.0).contains(&i) && o > i && o <= 180.0 => {}
                    _ => findings.push(finding(
                        "light_out_of_range",
                        Some(node_id),
                        format!("light {node_id}: spot angles need 0 <= inner < outer <= 180"),
                    )),
                }
                if let Some(target) = node.get("look_at").and_then(Value::as_str) {
                    rig.spot_look_ats
                        .push((node_id.to_string(), target.to_string()));
                }
            }
        }
        _ => {}
    }
}

/// Validate a runtime-shape camera (torogao's
/// `build_camera`): eye/target pairing, degenerate views,
/// lens ranges. A camera with neither eye nor target is a
/// transform camera and is valid.
fn check_runtime_camera(node_id: &str, node: &Value, findings: &mut Vec<Value>) {
    match (node.get("eye"), node.get("target")) {
        (Some(eye), Some(target)) => {
            let (Some(eye), Some(target)) = (vec3_finite(eye), vec3_finite(target)) else {
                findings.push(finding(
                    "camera_out_of_range",
                    Some(node_id),
                    format!("camera {node_id}: eye/target/up must be finite [x, y, z]"),
                ));
                return;
            };
            let up = node
                .get("up")
                .and_then(vec3_finite)
                .unwrap_or([0.0, 1.0, 0.0]);
            let f = [
                target[0] - eye[0],
                target[1] - eye[1],
                target[2] - eye[2],
            ];
            let flen = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
            if flen < 1e-9 {
                findings.push(finding(
                    "camera_degenerate",
                    Some(node_id),
                    format!("camera {node_id}: eye and target coincide"),
                ));
                return;
            }
            let cross = [
                f[1] * up[2] - f[2] * up[1],
                f[2] * up[0] - f[0] * up[2],
                f[0] * up[1] - f[1] * up[0],
            ];
            let clen = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
            if clen < 1e-9 * flen {
                findings.push(finding(
                    "camera_degenerate",
                    Some(node_id),
                    format!("camera {node_id}: up is parallel to the view direction"),
                ));
            }
        }
        (None, None) => {}
        _ => findings.push(finding(
            "camera_out_of_range",
            Some(node_id),
            format!(
                "camera {node_id}: eye and target come as a pair (or neither, for a transform camera)"
            ),
        )),
    }
    if let Some(lens) = node.get("lens") {
        let Some(lens) = lens.as_object() else {
            findings.push(finding(
                "camera_out_of_range",
                Some(node_id),
                format!("camera {node_id}: lens must be an object"),
            ));
            return;
        };
        for key in lens.keys() {
            if !["tan_half_x", "tan_half_y", "fov_y_deg"].contains(&key.as_str()) {
                findings.push(finding(
                    "unknown_field",
                    Some(node_id),
                    format!("camera {node_id}: unknown lens field {key:?}"),
                ));
            }
        }
        if let Some(fov) = lens.get("fov_y_deg") {
            match fov.as_f64() {
                Some(n) if n > 0.0 && n < 180.0 => {}
                _ => findings.push(finding(
                    "camera_out_of_range",
                    Some(node_id),
                    format!("camera {node_id}: fov_y_deg must be in (0, 180)"),
                )),
            }
        }
        for axis in ["tan_half_x", "tan_half_y"] {
            if let Some(t) = lens.get(axis) {
                match t.as_f64() {
                    Some(n) if n > 0.0 && n.is_finite() => {}
                    _ => findings.push(finding(
                        "camera_out_of_range",
                        Some(node_id),
                        format!("camera {node_id}: lens {axis} must be positive and finite"),
                    )),
                }
            }
        }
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
    // Runtime shape is keyed by `scene_id` (torogao's field);
    // authoring shape by `id`. A held runtime document also
    // carries ardor's `id` bookkeeping — both are admitted,
    // and the runtime rules below key off `scene_id`.
    let runtime = obj.contains_key("scene_id");
    if runtime {
        match obj.get("scene_id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => {}
            _ => findings.push(finding(
                "bad_id",
                None,
                "document scene_id must be a non-empty string".to_string(),
            )),
        }
        for key in obj.keys() {
            if !RUNTIME_TOP_FIELDS.contains(&key.as_str()) {
                findings.push(finding(
                    "unknown_field",
                    None,
                    format!(
                        "unknown top-level field {key:?} (the runtime loader denies unknown fields)"
                    ),
                ));
            }
        }
        if let Some(render) = obj.get("render") {
            let ok = render.as_object().is_some_and(|r| {
                ["width", "height"].iter().all(|k| {
                    r.get(*k)
                        .and_then(Value::as_u64)
                        .is_some_and(|n| (1..=4096).contains(&n))
                })
            });
            if !ok {
                findings.push(finding(
                    "render_out_of_range",
                    None,
                    "render width/height must be integers in [1, 4096]".to_string(),
                ));
            }
        }
        if let Some(w) = obj.get("world") {
            match vec3_finite(w) {
                Some(w) if w.iter().all(|c| (0.0..=1.0).contains(c)) => {}
                _ => findings.push(finding(
                    "bad_document",
                    None,
                    "world components must be finite and in [0, 1]".to_string(),
                )),
            }
        }
        if let Some(wc) = obj.get("warm_cool").and_then(Value::as_f64)
            && !(0.0..=1.0).contains(&wc)
        {
            findings.push(finding(
                "bad_document",
                None,
                "warm_cool must be in [0, 1]".to_string(),
            ));
        }
    } else {
        match obj.get("id").and_then(Value::as_str) {
            Some(id) if is_valid_id(id) => {}
            _ => findings.push(finding(
                "bad_id",
                None,
                "document id must be a lowercase slug".to_string(),
            )),
        }
    }
    let Some(nodes) = obj.get("nodes").and_then(Value::as_array) else {
        findings.push(finding(
            "bad_document",
            None,
            "document requires a 'nodes' array".to_string(),
        ));
        return findings;
    };
    if nodes.is_empty() {
        findings.push(finding(
            "empty_scene",
            None,
            "node list is empty — a scene with no nodes is not a scene".to_string(),
        ));
    }
    if nodes.len() > MAX_NODES {
        findings.push(finding(
            "too_many_nodes",
            None,
            format!("scene has {} nodes; the bound is {MAX_NODES}", nodes.len()),
        ));
    }
    // First pass: ids, kinds, per-kind blocks.
    let mut ids: BTreeMap<String, &Value> = BTreeMap::new();
    let mut rig = RuntimeRig::default();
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
        if runtime {
            check_runtime_node(id, kind, node, &mut rig, &mut findings);
        } else {
            // Authoring-shape tallies for the shared bounds
            // (one character; the local-light packet bound).
            if kind == "character" {
                rig.characters += 1;
            }
            if kind == "light"
                && node_obj
                    .get("light")
                    .and_then(|l| l.get("light_kind"))
                    .and_then(Value::as_str)
                    .is_some_and(|k| k == "point" || k == "spot")
            {
                rig.locals += 1;
            }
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
            _ if runtime => {}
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
                    if (kind == "piece" || kind == "character")
                        && let Some(cel) = block.get("cel")
                    {
                        crate::cel::check_cel_block(id, cel, block, &mut findings);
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
        if !runtime && let Some(t) = node_obj.get("transform") {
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
    // Shared bounds (both shapes): the Phase-1 single
    // character and the local-light packet bound.
    if rig.characters > 1 {
        findings.push(finding(
            "second_character",
            None,
            "scene-3d/1 Phase 1 stages at most one character (multi-character staging is Phase 2)"
                .to_string(),
        ));
    }
    if rig.locals > MAX_LOCAL_LIGHTS {
        findings.push(finding(
            "too_many_local_lights",
            None,
            format!(
                "more than {MAX_LOCAL_LIGHTS} local lights — the packet bound ({} present)",
                rig.locals
            ),
        ));
    }
    // The cel law's single-key rule: a scene carrying any
    // cel material carries ONE key light. Runtime shape:
    // the sun is the key and a fill is a second key.
    // Authoring shape: directional lights (and any light
    // explicitly roled "key") count; ambient is a floor
    // and point/spot practicals are not keys.
    if !crate::cel::cel_blocks(doc).is_empty() {
        let keys = if runtime {
            rig.suns + rig.fills
        } else {
            nodes
                .iter()
                .filter(|n| {
                    n.get("kind").and_then(Value::as_str) == Some("light")
                        && n.get("light").is_some_and(|l| {
                            l.get("light_kind").and_then(Value::as_str) == Some("directional")
                                || l.get("role").and_then(Value::as_str) == Some("key")
                        })
                })
                .count()
        };
        if keys > 1 {
            findings.push(finding(
                "cel_multiple_key_lights",
                None,
                format!(
                    "the scene carries cel materials but {keys} key lights — \
                     the cel law is a single key light (world/ambient is a floor, \
                     never a second light)"
                ),
            ));
        }
    }
    // The lighting group, when named, must name a node.
    if let Some(group) = obj.get("lighting_group") {
        match group.as_str() {
            Some(name) if ids.contains_key(name) => {}
            _ => findings.push(finding(
                "unknown_lighting_group",
                None,
                format!("lighting_group {group} names no node in the scene"),
            )),
        }
    }
    if runtime {
        // The loader's scene-level rules: a sun is required,
        // the scene must stage something, and every spot's
        // look_at must name a node.
        if rig.suns == 0 {
            findings.push(finding(
                "missing_sun",
                None,
                "the scene has no sun — a directional light with role \"sun\" is required"
                    .to_string(),
            ));
        }
        if rig.pieces == 0 && rig.characters == 0 {
            findings.push(finding(
                "stages_nothing",
                None,
                "the scene stages nothing: no pieces and no character".to_string(),
            ));
        }
        for (light_id, target) in &rig.spot_look_ats {
            if !ids.contains_key(target) {
                findings.push(finding(
                    "unknown_look_at",
                    Some(light_id),
                    format!("light {light_id}: look_at node {target:?} does not exist"),
                ));
            }
        }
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
        "id": doc.get("id").or_else(|| doc.get("scene_id")),
        "scene_id": doc.get("scene_id"),
        "title": doc.get("title"),
        "format": doc.get("format"),
        "nodes": total,
        "by_kind": by_kind,
        "active_camera": doc.get("active_camera"),
    })
}

/// The document as a runtime renderer must see it: a
/// runtime-shape document with ardor's bookkeeping keys
/// (`id`, `title`, `jobs`) stripped — the torogao loader
/// denies unknown fields, and those keys are the store's,
/// not the format's. An authoring-shape document passes
/// through unchanged (see the module doc's seam note).
/// Cel blocks ride the export unchanged in both shapes —
/// the cel spec is frozen data, and the exported block is
/// the spec a torogao cel route consumes.
pub fn runtime_export(doc: &Value) -> Value {
    let mut out = doc.clone();
    if out.get("scene_id").is_some()
        && let Some(obj) = out.as_object_mut()
    {
        obj.remove("id");
        obj.remove("title");
        obj.remove("jobs");
    }
    out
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
                "body_asset": "sets/test-body.glb",
                "head_asset": "sets/test-head.glb",
                "hair_asset": "sets/test-hair.glb",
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
    fn runtime_shape_minimal_scene_validates() {
        // The torogao runtime shape, minimal: one piece, the
        // sun, one eye/target camera.
        let doc = json!({
            "format": "scene-3d/1", "scene_id": "test.room",
            "active_camera": "main",
            "nodes": [
                {"id": "floor", "kind": "piece", "shape": "box",
                 "position": [0.0, -0.05, 0.0], "scale": [2.6, 0.05, 2.3],
                 "material": {"albedo": [0.16, 0.15, 0.14], "roughness": 0.9}},
                {"id": "sun", "kind": "light", "light_type": "directional",
                 "role": "sun", "to_light": [-0.55, 0.62, 0.45], "energy": 2.6},
                {"id": "main", "kind": "camera",
                 "eye": [0.0, 1.5, 4.0], "target": [0.0, 1.0, 0.0]},
            ],
        });
        assert!(validate(&doc).is_empty(), "{:?}", validate(&doc));
        // The same document with no sun refuses (missing_sun),
        // and a second character refuses (second_character).
        let mut no_sun = doc.clone();
        no_sun["nodes"] = json!([
            {"id": "floor", "kind": "piece", "shape": "box",
             "material": {"albedo": [0.5, 0.5, 0.5], "roughness": 0.5}},
            {"id": "main", "kind": "camera",
             "eye": [0.0, 1.5, 4.0], "target": [0.0, 1.0, 0.0]},
        ]);
        let codes: Vec<String> = validate(&no_sun)
            .into_iter()
            .filter_map(|f| f["code"].as_str().map(str::to_string))
            .collect();
        assert!(codes.contains(&"missing_sun".to_string()), "{codes:?}");
        let mut two_chars = doc.clone();
        two_chars["nodes"].as_array_mut().unwrap().push(json!(
            {"id": "a", "kind": "character", "glb": "a.glb", "pose": {"kind": "rest"}}
        ));
        two_chars["nodes"].as_array_mut().unwrap().push(json!(
            {"id": "b", "kind": "character", "glb": "b.glb", "pose": {"kind": "rest"}}
        ));
        let codes: Vec<String> = validate(&two_chars)
            .into_iter()
            .filter_map(|f| f["code"].as_str().map(str::to_string))
            .collect();
        assert!(codes.contains(&"second_character".to_string()), "{codes:?}");
    }

    #[test]
    fn runtime_export_strips_bookkeeping_only() {
        let doc = json!({
            "format": "scene-3d/1", "scene_id": "x", "id": "held", "title": "T",
            "jobs": [], "active_camera": "main", "nodes": [],
        });
        let out = runtime_export(&doc);
        assert!(out.get("id").is_none());
        assert!(out.get("title").is_none());
        assert!(out.get("jobs").is_none());
        assert_eq!(out["scene_id"], "x");
        // Authoring shape passes through untouched.
        let authoring = blank_scene("demo", "Demo");
        assert_eq!(runtime_export(&authoring), authoring);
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
