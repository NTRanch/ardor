//! The cel law for group-22 scene documents (SK-0702,
//! measured — not textbook), as ardor-side data machinery:
//! validation of a material's `cel` block, extraction of the
//! cel blocks a scene declares, and the §9 value census over
//! a rendered PNG.
//!
//! Ardor does not render. A scene-3d/1 material (an authoring
//! piece/character block, or a runtime material object) may
//! carry a frozen cel spec:
//!
//! ```text
//! cel: {
//!   base: [r, g, b],              // the lit band colour
//!   steps: 2 | 3 | 4,
//!   thresholds: [...],            // normalised post-gain space
//!   gain: number > 0,             // G = 0.85 / measured maximum
//!   ratios: {lit, mid, shadow, deep},
//!   ratios_override: bool,        // optional; see below
//!   subject_height_m: number,     // optional; arms the
//!                                 // outline range rule
//!   outline: {width_pct, color?}, // width as % of height
//! }
//! ```
//!
//! The law (SK-0702 §2/§3/§4): thresholds in normalised
//! post-gain space are 2-step {0.18}, 3-step {0.12, 0.30}
//! (default), 4-step {0.12, 0.22, 0.38}; band colours derive
//! from the base by value ratio, hue held — lit 1.00, mid
//! 0.78, shadow 0.58, deep 0.36. Custom thresholds are
//! admitted when they are strictly increasing inside (0, 1);
//! custom ratios are admitted only behind an explicit
//! `ratios_override: true`, and even then must stay in
//! (0, 1] and strictly decrease across the band order.
//! Hard terminators only: SSS and gradient terms on a cel
//! material are refused by name. A cel scene carries ONE
//! key light. The outline width rule (0.4–1.0 % of the
//! subject height) fires where the cel block declares
//! `subject_height_m` — the percentage is meaningless
//! without the height it is a percentage of.
//!
//! The §9 census (SK-0702 §9) measures a delivered PNG the
//! way the intake proof did: distinct subject values, the
//! top-8 share, and per-material band presence against the
//! scene's declared cel materials. PASS = at most 40
//! distinct subject values, top-8 share at least 95 %, and
//! at least 2 band colours present per declared material.
//! A gradient melt is named, never argued about.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::pngcodec;

/// Steps a cel material may declare.
pub const CEL_STEPS: [u64; 3] = [2, 3, 4];
/// Band names in lit-to-deepest order.
pub const BAND_ORDER: [&str; 4] = ["lit", "mid", "shadow", "deep"];
/// Outline width bounds, percent of subject height.
pub const OUTLINE_PCT_MIN: f64 = 0.4;
/// Outline width bounds, percent of subject height.
pub const OUTLINE_PCT_MAX: f64 = 1.0;
/// §9 gate: maximum distinct subject values.
pub const GATE_MAX_DISTINCT: usize = 40;
/// §9 gate: minimum top-8 share of subject pixels.
pub const GATE_TOP8_MIN: f64 = 0.95;
/// §9 gate: minimum band colours present per material.
pub const GATE_MIN_BANDS: usize = 2;
/// Bounded census input (PNG bytes), named per fleet law.
pub const MAX_CENSUS_BYTES: usize = 64 * 1024 * 1024;

const TOL: f64 = 1e-6;

/// The law's thresholds for a step count, in normalised
/// post-gain space.
pub fn law_thresholds(steps: u64) -> Option<&'static [f64]> {
    match steps {
        2 => Some(&[0.18]),
        3 => Some(&[0.12, 0.30]),
        4 => Some(&[0.12, 0.22, 0.38]),
        _ => None,
    }
}

/// The law's value ratio for one band.
pub fn law_ratio(band: &str) -> Option<f64> {
    match band {
        "lit" => Some(1.00),
        "mid" => Some(0.78),
        "shadow" => Some(0.58),
        "deep" => Some(0.36),
        _ => None,
    }
}

