//! Ardor's brush-stroke inspection core (Grill Build 5):
//! validates and edits torogao-paint `BrushStroke` specs
//! as plain JSON values, in ardor's own tree and idiom
//! (the ardor-rig pattern: core on `serde_json::Value`,
//! CLI verbs in the bin). NO dependency on torogao code —
//! the spec form is the contract, and the canonical byte
//! form (keys sorted recursively, compact separators)
//! is shared by construction: the same spec yields the
//! same bytes here and in torogao-paint's
//! `spec_to_canonical_json`.

use serde_json::{Map, Value};

/// The 11 standard brush names, in registry order.
pub const STANDARD_BRUSH_NAMES: [&str; 11] = [
    "pen", "rotring", "2B", "HB", "2H", "cpencil", "pastel", "crayon", "charcoal", "spray",
    "marker",
];

/// Canonicalize a JSON value: object keys sorted
/// recursively, arrays in order. Byte-identical to
/// torogao-paint's canonical form for the same value.
pub fn canonical_json(value: &Value) -> String {
    serde_json::to_string(&sort_value(value)).expect("a serde_json::Value always serializes")
}

fn sort_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for key in keys {
                out.insert(key.clone(), sort_value(&map[key]));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(sort_value).collect()),
        other => other.clone(),
    }
}

/// One standard brush record as a JSON value. These rows
/// are ardor's own copy of the grill's data rows (each
/// org tree carries its own; the values agree with
/// torogao-paint's registry, and the `brushes` verb's
/// output is diffed against it in the build record).
pub fn standard_brush(name: &str) -> Option<Value> {
    fn base(
        weight: f64,
        scatter: f64,
        sharpness: f64,
        grain: f64,
        spacing: f64,
        brush_type: &str,
    ) -> Value {
        serde_json::json!({
            "weight": weight,
            "scatter": scatter,
            "sharpness": sharpness,
            "grain": grain,
            "opacity": 1.0,
            "spacing": spacing,
            "pressure_min": 0.0,
            "pressure_max": 1.0,
            "pressure": "Bump",
            "brush_type": brush_type,
            "rotate": "None",
            "marker_tip": null,
            "tip": null,
            "noise": 0.0
        })
    }
    let mut value = match name {
        "pen" => base(0.25, 0.0, 0.95, 0.05, 0.05, "Default"),
        "rotring" => base(0.18, 0.0, 1.0, 0.0, 0.04, "Default"),
        "2B" => base(0.45, 0.15, 0.55, 0.45, 0.06, "Default"),
        "HB" => base(0.35, 0.08, 0.7, 0.3, 0.05, "Default"),
        "2H" => base(0.3, 0.05, 0.8, 0.2, 0.05, "Default"),
        "cpencil" => base(0.4, 0.2, 0.5, 0.55, 0.06, "Default"),
        "pastel" => base(0.8, 0.5, 0.3, 0.6, 0.08, "Default"),
        "crayon" => base(0.7, 0.4, 0.35, 0.65, 0.08, "Default"),
        "charcoal" => base(0.35, 1.5, 0.25, 0.7, 0.03, "Default"),
        "spray" => base(0.9, 6.0, 0.1, 0.2, 0.5, "Spray"),
        "marker" => base(1.2, 0.0, 0.9, 0.05, 0.10, "Marker"),
        _ => return None,
    };
    if name == "marker" {
        value["marker_tip"] = serde_json::json!({"angle_rad": 0.6, "thickness": 0.35});
    }
    Some(value)
}

/// Build a one-line stroke spec value (the `spec` verb):
/// the same construction torogao-paint's `brush-spec`
/// bin performs through its API.
pub fn line_spec(
    brush_name: &str,
    seed: u64,
    color: [u8; 4],
    line: [f64; 4],
) -> Result<Value, String> {
    let brush =
        standard_brush(brush_name).ok_or_else(|| format!("unknown standard brush {brush_name}"))?;
    let spec = serde_json::json!({
        "pieces": [{
            "Line": {
                "from": [line[0], line[1]],
                "to": [line[2], line[3]],
                "pressure_start": 1.0,
                "pressure_end": 1.0
            }
        }],
        "brush": brush,
        "seed": seed,
        "color": color,
        "transform": null
    });
    validate_spec(&spec)?;
    Ok(spec)
}

