//! Group 30: estate-rig/1 rig authoring (ardor-rig, the
//! in-tree rig crate; VTuber grill item 7, iki fold-in).
//!
//! Ardor is the authoring surface for game/app characters, so
//! its leg of the iki fold-in is the authoring leg: six pure
//! tools over the `estate-rig/1` format (the estate's own
//! versioning of the `.iki` v1 contract) backed by the
//! `ardor-rig` crate — format + fail-fast validator + writer,
//! the deterministic pixel-measurement auto-rigger over
//! role-named PNG layers, and the deterministic CPU driven
//! render that serves the pose gates.
//!
//! The rigger's input contract is role-named PNG layers, which
//! is sumus C1 `layersplit/1`'s output shape; drawn parts route
//! to wai txt2img / C1. There is NO image-generation leg here
//! and no hosted/paid leg anywhere (upstream's Gemini leg is
//! barred and was not built).
//!
//! Refusals: a model or layer set that fails the format's own
//! rules refuses `rig_invalid` with the validator's one
//! path-qualified error; a layer file that cannot be read or
//! decoded refuses `rig_layer_unreadable`; a pose naming an
//! undeclared parameter or an unknown expression refuses
//! `rig_pose_invalid`. Never a panic.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use ardor_rig::measure::Layer;
use ardor_rig::model::Model;
use ardor_rig::png::{b64_decode, decode_png, encode_png};
use ardor_rig::render::Pose;

use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

fn invalid(message: impl Into<String>) -> ToolFailure {
    ToolFailure::domain("rig_invalid", message)
}

fn obj(args: &Value) -> R<Map<String, Value>> {
    args.as_object()
        .cloned()
        .ok_or_else(|| ToolFailure::params("arguments must be a JSON object"))
}

/// Load a model from the call's `model` (object) or `model_path`
/// (a JSON file on disk), then validate it.
fn load_model(args: &Value) -> R<Model> {
    let map = obj(args)?;
    let text = if let Some(m) = map.get("model") {
        serde_json::to_string(m).expect("a JSON value serialises")
    } else if let Some(p) = map.get("model_path").and_then(Value::as_str) {
        std::fs::read_to_string(p).map_err(|e| {
            ToolFailure::domain(
                "rig_layer_unreadable",
                format!("model_path '{p}': cannot read: {e}"),
            )
        })?
    } else {
        return Err(ToolFailure::params(
            "one of 'model' (object) or 'model_path' is required",
        ));
    };
    let model = Model::from_json(&text).map_err(invalid)?;
    ardor_rig::validate(&model).map_err(invalid)?;
    Ok(model)
}

/// Load a layer set from the call's `layers`: entries of
/// `{role, path}` or `{role, png_base64}`.
fn load_layers(args: &Value) -> R<Vec<Layer>> {
    let map = obj(args)?;
    let entries = map
        .get("layers")
        .and_then(Value::as_array)
        .ok_or_else(|| ToolFailure::params("'layers' must be an array of {role, path|png_base64}"))?;
    let mut layers = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let e = entry
            .as_object()
            .ok_or_else(|| ToolFailure::params(format!("layers[{i}] must be an object")))?;
        let role = e
            .get("role")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolFailure::params(format!("layers[{i}].role must be a string")))?
            .to_string();
        let bytes = if let Some(p) = e.get("path").and_then(Value::as_str) {
            std::fs::read(p).map_err(|err| {
                ToolFailure::domain(
                    "rig_layer_unreadable",
                    format!("layers[{i}] role '{role}': cannot read '{p}': {err}"),
                )
            })?
        } else if let Some(b) = e.get("png_base64").and_then(Value::as_str) {
            b64_decode(b).map_err(|err| {
                ToolFailure::domain(
                    "rig_layer_unreadable",
                    format!("layers[{i}] role '{role}': png_base64: {err}"),
                )
            })?
        } else {
            return Err(ToolFailure::params(format!(
                "layers[{i}] needs 'path' or 'png_base64'"
            )));
        };
        let image = decode_png(&bytes).map_err(|err| {
            ToolFailure::domain(
                "rig_layer_unreadable",
                format!("layers[{i}] role '{role}': {err}"),
            )
        })?;
        layers.push(Layer { role, image });
    }
    Ok(layers)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// `estate_rig_validate`: the model, or the one path-qualified
