//! ardor-autorig: slot/anchor/strand inspection + editing for
//! torogao-side auto-rigged models, in ardor's own tree.
//!
//! Consumes the torogao front end's two artefacts:
//! `torogao-autorig-report/1` JSON (classification, anchors,
//! strands as physics-authoring input data, outlines) and the
//! torogao-live2d flat-rig spec JSON. Inspection is read-only;
//! edits are named operations that return the edited document
//! plus a record of what changed — the "check what the
//! auto-rig guessed" step, usable through code and by hand
//! (the `ardor-autorig` CLI).
//!
//! Validation: edited spec documents pass this crate's
//! structural validator, which mirrors the torogao-live2d
//! spec invariants for the fields ardor edits (IDs, part /
//! drawable / binding ranges, keyform lengths). The gate of
//! record for loader validation is torogao-side:
//! torogao-live2d's own `Spec::validate` + moc3 round-trip in
//! the torogao tree's gate set (B7 pattern).

#![forbid(unsafe_code)]

use serde_json::{Value, json};

/// A named refusal: the message starts with a stable NAME.
pub type Result<T> = std::result::Result<T, String>;

fn refuse<T>(name: &str, detail: impl std::fmt::Display) -> Result<T> {
    Err(format!("{name}: {detail}"))
}

// ---------------------------------------------------------------------------
// Inspection

#[derive(Debug, Clone, PartialEq)]
pub struct SlotInfo {
    pub source_name: String,
    pub slot: Option<String>,
    pub group: Option<String>,
    pub depth: Option<f64>,
    pub split: bool,
    pub unknown: bool,
}

pub fn list_slots(report: &Value) -> Result<Vec<SlotInfo>> {
    let rows = report["classification"]
        .as_array()
        .ok_or_else(|| "REPORT_SHAPE: report has no classification array".to_string())?;
    Ok(rows
        .iter()
        .map(|r| SlotInfo {
            source_name: r["source_name"].as_str().unwrap_or("").to_string(),
            slot: r["slot"].as_str().map(str::to_string),
            group: r["group"].as_str().map(str::to_string),
            depth: r["depth"].as_f64(),
            split: r["split"].as_bool().unwrap_or(false),
            unknown: r["unknown"].as_bool().unwrap_or(false),
        })
        .collect())
}

pub fn get_anchor<'a>(report: &'a Value, name: &str) -> Option<&'a Value> {
    let anchors = report.get("anchors")?;
    match name {
        "face_box" => anchors.get("face_box"),
        "face_centroid" => anchors.get("face_centroid"),
        "face_scale" => anchors.get("face_scale"),
        "eye_l" => anchors.get("eye_l"),
        "eye_r" => anchors.get("eye_r"),
        "mouth_box" => anchors.get("mouth_box"),
        "mouth_centroid" => anchors.get("mouth_centroid"),
        "neck_pivot" => anchors.get("neck_pivot"),
        "body_pivot" => anchors.get("body_pivot"),
        _ => None,
    }
}

pub fn list_strands(report: &Value) -> Result<Vec<Value>> {
    report["strands"]
        .as_array()
        .cloned()
        .ok_or_else(|| "REPORT_SHAPE: report has no strands array".to_string())
}