/// Validate a stroke spec value against the spec form's
/// rules (the same named refusals as torogao-paint's
/// `validate_spec`, structural side: ranges, finiteness,
/// curve points, tip shape, singular transform). Step
/// counting needs the walk; `check` reports the count
/// torogao-paint would compute only when it is cheap —
/// here the count is estimated by the same formula.
pub fn validate_spec(spec: &Value) -> Result<SpecSummary, String> {
    let obj = spec
        .as_object()
        .ok_or_else(|| "stroke spec is not a JSON object".to_string())?;
    for key in obj.keys() {
        if !["pieces", "brush", "seed", "color", "transform"].contains(&key.as_str()) {
            return Err(format!("unknown field {key:?} in stroke spec"));
        }
    }
    let pieces = obj
        .get("pieces")
        .and_then(Value::as_array)
        .ok_or_else(|| "stroke spec carries no path pieces".to_string())?;
    if pieces.is_empty() {
        return Err("brush stroke carries no path pieces".to_string());
    }
    if pieces.len() > 65_536 {
        return Err("brush stroke pieces exceeds the limit 65536".to_string());
    }
    let brush = obj
        .get("brush")
        .and_then(Value::as_object)
        .ok_or_else(|| "stroke spec carries no brush record".to_string())?;
    let num = |map: &Map<String, Value>, key: &str| -> Result<f64, String> {
        map.get(key)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("brush record field {key} is missing or not a number"))
    };
    for (key, lo, hi, strict_lo) in [
        ("weight", 0.0, 64.0, true),
        ("scatter", 0.0, 64.0, false),
        ("sharpness", 0.0, 1.0, false),
        ("grain", 0.0, 1.0, false),
        ("opacity", 0.0, 1.0, false),
        ("spacing", 0.0, 64.0, true),
        ("pressure_min", 0.0, 1.0, false),
        ("pressure_max", 0.0, 1.0, false),
        ("noise", 0.0, 4.0, false),
    ] {
        let value = num(brush, key)?;
        if !value.is_finite() || value < lo || value > hi || (strict_lo && value <= lo) {
            return Err(format!("brush {key} {value} is outside its range"));
        }
    }
    if num(brush, "pressure_min")? > num(brush, "pressure_max")? {
        return Err("brush pressure_min exceeds pressure_max".to_string());
    }
    // Pressure model.
    match brush.get("pressure") {
        Some(Value::String(name)) if name == "Bump" || name == "Linear" => {}
        Some(Value::Object(model)) => {
            let custom = model
                .get("Custom")
                .and_then(Value::as_object)
                .ok_or_else(|| "unknown pressure model".to_string())?;
            let points = custom
                .get("points")
                .and_then(Value::as_array)
                .ok_or_else(|| "pressure curve carries no points".to_string())?;
            if points.len() < 2 || points.len() > 16 {
                return Err("pressure curve points exceeds the limit 16 or is under 2".to_string());
            }
            let mut prev_t = f64::NEG_INFINITY;
            for point in points {
                let pair = point
                    .as_array()
                    .filter(|p| p.len() == 2)
                    .ok_or_else(|| "pressure curve point is not a [t, v] pair".to_string())?;
                let (t, v) = (
                    pair[0].as_f64().unwrap_or(f64::NAN),
                    pair[1].as_f64().unwrap_or(f64::NAN),
                );
                if !t.is_finite()
                    || !v.is_finite()
                    || !(0.0..=1.0).contains(&t)
                    || !(0.0..=1.0).contains(&v)
                {
                    return Err(format!(
                        "pressure curve point [{t}, {v}] is out of range: t and v must lie in [0, 1]"
                    ));
                }
                if t <= prev_t {
                    return Err("pressure curve point t values must strictly ascend".to_string());
                }
                prev_t = t;
            }
        }
        _ => return Err("unknown pressure model".to_string()),
    }
    // Brush type and tip.
    let brush_type = brush
        .get("brush_type")
        .and_then(Value::as_str)
        .ok_or_else(|| "brush record carries no brush_type".to_string())?;
    if !["Default", "Marker", "Spray", "Custom", "Image"].contains(&brush_type) {
        return Err(format!("unknown brush_type {brush_type:?}"));
    }
    if brush_type == "Custom" || brush_type == "Image" {
        let tip = brush
            .get("tip")
            .and_then(Value::as_object)
            .ok_or_else(|| "custom/image brush carries no tip texture".to_string())?;
        let w = tip.get("width").and_then(Value::as_u64).unwrap_or(0);
        let h = tip.get("height").and_then(Value::as_u64).unwrap_or(0);
        let alpha_len = tip
            .get("alpha")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        if w == 0 || w > 1024 || h == 0 || h > 1024 {
            return Err("tip texture dimension exceeds the limit 1024 or is zero".to_string());
        }
        if alpha_len as u64 != w * h {
            return Err("tip texture alpha length does not match its dimensions".to_string());
        }
    }
    // Pieces: geometry finiteness + a step estimate.
    let spacing = num(brush, "spacing")?;
    let pitch = spacing * 40.0;
    let mut total_length = 0.0f64;
    let mut steps: u64 = 0;
    for piece in pieces {
        let (kind, body) = piece
            .as_object()
            .and_then(|m| m.iter().next())
            .ok_or_else(|| "path piece is not a tagged object".to_string())?;
        let body = body
            .as_object()
            .ok_or_else(|| "path piece body is not an object".to_string())?;
        let pair = |key: &str| -> Result<[f64; 2], String> {
            let arr = body
                .get(key)
                .and_then(Value::as_array)
                .filter(|a| a.len() == 2)
                .ok_or_else(|| format!("piece field {key} is not a [x, y] pair"))?;
            let x = arr[0].as_f64().unwrap_or(f64::NAN);
            let y = arr[1].as_f64().unwrap_or(f64::NAN);
            if !x.is_finite() || !y.is_finite() {
                return Err(format!("piece field {key} is not finite"));
            }
            Ok([x, y])
        };
        let len = match kind.as_str() {
            "Line" => {
                let from = pair("from")?;
                let to = pair("to")?;
                ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt()
            }
            "Arc" => {
                let radius = body
                    .get("radius")
                    .and_then(Value::as_f64)
                    .unwrap_or(f64::NAN);
                let length = body
                    .get("length")
                    .and_then(Value::as_f64)
                    .unwrap_or(f64::NAN);
                if !radius.is_finite() || radius <= 0.0 {
                    return Err(format!("arc radius {radius} is not positive"));
                }
                if !length.is_finite() || length < 0.0 {
                    return Err(format!("arc length {length} is negative"));
                }
                length
            }
            other => return Err(format!("unknown path piece kind {other:?}")),
        };
        total_length += len;
        steps += if len <= 0.0 {
            match brush_type {
                "Marker" | "Custom" | "Image" => 9,
                _ => 1,
            }
        } else {
            ((len / pitch).round() as u64).max(1)
        };
        if steps > 1_000_000 {
            return Err("brush stroke steps exceeds the limit 1000000".to_string());
        }
    }
    // Transform singularity.
    if let Some(Value::Array(m)) = obj.get("transform") {
        if m.len() != 6 {
            return Err("stroke transform is not a 6-element affine".to_string());
        }
        let v: Vec<f64> = m.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        if v.iter().any(|x| !x.is_finite()) {
            return Err("stroke transform is not finite".to_string());
        }
        if v[0] * v[3] - v[1] * v[2] == 0.0 {
            return Err("singular stroke transform: determinant is zero".to_string());
        }
    }
    let seed = obj.get("seed").and_then(Value::as_u64).unwrap_or(0);
    Ok(SpecSummary {
        pieces: pieces.len(),
        steps,
        total_length,
        seed,
        brush_type: brush_type.to_string(),
    })
}