/// The bands a step count uses, lit first.
pub fn bands_for_steps(steps: u64) -> &'static [&'static str] {
    match steps {
        2 => &["lit", "shadow"],
        3 => &["lit", "shadow", "deep"],
        4 => &["lit", "mid", "shadow", "deep"],
        _ => &[],
    }
}

fn finding(code: &str, node: Option<&str>, message: String) -> Value {
    json!({"code": code, "node": node, "message": message})
}

fn vec3_unit(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut out = [0.0; 3];
    for (i, c) in a.iter().enumerate() {
        out[i] = c
            .as_f64()
            .filter(|n| n.is_finite() && (0.0..=1.0).contains(n))?;
    }
    Some(out)
}

/// Scan one object (a cel block or its containing material /
/// kind block) for the terms the law forbids on a cel
/// material: subsurface scattering and gradient ramps.
/// Presence with a zero/false value is inert and admitted;
/// any live value is a named finding.
fn check_forbidden_terms(node_id: &str, obj: &Value, findings: &mut Vec<Value>) {
    let live = |v: &Value| match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::Null => false,
        _ => true,
    };
    for key in [
        "sss",
        "subsurface",
        "subsurface_radius",
        "subsurface_weight",
    ] {
        if let Some(v) = obj.get(key)
            && live(v)
        {
            findings.push(finding(
                "cel_sss_forbidden",
                Some(node_id),
                format!(
                    "node {node_id}: '{key}' is present on a cel material — subsurface \
                     scattering bleeds light across the terminator and melts the break \
                     (SK-0702: SSS = 0 on cel materials)"
                ),
            ));
            break;
        }
    }
    for key in ["gradient", "smoothstep"] {
        if obj.get(key).is_some() {
            findings.push(finding(
                "cel_gradient_forbidden",
                Some(node_id),
                format!(
                    "node {node_id}: '{key}' is present on a cel material — cel bands are \
                     hard terminators; a gradient term is a melt by construction"
                ),
            ));
            return;
        }
    }
    if let Some(interp) = obj.get("interpolation")
        && interp.as_str() != Some("constant")
    {
        findings.push(finding(
            "cel_gradient_forbidden",
            Some(node_id),
            format!(
                "node {node_id}: interpolation {interp} on a cel material — the ramp \
                 interpolation is CONSTANT or the material is not cel"
            ),
        ));
    }
}

/// Validate one `cel` block. `container` is the object the
/// block rides in (the authoring kind block, or the runtime
/// material object): forbidden terms are hunted in both.
pub fn check_cel_block(node_id: &str, cel: &Value, container: &Value, findings: &mut Vec<Value>) {
    let Some(cel_obj) = cel.as_object() else {
        findings.push(finding(
            "cel_malformed",
            Some(node_id),
            format!("node {node_id}: cel must be an object"),
        ));
        return;
    };
    check_forbidden_terms(node_id, cel, findings);
    if container != cel {
        check_forbidden_terms(node_id, container, findings);
    }
    for key in cel_obj.keys() {
        if ![
            "base",
            "steps",
            "thresholds",
            "gain",
            "ratios",
            "ratios_override",
            "subject_height_m",
            "outline",
        ]
        .contains(&key.as_str())
        {
            findings.push(finding(
                "cel_unknown_field",
                Some(node_id),
                format!("node {node_id}: unknown cel field {key:?}"),
            ));
        }
    }
    if vec3_unit(cel_obj.get("base")).is_none() {
        findings.push(finding(
            "cel_malformed",
            Some(node_id),
            format!(
                "node {node_id}: cel base must be [r, g, b] with each in [0, 1] \
                 (the lit band colour)"
            ),
        ));
    }
    let steps = cel_obj.get("steps").and_then(Value::as_u64);
    match steps {
        Some(s) if CEL_STEPS.contains(&s) => {}
        _ => findings.push(finding(
            "cel_steps_invalid",
            Some(node_id),
            format!(
                "node {node_id}: cel steps must be one of 2, 3, 4, got {:?}",
                cel_obj.get("steps")
            ),
        )),
    }
    if let Some(steps) = steps.filter(|s| CEL_STEPS.contains(s)) {
        check_thresholds(node_id, cel_obj, steps, findings);
        check_ratios(node_id, cel_obj, steps, findings);
    }
    match cel_obj.get("gain").and_then(Value::as_f64) {
        Some(g) if g.is_finite() && g > 0.0 => {}
        _ => findings.push(finding(
            "cel_gain_invalid",
            Some(node_id),
            format!(
                "node {node_id}: cel gain must be a finite number > 0 \
                 (G = 0.85 / the measured sub-light maximum of the rig)"
            ),
        )),
    }
    check_outline(node_id, cel_obj, findings);
}