/// refusal.
pub fn estate_rig_validate(args: &Value) -> R<Value> {
    let model = load_model(args)?;
    Ok(json!({
        "valid": true,
        "format": model.format,
        "version": model.version,
        "name": model.name,
        "parameters": model.parameters.len(),
        "parts": model.parts.len(),
        "deformers": model.deformers.len(),
        "physics": model.physics.len(),
        "physics_chains": model.physics_chains.len(),
        "expressions": model.expressions.len(),
        "motion_groups": model.motions.len(),
        "loop_groups": model.loops.len(),
    }))
}

/// `estate_rig_describe`: the patch-writer's view — parts with
/// rest boxes + warp stops, parameters, and the
/// expression/motion/loop summary.
pub fn estate_rig_describe(args: &Value) -> R<Value> {
    let model = load_model(args)?;
    let parts: Vec<Value> = model
        .parts
        .iter()
        .map(|p| {
            let mut warp_stops = Map::new();
            for w in &p.warps {
                warp_stops.insert(
                    w.parameter.clone(),
                    json!(w.keyforms.iter().map(|k| k.value).collect::<Vec<_>>()),
                );
            }
            json!({
                "id": p.id,
                "order": p.order,
                "rest_box": {
                    "x": p.transform.x - p.width / 2.0,
                    "y": p.transform.y - p.height / 2.0,
                    "width": p.width,
                    "height": p.height,
                },
                "deformer": p.deformer,
                "has_mesh": p.mesh.is_some(),
                "clip_masks": p.clip.as_ref().map(|c| c.masks.clone()).unwrap_or_default(),
                "warp_stops": warp_stops,
                "has_warp2d": p.warp2d.is_some() || !p.warps2d.is_empty(),
                "bindings": p.bindings.iter().map(|b| json!({
                    "parameter": b.parameter,
                    "channel": serde_json::to_value(b.channel).expect("channel serialises"),
                    "from": b.from,
                    "to": b.to,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({
        "format": model.format,
        "version": model.version,
        "name": model.name,
        "generator": serde_json::to_value(&model.generator).unwrap_or(Value::Null),
        "canvas": {"width": model.canvas.width, "height": model.canvas.height},
        "parameters": model.parameters.iter().map(|p| json!({
            "id": p.id, "min": p.min, "max": p.max, "default": p.default,
        })).collect::<Vec<_>>(),
        "parts": parts,
        "deformers": model.deformers.iter().map(|d| json!({
            "id": d.id,
            "kind": if d.is_warp() { "warp" } else { "matrix" },
            "parent": d.parent,
        })).collect::<Vec<_>>(),
        "physics": model.physics.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
        "physics_chains": model.physics_chains.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
        "expressions": model.expressions.iter().map(|e| json!({
            "id": e.id, "description": e.description,
        })).collect::<Vec<_>>(),
        "motions": model.motions.keys().cloned().collect::<Vec<_>>(),
        "loops": model.loops.keys().cloned().collect::<Vec<_>>(),
    }))
}

/// `estate_rig_measure_layers`: the measurement report without
/// building a rig.
pub fn estate_rig_measure_layers(args: &Value) -> R<Value> {
    let layers = load_layers(args)?;
    ardor_rig::rigger::check_layers(&layers).map_err(invalid)?;
    let report = ardor_rig::measure_layers(&layers);
    serde_json::to_value(&report).map_err(|e| ToolFailure::params(e.to_string()))
}

/// `estate_rig_auto_from_layers`: rig the layer set, write the
/// model when `output_path` is given, return it with a summary.
pub fn estate_rig_auto_from_layers(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let name = map.get("name").and_then(Value::as_str).unwrap_or("character");
    let layers = load_layers(args)?;
    let (model, report) = ardor_rig::rig_layers(name, &layers).map_err(invalid)?;
    let text = model.to_json();
    let mut written: Option<String> = None;
    if let Some(path) = map.get("output_path").and_then(Value::as_str) {
        std::fs::write(path, &text).map_err(|e| {
            ToolFailure::domain(
                "rig_layer_unreadable",
                format!("output_path '{path}': cannot write: {e}"),
            )
        })?;
        written = Some(path.to_string());
    }
    Ok(json!({
        "format": model.format,
        "name": model.name,
        "written_path": written,
        "model_sha256": sha256_hex(text.as_bytes()),
        "model": serde_json::from_str::<Value>(&text).expect("model JSON parses"),
        "summary": {
            "parameters": model.parameters.len(),
            "parts": model.parts.len(),
            "deformers": model.deformers.len(),
            "physics": model.physics.len(),
            "expressions": model.expressions.len(),
            "motion_groups": model.motions.len(),
            "loop_groups": model.loops.len(),
            "turn_fits": serde_json::to_value(&report.turn_fits).unwrap_or(Value::Null),
            "iris_findings": report.iris_findings,
        },
    }))
}

/// `estate_rig_render_poses`: render named poses (parameter
/// sets and/or expression names) to PNG frames.
pub fn estate_rig_render_poses(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let model = load_model(args)?;
    let poses = map
        .get("poses")
        .and_then(Value::as_array)
        .ok_or_else(|| ToolFailure::params("'poses' must be an array of {name, parameters?, expression?}"))?;
    if poses.is_empty() || poses.len() > 16 {
        return Err(ToolFailure::params("'poses' must name 1..=16 poses"));
    }
    let mut frames = Vec::new();
    for (i, entry) in poses.iter().enumerate() {
        let e = entry
            .as_object()
            .ok_or_else(|| ToolFailure::params(format!("poses[{i}] must be an object")))?;
        let name = e
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolFailure::params(format!("poses[{i}].name must be a string")))?;
        let mut pose = Pose::new();
        if let Some(expr_id) = e.get("expression").and_then(Value::as_str) {
            let Some(expr) = model.expressions.iter().find(|x| x.id == expr_id) else {
                return Err(ToolFailure::domain(
                    "rig_pose_invalid",
                    format!("poses[{i}]: unknown expression '{expr_id}'"),
                ));
            };
            for term in &expr.parameters {
                let base = model
                    .parameter(&term.parameter)
                    .map(|p| p.default.clamp(p.min, p.max))
                    .unwrap_or(0.0);
                let v = match term.blend.as_deref() {
                    Some("multiply") => base * term.value,
                    Some("overwrite") => term.value,
                    _ => base + term.value,
                };
                pose.insert(term.parameter.clone(), v);
            }
        }
        if let Some(params) = e.get("parameters").and_then(Value::as_object) {
            for (id, v) in params {
                let Some(p) = model.parameter(id) else {
                    return Err(ToolFailure::domain(
                        "rig_pose_invalid",
                        format!("poses[{i}]: parameter '{id}' is not declared by the model"),
                    ));
                };
                let Some(v) = v.as_f64() else {
                    return Err(ToolFailure::params(format!(
                        "poses[{i}].parameters.{id} must be a number"
                    )));
                };
                if v < p.min || v > p.max {
                    return Err(ToolFailure::domain(
                        "rig_pose_invalid",
                        format!(
                            "poses[{i}]: parameter '{id}' value {v} is outside its range [{}, {}]",
                            p.min, p.max
                        ),
                    ));
                }
                pose.insert(id.clone(), v);
            }
        }
        let frame = ardor_rig::render_pose(&model, &pose).map_err(invalid)?;
        let png = encode_png(&frame).map_err(invalid)?;
        let drawn = frame.rgba.iter().skip(3).step_by(4).filter(|&&a| a > 0).count();
        frames.push(json!({
            "name": name,
            "width": frame.width,
            "height": frame.height,
            "png_base64": ardor_rig::png::b64_encode(&png),
            "png_sha256": sha256_hex(&png),
            "drawn_pixels": drawn,
        }));
    }
    Ok(json!({ "frames": frames }))
}

/// `estate_rig_probe`: the driven self-check — rest + extreme
/// poses rendered, fold/degenerate/out-of-canvas findings.
pub fn estate_rig_probe(args: &Value) -> R<Value> {
    let model = load_model(args)?;
    let report = ardor_rig::probe(&model).map_err(invalid)?;
    serde_json::to_value(&report).map_err(|e| ToolFailure::params(e.to_string()))
}