/// A short summary of a validated spec.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecSummary {
    /// Piece count.
    pub pieces: usize,
    /// Estimated step count (the walk's formula).
    pub steps: u64,
    /// Total arc length, px.
    pub total_length: f64,
    /// Stroke seed.
    pub seed: u64,
    /// Brush family name.
    pub brush_type: String,
}

/// Set one brush parameter (`weight`, `spacing`, ...) on
/// a spec value, re-validating the whole spec after the
/// edit. Returns the edited spec.
pub fn set_brush_param(spec: &Value, key: &str, value: f64) -> Result<Value, String> {
    if ![
        "weight",
        "scatter",
        "sharpness",
        "grain",
        "opacity",
        "spacing",
        "pressure_min",
        "pressure_max",
        "noise",
    ]
    .contains(&key)
    {
        return Err(format!("{key} is not an editable brush parameter"));
    }
    let mut edited = spec.clone();
    let brush = edited
        .get_mut("brush")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "stroke spec carries no brush record".to_string())?;
    brush.insert(key.to_string(), serde_json::json!(value));
    validate_spec(&edited)?;
    Ok(edited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_form_is_sorted_and_stable() {
        let spec = line_spec("pen", 7, [0, 0, 0, 255], [10.0, 10.0, 90.0, 10.0]).expect("spec");
        let a = canonical_json(&spec);
        let b = canonical_json(&spec);
        assert_eq!(a, b);
        assert!(a.starts_with("{\"brush\":"));
        // The pen row's numbers, as data.
        assert!(a.contains("\"weight\":0.25"));
        assert!(a.contains("\"seed\":7"));
    }

    #[test]
    fn all_standard_brushes_validate_inside_a_spec() {
        for name in STANDARD_BRUSH_NAMES {
            let spec = line_spec(name, 1, [0, 0, 0, 255], [0.0, 0.0, 10.0, 0.0])
                .unwrap_or_else(|err| panic!("{name}: {err}"));
            validate_spec(&spec).unwrap_or_else(|err| panic!("{name}: {err}"));
        }
        // Marker carries its nib.
        let marker = standard_brush("marker").expect("marker");
        assert_eq!(marker["marker_tip"]["thickness"], serde_json::json!(0.35));
    }

    #[test]
    fn set_brush_param_edits_and_revalidates() {
        let spec = line_spec("pen", 7, [0, 0, 0, 255], [10.0, 10.0, 90.0, 10.0]).expect("spec");
        let edited = set_brush_param(&spec, "weight", 0.5).expect("edit");
        assert_eq!(edited["brush"]["weight"], serde_json::json!(0.5));
        // Out-of-range edits are refused, spec unchanged.
        assert!(set_brush_param(&spec, "weight", 0.0).is_err());
        assert!(set_brush_param(&spec, "bogus", 1.0).is_err());
    }

    #[test]
    fn adversarial_specs_are_refused_by_name() {
        // Singular transform.
        let mut spec = line_spec("pen", 7, [0, 0, 0, 255], [10.0, 10.0, 90.0, 10.0]).expect("spec");
        spec["transform"] = serde_json::json!([1.0, 2.0, 2.0, 4.0, 0.0, 0.0]);
        let err = validate_spec(&spec).expect_err("refused");
        assert!(err.contains("singular stroke transform"), "{err}");
        // Out-of-range pressure curve.
        let mut spec = line_spec("pen", 7, [0, 0, 0, 255], [10.0, 10.0, 90.0, 10.0]).expect("spec");
        spec["brush"]["pressure"] = serde_json::json!({
            "Custom": {"points": [[0.0, 0.0], [1.0, 1.5]], "variation": 0.0}
        });
        let err = validate_spec(&spec).expect_err("refused");
        assert!(err.contains("out of range"), "{err}");
        // Unknown field.
        let mut spec = line_spec("pen", 7, [0, 0, 0, 255], [10.0, 10.0, 90.0, 10.0]).expect("spec");
        spec["surprise"] = serde_json::json!(1);
        assert!(validate_spec(&spec).is_err());
        // Empty pieces.
        let mut spec = line_spec("pen", 7, [0, 0, 0, 255], [10.0, 10.0, 90.0, 10.0]).expect("spec");
        spec["pieces"] = serde_json::json!([]);
        assert!(validate_spec(&spec).is_err());
    }
}