pub fn fallbacks(report: &Value) -> Vec<String> {
    report["anchors"]["fallbacks"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Named edits

#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// Override a slot's depth prior in the classification
    /// (the authoring correction for a wrong guess).
    SetDepth { source_name: String, depth: f64 },
    /// Nudge a measured anchor by (dx, dy) px.
    NudgeAnchor { name: String, dx: f64, dy: f64 },
    /// Drop one detected strand (by part + index in that part).
    DropStrand { part: String, index: usize },
    /// Rename the slot a layer was classified into.
    SetSlot { source_name: String, slot: String },
}

pub fn apply_edit(report: &Value, edit: &Edit) -> Result<(Value, String)> {
    let mut out = report.clone();
    match edit {
        Edit::SetDepth { source_name, depth } => {
            if !depth.is_finite() || *depth < 0.0 {
                return refuse(
                    "EDIT_DEPTH",
                    format!("depth {depth} is not a finite non-negative prior"),
                );
            }
            let rows = out["classification"]
                .as_array_mut()
                .ok_or_else(|| "REPORT_SHAPE: no classification array".to_string())?;
            let row = rows
                .iter_mut()
                .find(|r| r["source_name"].as_str() == Some(source_name.as_str()))
                .ok_or_else(|| format!("EDIT_TARGET: no layer named '{source_name}'"))?;
            row["depth"] = json!(depth);
            Ok((out, format!("depth of '{source_name}' set to {depth}")))
        }
        Edit::SetSlot { source_name, slot } => {
            let rows = out["classification"]
                .as_array_mut()
                .ok_or_else(|| "REPORT_SHAPE: no classification array".to_string())?;
            let row = rows
                .iter_mut()
                .find(|r| r["source_name"].as_str() == Some(source_name.as_str()))
                .ok_or_else(|| format!("EDIT_TARGET: no layer named '{source_name}'"))?;
            row["slot"] = json!(slot);
            row["unknown"] = json!(false);
            Ok((out, format!("slot of '{source_name}' set to '{slot}'")))
        }
        Edit::NudgeAnchor { name, dx, dy } => {
            let anchors = out
                .get_mut("anchors")
                .ok_or_else(|| "REPORT_SHAPE: no anchors".to_string())?;
            let target = match name.as_str() {
                "face_centroid" => anchors.get_mut("face_centroid"),
                "neck_pivot" => anchors.get_mut("neck_pivot"),
                "body_pivot" => anchors.get_mut("body_pivot"),
                "mouth_centroid" => anchors.get_mut("mouth_centroid"),
                other => {
                    return refuse(
                        "EDIT_ANCHOR",
                        format!("anchor '{other}' is not a nudgeable point anchor"),
                    );
                }
            }
            .ok_or_else(|| format!("EDIT_ANCHOR: anchor '{name}' is absent (null)"))?;
            if target.is_null() {
                return refuse("EDIT_ANCHOR", format!("anchor '{name}' is absent (null)"));
            }
            let arr = target
                .as_array_mut()
                .ok_or_else(|| "REPORT_SHAPE: anchor is not a point".to_string())?;
            if arr.len() != 2 {
                return refuse("EDIT_ANCHOR", format!("anchor '{name}' is not a 2-point"));
            }
            arr[0] = json!(arr[0].as_f64().unwrap_or(0.0) + dx);
            arr[1] = json!(arr[1].as_f64().unwrap_or(0.0) + dy);
            Ok((out, format!("anchor '{name}' nudged by ({dx}, {dy})")))
        }
        Edit::DropStrand { part, index } => {
            let strands = out["strands"]
                .as_array_mut()
                .ok_or_else(|| "REPORT_SHAPE: no strands array".to_string())?;
            let positions: Vec<usize> = strands
                .iter()
                .enumerate()
                .filter(|(_, s)| s["part"].as_str() == Some(part.as_str()))
                .map(|(i, _)| i)
                .collect();
            let Some(&pos) = positions.get(*index) else {
                return refuse(
                    "EDIT_STRAND",
                    format!("part '{part}' has no strand #{index}"),
                );
            };
            strands.remove(pos);
            Ok((out, format!("dropped strand #{index} of part '{part}'")))
        }
    }
}

// ---------------------------------------------------------------------------
// Spec structural validation (mirror of the torogao-live2d
// invariants for the fields this surface touches)

pub fn validate_spec(spec: &Value) -> Result<()> {
    let name = spec["name"]
        .as_str()
        .ok_or_else(|| "SPEC_SHAPE: spec.name missing".to_string())?;
    if name.is_empty() || name.len() >= 64 || !name.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
        return refuse(
            "SPEC_ID",
            format!("spec name '{name}' does not fit an ID slot"),
        );
    }
    let parts = spec["parts"]
        .as_array()
        .ok_or_else(|| "SPEC_SHAPE: spec.parts missing".to_string())?;
    if parts.is_empty() {
        return refuse("SPEC_PARTS", "spec must name at least one part");
    }
    let params = spec["parameters"].as_array().cloned().unwrap_or_default();
    let drawables = spec["drawables"]
        .as_array()
        .ok_or_else(|| "SPEC_SHAPE: spec.drawables missing".to_string())?;
    if drawables.is_empty() {
        return refuse("SPEC_DRAWABLES", "spec must name at least one drawable");
    }
    for (i, d) in drawables.iter().enumerate() {
        let uvs = d["uvs"].as_array().map(|a| a.len()).unwrap_or(0);
        if uvs < 2 || !uvs.is_multiple_of(2) {
            return refuse(
                "SPEC_UVS",
                format!("drawables[{i}] uvs are not (x, y) pairs"),
            );
        }
        let vc = uvs / 2;
        if vc > 32_767 {
            return refuse(
                "SPEC_VERTICES",
                format!("drawables[{i}] holds {vc} vertices, over the 32767 bound"),
            );
        }
        let indices = d["indices"].as_array().cloned().unwrap_or_default();
        if indices.is_empty() || !indices.len().is_multiple_of(3) {
            return refuse(
                "SPEC_INDICES",
                format!("drawables[{i}] indices are not a triangle list"),
            );
        }
        for v in &indices {
            let v = v.as_i64().unwrap_or(-1);
            if v < 0 || v as usize >= vc {
                return refuse(
                    "SPEC_INDICES",
                    format!("drawables[{i}] index {v} outside its {vc} vertices"),
                );
            }
        }
        for (ki, kf) in d["keyforms"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let pos = kf["positions"].as_array().map(|a| a.len()).unwrap_or(0);
            if pos != uvs {
                return refuse(
                    "SPEC_KEYFORMS",
                    format!(
                        "drawables[{i}] keyforms[{ki}] holds {pos} position values for {vc} vertices"
                    ),
                );
            }
        }
        let part = d["part"].as_i64().unwrap_or(-2);
        if part < -1 || (part >= 0 && part as usize >= parts.len()) {
            return refuse(
                "SPEC_PART",
                format!("drawables[{i}] part {part} out of range"),
            );
        }
    }
    for (i, b) in spec["bindings"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let p = b["parameter"].as_u64().unwrap_or(u64::MAX) as usize;
        let dr = b["drawable"].as_u64().unwrap_or(u64::MAX) as usize;
        if p >= params.len() || dr >= drawables.len() {
            return refuse(
                "SPEC_BINDING",
                format!("bindings[{i}] names a parameter or drawable out of range"),
            );
        }
        if b["keys"].as_array().is_none_or(|k| k.is_empty()) {
            return refuse(
                "SPEC_BINDING",
                format!("bindings[{i}] keys must not be empty"),
            );
        }
    }
    Ok(())
}