fn check_thresholds(
    node_id: &str,
    cel: &Map<String, Value>,
    steps: u64,
    findings: &mut Vec<Value>,
) {
    let law = law_thresholds(steps).unwrap_or(&[]);
    let parsed: Option<Vec<f64>> = cel
        .get("thresholds")
        .and_then(Value::as_array)
        .and_then(|a| {
            a.iter()
                .map(|v| v.as_f64().filter(|n| n.is_finite()))
                .collect()
        });
    let ok = match &parsed {
        Some(t) if t.len() == law.len() => {
            let matches_law = t.iter().zip(law.iter()).all(|(a, b)| (a - b).abs() <= TOL);
            let sane_custom =
                t.iter().all(|x| *x > 0.0 && *x < 1.0) && t.windows(2).all(|w| w[1] > w[0]);
            matches_law || sane_custom
        }
        _ => false,
    };
    if !ok {
        findings.push(finding(
            "cel_thresholds_invalid",
            Some(node_id),
            format!(
                "node {node_id}: cel thresholds must be the normalised table for \
                 {steps} steps ({}) or strictly increasing values in (0, 1)",
                law.iter()
                    .map(|t| t.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
}

fn check_ratios(node_id: &str, cel: &Map<String, Value>, steps: u64, findings: &mut Vec<Value>) {
    let bands = bands_for_steps(steps);
    let Some(ratios) = cel.get("ratios").and_then(Value::as_object) else {
        findings.push(finding(
            "cel_malformed",
            Some(node_id),
            format!(
                "node {node_id}: cel ratios must be an object over the band names \
                 (lit, mid, shadow, deep)"
            ),
        ));
        return;
    };
    for key in ratios.keys() {
        if !BAND_ORDER.contains(&key.as_str()) {
            findings.push(finding(
                "cel_unknown_field",
                Some(node_id),
                format!("node {node_id}: unknown cel ratio band {key:?}"),
            ));
        }
    }
    for band in bands {
        if ratios.get(*band).and_then(Value::as_f64).is_none() {
            findings.push(finding(
                "cel_malformed",
                Some(node_id),
                format!(
                    "node {node_id}: cel ratios is missing the '{band}' band \
                     a {steps}-step material uses"
                ),
            ));
            return;
        }
    }
    let override_on = cel
        .get("ratios_override")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if override_on {
        // An override still obeys the shape of the law:
        // values in (0, 1], strictly decreasing lit -> deep.
        let mut prev = f64::INFINITY;
        let mut ok = true;
        for band in BAND_ORDER {
            if let Some(v) = ratios.get(band).and_then(Value::as_f64) {
                if !v.is_finite() || v <= 0.0 || v > 1.0 || v >= prev {
                    ok = false;
                }
                prev = v;
            }
        }
        if !ok {
            findings.push(finding(
                "cel_ratios_off_law",
                Some(node_id),
                format!(
                    "node {node_id}: cel ratios_override is set but the ratios are \
                     not in (0, 1] strictly decreasing across lit, mid, shadow, deep"
                ),
            ));
        }
    } else {
        for (band, value) in ratios {
            let Some(v) = value.as_f64() else {
                continue;
            };
            if let Some(law) = law_ratio(band)
                && (v - law).abs() > TOL
            {
                findings.push(finding(
                    "cel_ratios_off_law",
                    Some(node_id),
                    format!(
                        "node {node_id}: cel ratio '{band}' is {v} but the law's table \
                         says {law} — off-table ratios need an explicit \
                         ratios_override: true"
                    ),
                ));
            }
        }
    }
}

fn check_outline(node_id: &str, cel: &Map<String, Value>, findings: &mut Vec<Value>) {
    let height = cel.get("subject_height_m").and_then(Value::as_f64);
    if let Some(h) = cel.get("subject_height_m")
        && height.is_none_or(|n| !n.is_finite() || n <= 0.0)
    {
        findings.push(finding(
            "cel_malformed",
            Some(node_id),
            format!("node {node_id}: cel subject_height_m must be a finite number > 0, got {h}"),
        ));
    }
    let Some(outline) = cel.get("outline").and_then(Value::as_object) else {
        findings.push(finding(
            "cel_malformed",
            Some(node_id),
            format!(
                "node {node_id}: cel outline must be an object \
                 {{width_pct, color?}} — width as a percent of the subject height"
            ),
        ));
        return;
    };
    for key in outline.keys() {
        if !["width_pct", "color"].contains(&key.as_str()) {
            findings.push(finding(
                "cel_unknown_field",
                Some(node_id),
                format!("node {node_id}: unknown cel outline field {key:?}"),
            ));
        }
    }
    if let Some(color) = outline.get("color")
        && vec3_unit(Some(color)).is_none()
    {
        findings.push(finding(
            "cel_malformed",
            Some(node_id),
            format!("node {node_id}: cel outline color must be [r, g, b] with each in [0, 1]"),
        ));
    }
    match outline.get("width_pct").and_then(Value::as_f64) {
        Some(w) if w.is_finite() && w > 0.0 => {
            if height.is_some_and(|h| h.is_finite() && h > 0.0)
                && !(OUTLINE_PCT_MIN..=OUTLINE_PCT_MAX).contains(&w)
            {
                findings.push(finding(
                    "cel_outline_out_of_range",
                    Some(node_id),
                    format!(
                        "node {node_id}: cel outline width_pct {w} is outside \
                         {OUTLINE_PCT_MIN}–{OUTLINE_PCT_MAX} % of the declared \
                         subject height"
                    ),
                ));
            }
        }
        _ => findings.push(finding(
            "cel_malformed",
            Some(node_id),
            format!(
                "node {node_id}: cel outline width_pct must be a finite number > 0 \
                 (percent of the subject height; the law's band is \
                 {OUTLINE_PCT_MIN}–{OUTLINE_PCT_MAX})"
            ),
        )),
    }
}

/// Every cel block a scene declares, as (node id, block):
/// the authoring kind block's `cel` (piece / character) or
/// the runtime material object's `cel`. Document order.
pub fn cel_blocks(doc: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let Some(nodes) = doc.get("nodes").and_then(Value::as_array) else {
        return out;
    };
    for node in nodes {
        let id = node
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(cel) = node.get("material").and_then(|m| m.get("cel")) {
            out.push((id.clone(), cel.clone()));
        }
        for kind in ["piece", "character"] {
            if let Some(cel) = node.get(kind).and_then(|b| b.get("cel")) {
                out.push((id.clone(), cel.clone()));
            }
        }
    }
    out
}

/// The 8-bit band colours a cel block declares: base x
/// ratio per band of its step count, hue held. This is the
/// expectation the §9 census checks a render against.
pub fn band_colours(cel: &Value) -> Vec<(String, [u8; 3])> {
    let Some(base) = vec3_unit(cel.get("base")) else {
        return Vec::new();
    };
    let steps = cel.get("steps").and_then(Value::as_u64).unwrap_or(3);
    let ratios = cel.get("ratios");
    bands_for_steps(steps)
        .iter()
        .map(|band| {
            let ratio = ratios
                .and_then(|r| r.get(*band))
                .and_then(Value::as_f64)
                .or_else(|| law_ratio(band))
                .unwrap_or(1.0);
            let rgb = [
                (base[0] * ratio * 255.0).round().clamp(0.0, 255.0) as u8,
                (base[1] * ratio * 255.0).round().clamp(0.0, 255.0) as u8,
                (base[2] * ratio * 255.0).round().clamp(0.0, 255.0) as u8,
            ];
            (band.to_string(), rgb)
        })
        .collect()
}

/// The §9 value census over one PNG's bytes. `doc` (when
/// given) supplies the declared cel materials for the
/// per-material band check; `background` (when given) names
/// the field colour the subject is measured against —
/// otherwise the subject is everything that is not the
/// corners' majority colour.
pub fn census_png(
    bytes: &[u8],
    doc: Option<&Value>,
    background: Option<[u8; 3]>,
) -> Result<Value, String> {
    if bytes.len() > MAX_CENSUS_BYTES {
        return Err(format!(
            "PNG is {} bytes; the census bound is {MAX_CENSUS_BYTES}",
            bytes.len()
        ));
    }
    let img = pngcodec::decode_png_rgba(bytes)?;
    let px = |x: u32, y: u32| -> [u8; 3] {
        let i = ((y * img.width + x) * 4) as usize;
        [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
    };
    let background = background.unwrap_or_else(|| {
        let corners = [
            px(0, 0),
            px(img.width - 1, 0),
            px(0, img.height - 1),
            px(img.width - 1, img.height - 1),
        ];
        let mut best = corners[0];
        let mut best_n = 0;
        for c in corners {
            let n = corners.iter().filter(|k| **k == c).count();
            if n > best_n {
                best_n = n;
                best = c;
            }
        }
        best
    });
    let mut counts: BTreeMap<[u8; 3], u64> = BTreeMap::new();
    let mut subject: u64 = 0;
    for y in 0..img.height {
        for x in 0..img.width {
            let c = px(x, y);
            if c != background {
                *counts.entry(c).or_default() += 1;
                subject += 1;
            }
        }
    }
    let mut findings: Vec<Value> = Vec::new();
    if subject == 0 {
        findings.push(finding(
            "cel_census_no_subject",
            None,
            "the frame carries no subject pixels (every pixel is the background colour)"
                .to_string(),
        ));
    }
    let mut ranked: Vec<([u8; 3], u64)> = counts.iter().map(|(c, n)| (*c, *n)).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let top8: u64 = ranked.iter().take(8).map(|(_, n)| *n).sum();
    let top8_share = if subject > 0 {
        top8 as f64 / subject as f64
    } else {
        0.0
    };
    if counts.len() > GATE_MAX_DISTINCT {
        findings.push(finding(
            "cel_census_melt",
            None,
            format!(
                "gradient melt: {} distinct subject values exceeds the \
                 {GATE_MAX_DISTINCT}-value gate — intermediate values mean a \
                 soft ramp or filtered edge, not hard terminators",
                counts.len()
            ),
        ));
    }
    if subject > 0 && top8_share < GATE_TOP8_MIN {
        findings.push(finding(
            "cel_census_top8_share",
            None,
            format!(
                "top-8 share {top8_share:.4} is below the {GATE_TOP8_MIN} gate — \
                 the subject's pixels are spread over too many values"
            ),
        ));
    }
    let mut materials: Vec<Value> = Vec::new();
    if let Some(doc) = doc {
        for (node_id, cel) in cel_blocks(doc) {
            let bands: Vec<Value> = band_colours(&cel)
                .iter()
                .map(|(band, rgb)| {
                    json!({
                        "band": band,
                        "rgb": rgb,
                        "present": counts.contains_key(rgb),
                    })
                })
                .collect();
            let present = bands
                .iter()
                .filter(|b| b["present"] == Value::Bool(true))
                .count();
            if present < GATE_MIN_BANDS {
                findings.push(finding(
                    "cel_census_band_missing",
                    Some(&node_id),
                    format!(
                        "material on node {node_id}: only {present} of its declared \
                         band colours are present in the frame; the gate requires \
                         at least {GATE_MIN_BANDS}"
                    ),
                ));
            }
            materials.push(json!({
                "node": node_id,
                "bands_present": present,
                "bands": bands,
            }));
        }
    }
    let top_values: Vec<Value> = ranked
        .iter()
        .take(8)
        .map(|(rgb, n)| {
            json!({
                "rgb": rgb,
                "pixels": n,
                "share": if subject > 0 { *n as f64 / subject as f64 } else { 0.0 },
            })
        })
        .collect();
    Ok(json!({
        "format": "cel-census/1",
        "width": img.width,
        "height": img.height,
        "background": background,
        "subject_pixels": subject,
        "distinct_values": counts.len(),
        "top8_share": top8_share,
        "top_values": top_values,
        "materials": materials,
        "findings": findings,
        "verdict": if findings.is_empty() { "pass" } else { "fail" },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cel_doc(cel: Value) -> Value {
        json!({
            "format": "scene-3d/1", "id": "demo", "title": "Demo",
            "active_camera": "cam",
            "nodes": [
                {"id": "hero", "kind": "piece", "parent": null,
                 "piece": {"asset": "hero.glb", "cel": cel}},
                {"id": "key", "kind": "light", "parent": null,
                 "light": {"light_kind": "directional", "intensity": 30.0}},
                {"id": "cam", "kind": "camera", "parent": null,
                 "camera": {"fov_deg": 50.0, "near_m": 0.1, "far_m": 10.0}},
            ],
        })
    }

    fn law_cel() -> Value {
        json!({
            "base": [0.8, 0.3, 0.2],
            "steps": 3,
            "thresholds": [0.12, 0.30],
            "gain": 3.7,
            "ratios": {"lit": 1.0, "shadow": 0.58, "deep": 0.36},
            "subject_height_m": 1.6,
            "outline": {"width_pct": 0.6, "color": [0.05, 0.04, 0.04]},
        })
    }

    fn codes(findings: &[Value]) -> Vec<String> {
        findings
            .iter()
            .filter_map(|f| f["code"].as_str().map(str::to_string))
            .collect()
    }

    // validation half
    #[test]
    fn law_cel_block_is_clean() {
        let cel = law_cel();
        let mut findings = Vec::new();
        check_cel_block("hero", &cel, &cel, &mut findings);
        assert!(findings.is_empty(), "{findings:?}");
        let blocks = cel_blocks(&cel_doc(law_cel()));
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].0, "hero");
        let bands = band_colours(&law_cel());
        assert_eq!(bands.len(), 3);
        assert_eq!(bands[0], ("lit".to_string(), [204, 77, 51]));
    }

    #[test]
    fn flat_banded_png_passes_the_census() {
        // Three materials x three bands, flat blocks on a
        // white field; the smallest band is ~2% of the
        // subject so the top-8 share clears 0.95.
        let doc = cel_doc(law_cel());
        let mut doc2 = doc.clone();
        doc2["nodes"].as_array_mut().unwrap().push(json!({
            "id": "prop", "kind": "piece", "parent": null,
            "piece": {"asset": "prop.glb", "cel": {
                "base": [0.2, 0.5, 0.85], "steps": 3,
                "thresholds": [0.12, 0.30], "gain": 3.7,
                "ratios": {"lit": 1.0, "shadow": 0.58, "deep": 0.36},
                "outline": {"width_pct": 0.6}}}}));
        let (w, h) = (60u32, 40u32);
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        let paint = |rgba: &mut Vec<u8>, x0: u32, x1: u32, rgb: [u8; 3]| {
            for y in 4..36u32 {
                for x in x0..x1 {
                    let i = ((y * w + x) * 4) as usize;
                    rgba[i] = rgb[0];
                    rgba[i + 1] = rgb[1];
                    rgba[i + 2] = rgb[2];
                }
            }
        };
        for (node_cel, x0) in [
            (law_cel(), 2u32),
            (doc2["nodes"][3]["piece"]["cel"].clone(), 30u32),
        ] {
            let bands = band_colours(&node_cel);
            paint(&mut rgba, x0, x0 + 9, bands[0].1);
            paint(&mut rgba, x0 + 9, x0 + 18, bands[1].1);
            paint(&mut rgba, x0 + 18, x0 + 26, bands[2].1);
        }
        let bytes = pngcodec::encode_png_rgba(w, h, &rgba);
        let out = census_png(&bytes, Some(&doc2), None).unwrap();
        assert_eq!(out["verdict"], "pass", "{out}");
        assert_eq!(out["distinct_values"], 6);
        assert_eq!(out["materials"].as_array().unwrap().len(), 2);
    }

    // adversarial half
    #[test]
    fn gradient_png_fails_with_the_melt_named() {
        let (w, h) = (64u32, 16u32);
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let v = (x * 4) as u8;
                rgba[i] = v;
                rgba[i + 1] = v;
                rgba[i + 2] = v;
            }
        }
        let bytes = pngcodec::encode_png_rgba(w, h, &rgba);
        let out = census_png(&bytes, None, Some([255, 255, 255])).unwrap();
        assert_eq!(out["verdict"], "fail", "{out}");
        let found = codes(out["findings"].as_array().unwrap());
        assert!(found.contains(&"cel_census_melt".to_string()), "{found:?}");
    }

    #[test]
    fn every_named_finding_fires() {
        let mut bad = law_cel();
        bad["steps"] = json!(5);
        let mut f = Vec::new();
        check_cel_block("hero", &bad, &bad, &mut f);
        assert!(
            codes(&f).contains(&"cel_steps_invalid".to_string()),
            "{f:?}"
        );

        let mut bad = law_cel();
        bad["thresholds"] = json!([0.30, 0.12]);
        let mut f = Vec::new();
        check_cel_block("hero", &bad, &bad, &mut f);
        assert!(
            codes(&f).contains(&"cel_thresholds_invalid".to_string()),
            "{f:?}"
        );

        let mut bad = law_cel();
        bad["gain"] = json!(0.0);
        let mut f = Vec::new();
        check_cel_block("hero", &bad, &bad, &mut f);
        assert!(codes(&f).contains(&"cel_gain_invalid".to_string()), "{f:?}");

        let mut bad = law_cel();
        bad["ratios"]["shadow"] = json!(0.5);
        let mut f = Vec::new();
        check_cel_block("hero", &bad, &bad, &mut f);
        assert!(
            codes(&f).contains(&"cel_ratios_off_law".to_string()),
            "{f:?}"
        );
        // The same ratios behind an explicit override pass.
        bad["ratios_override"] = json!(true);
        let mut f = Vec::new();
        check_cel_block("hero", &bad, &bad, &mut f);
        assert!(f.is_empty(), "{f:?}");

        let mut bad = law_cel();
        bad["sss"] = json!(0.4);
        let mut f = Vec::new();
        check_cel_block("hero", &bad, &bad, &mut f);
        assert!(
            codes(&f).contains(&"cel_sss_forbidden".to_string()),
            "{f:?}"
        );

        let mut bad = law_cel();
        bad["interpolation"] = json!("linear");
        let mut f = Vec::new();
        check_cel_block("hero", &bad, &bad, &mut f);
        assert!(
            codes(&f).contains(&"cel_gradient_forbidden".to_string()),
            "{f:?}"
        );

        let mut bad = law_cel();
        bad["outline"]["width_pct"] = json!(2.5);
        let mut f = Vec::new();
        check_cel_block("hero", &bad, &bad, &mut f);
        assert!(
            codes(&f).contains(&"cel_outline_out_of_range".to_string()),
            "{f:?}"
        );
    }
}
