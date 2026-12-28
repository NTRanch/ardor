//! The deterministic auto-rigger (ITEM7-SPEC §2): role-named
//! PNG layers in, an `estate-rig/1` model out. The mechanism is
//! iki's editor auto-rigger (`generateIkiFromLayerSet`) rebuilt
//! natively for the estate core role set: pixel measurement ->
//! triangle grid meshes over each layer's box -> a matrix
//! `headDeformer` + a warp grid over the face plate carrying a
//! 2D ParamAngleX x ParamAngleY keyform lattice built from the
//! measured, clamped turn shifts -> eyelid-fold blink warps ->
//! iris gaze clipped to the eyes -> mouth warps from the
//! measured dark interior -> hair spring physics -> the declared
//! motion/loop/expression tables (upstream's fixed set, filtered
//! to the parameters this rig declares).
//!
//! Out of scope by spec, named as residuals in the crate docs:
//! upstream's rigPlan/patches/customParts/extraParameters zoo,
//! forearm poses, eyeSets, and atlas quantisation (the atlas
//! here is lossless).

use std::collections::BTreeMap;

use crate::measure::{Bbox, Layer, MeasureReport, measure_layers};
use crate::model::*;
use crate::png::{RgbaImage, encode_data_uri};

/// Roles in draw order (back to front) — the estate core set,
/// in upstream's declared order for the roles present.
pub const ROLE_ORDER: &[&str] = &[
    "hair_back",
    "body",
    "arm_L",
    "arm_R",
    "face",
    "blush_L",
    "blush_R",
    "nose",
    "mouth",
    "mouth_inner",
    "lip_lower",
    "lip_upper",
    "eye_L",
    "eye_R",
    "iris_L",
    "iris_R",
    "lash_L",
    "lash_R",
    "brow_L",
    "brow_R",
    "hair_side_L",
    "hair_side_R",
    "hair_front",
];

/// The lip set's roles, back to front.
pub const LIP_ROLES: &[&str] = &["mouth_inner", "lip_lower", "lip_upper"];

/// Hard input caps (bounded inputs, upstream's 64 MP class).
pub const MAX_LAYERS: usize = 64;
pub const MAX_PIXELS: u64 = 64_000_000;

fn role_known(role: &str) -> bool {
    ROLE_ORDER.contains(&role)
}

/// Check a layer set's shape: the rigger's named refusals.
/// Returns the canvas size on success.
pub fn check_layers(layers: &[Layer]) -> Result<(u32, u32), String> {
    if layers.is_empty() {
        return Err("layers: empty layer set".to_string());
    }
    if layers.len() > MAX_LAYERS {
        return Err(format!(
            "layers: {} layers exceeds the cap of {MAX_LAYERS}",
            layers.len()
        ));
    }
    let (w, h) = (layers[0].image.width, layers[0].image.height);
    if w == 0 || h == 0 || (w as u64) * (h as u64) > MAX_PIXELS {
        return Err(format!(
            "layers: canvas {w}x{h} exceeds the {MAX_PIXELS}-pixel cap"
        ));
    }
    let mut seen: Vec<&str> = Vec::new();
    for layer in layers {
        if !role_known(&layer.role) {
            return Err(format!(
                "layers: unknown role '{}' (the core role set is {})",
                layer.role,
                ROLE_ORDER.join(", ")
            ));
        }
        if seen.contains(&layer.role.as_str()) {
            return Err(format!("layers: role '{}' appears twice", layer.role));
        }
        seen.push(layer.role.as_str());
        if layer.image.width != w || layer.image.height != h {
            return Err(format!(
                "layers: role '{}' is {}x{}, expected {w}x{h} (all layers share the first layer's size)",
                layer.role, layer.image.width, layer.image.height
            ));
        }
        if layer.image.rgba.iter().skip(3).step_by(4).all(|&a| a == 0) {
            return Err(format!(
                "layers: role '{}' is a zero-alpha layer (no paint at all)",
                layer.role
            ));
        }
    }
    for required in ["face", "eye_L", "eye_R"] {
        if !seen.contains(&required) {
            return Err(format!("layers: missing required role '{required}'"));
        }
    }
    let has_mouth = seen.contains(&"mouth");
    let lips: Vec<&str> = LIP_ROLES.iter().copied().filter(|r| seen.contains(r)).collect();
    if has_mouth && !lips.is_empty() {
        return Err(
            "layers: role 'mouth' must not be mixed with the lip set (mouth_inner, lip_lower, lip_upper)"
                .to_string(),
        );
    }
    if !lips.is_empty() && lips.len() < LIP_ROLES.len() {
        let missing: Vec<&str> = LIP_ROLES.iter().copied().filter(|r| !lips.contains(r)).collect();
        return Err(format!(
            "layers: partial lip set: missing {}",
            missing.join(", ")
        ));
    }
    if !has_mouth && lips.is_empty() {
        return Err("layers: missing required role 'mouth' (or the lip set)".to_string());
    }
    Ok((w, h))
}

/// A grid mesh over a part's box: `cols` x `rows` cells in
/// part-local +-0.5 space, UVs into the layer's atlas band.
fn grid_mesh(cols: usize, rows: usize, uv: &UvRect) -> Mesh {
    let mut vertices = Vec::new();
    let mut uvs = Vec::new();
    for r in 0..=rows {
        for c in 0..=cols {
            let fx = c as f64 / cols as f64;
            let fy = r as f64 / rows as f64;
            vertices.push(fx - 0.5);
            vertices.push(0.5 - fy);
            uvs.push(uv.x + fx * uv.width);
            uvs.push(uv.y + fy * uv.height);
        }
    }
    let mut indices = Vec::new();
    let stride = (cols + 1) as u32;
    for r in 0..rows as u32 {
        for c in 0..cols as u32 {
            let a = r * stride + c;
            let b = a + 1;
            let d = a + stride;
            let e = d + 1;
            indices.extend_from_slice(&[a, d, b, b, d, e]);
        }
    }
    Mesh {
        vertices,
        uvs,
        indices,
    }
}

fn param(id: &str, min: f64, max: f64, default: f64) -> Parameter {
    Parameter {
        id: id.to_string(),
        name: None,
        min,
        max,
        default,
    }
}

fn zeros(n: usize) -> Vec<f64> {
    vec![0.0; n]
}

/// Rig a checked layer set into a model. The report the build
/// measured from is returned alongside (its turn fits carry the
/// clamps).
pub fn rig_layers(name: &str, layers: &[Layer]) -> Result<(Model, MeasureReport), String> {
    let (w, h) = check_layers(layers)?;
    let report = measure_layers(layers);
    let measure_of = |role: &str| report.layers.iter().find(|m| m.role == role);
    let bbox_of = |role: &str| measure_of(role).and_then(|m| m.bbox);
    let head = report.head.as_ref().ok_or_else(|| {
        "layers: the face/eye layers measured no head (a required layer is empty)".to_string()
    })?;
    let face_box = head.face_bbox;
    let (fw, fh) = (w as f64, h as f64);
    // Image space -> model space: origin at canvas centre, +y up.
    let mx = |x: f64| x - fw / 2.0;
    let my = |y: f64| fh / 2.0 - y;

    // ---- atlas: the layers stacked vertically in role order,
    // lossless. Layer i's band starts at y = i * h.
    let present: Vec<&Layer> = ROLE_ORDER
        .iter()
        .filter_map(|role| layers.iter().find(|l| &l.role == role))
        .collect();
    let mut atlas = RgbaImage {
        width: w,
        height: h * present.len() as u32,
        rgba: vec![0; (w * h * present.len() as u32 * 4) as usize],
    };
    for (i, layer) in present.iter().enumerate() {
        let band = i * (h as usize) * (w as usize) * 4;
        atlas.rgba[band..band + layer.image.rgba.len()].copy_from_slice(&layer.image.rgba);
    }
    let atlas_uri = encode_data_uri(&atlas)?;
    // A part's UV rect is its own box's sub-rect of its layer's
    // atlas band (the band holds the full layer; the part's box
    // is the layer's alpha bbox inside it).
    let band_uv = |i: usize, bb: Bbox| -> UvRect {
        let atlas_h = fh * present.len() as f64;
        UvRect {
            x: bb.x as f64 / fw,
            y: (i as f64 * fh + bb.y as f64) / atlas_h,
            width: bb.width as f64 / fw,
            height: bb.height as f64 / atlas_h,
        }
    };

    // ---- parameters: the fixed core set + the conditional set
    // the layers present support.
    let has = |role: &str| layers.iter().any(|l| l.role == role);
    let mut parameters = vec![
        param("ParamAngleX", -30.0, 30.0, 0.0),
        param("ParamAngleY", -30.0, 30.0, 0.0),
        param("ParamAngleZ", -30.0, 30.0, 0.0),
        param("ParamEyeLOpen", 0.0, 1.0, 1.0),
        param("ParamEyeROpen", 0.0, 1.0, 1.0),
        param("ParamEyeBallX", -1.0, 1.0, 0.0),
        param("ParamEyeBallY", -1.0, 1.0, 0.0),
        param("ParamMouthOpenY", 0.0, 1.0, 0.0),
        param("ParamMouthForm", -1.0, 1.0, 0.0),
        param("ParamBreath", 0.0, 1.0, 0.0),
    ];
    if has("brow_L") || has("brow_R") {
        parameters.push(param("ParamBrowLY", -1.0, 1.0, 0.0));
        parameters.push(param("ParamBrowRY", -1.0, 1.0, 0.0));
    }
    if has("blush_L") || has("blush_R") {
        parameters.push(param("ParamCheek", 0.0, 1.0, 0.0));
    }
    if has("body") {
        parameters.push(param("ParamBodyAngleX", -10.0, 10.0, 0.0));
        parameters.push(param("ParamBodyAngleY", -10.0, 10.0, 0.0));
        parameters.push(param("ParamBodyAngleZ", -10.0, 10.0, 0.0));
    }
    if has("arm_L") {
        parameters.push(param("ParamArmL", -30.0, 30.0, 0.0));
    }
    if has("arm_R") {
        parameters.push(param("ParamArmR", -30.0, 30.0, 0.0));
    }
    if has("hair_front") {
        parameters.push(param("ParamHairSwayX", -1.0, 1.0, 0.0));
    }
    if has("hair_back") {
        parameters.push(param("ParamHairBackSway", -1.0, 1.0, 0.0));
    }
    let declared: Vec<&str> = parameters.iter().map(|p| p.id.as_str()).collect();
    let expressions = default_expressions(&declared);
    let motions = default_motions(&declared);
    let loops = default_loops(&declared);

    // ---- deformers: headDeformer (matrix) over faceWarp (warp
    // grid on the face plate, 2D turn lattice).
    let pad = 4.0;
    let grid_x0 = mx(face_box.x as f64) - pad;
    let grid_x1 = mx(face_box.right() as f64) + pad;
    let grid_y_top = my(face_box.y as f64) + pad;
    let grid_y_bot = my(face_box.bottom() as f64) - pad;
    let (gc, gr) = (4usize, 4usize);
    let mut grid_points = Vec::new();
    for r in 0..=gr {
        for c in 0..=gc {
            grid_points.push(grid_x0 + (grid_x1 - grid_x0) * (c as f64 / gc as f64));
            grid_points.push(grid_y_top + (grid_y_bot - grid_y_top) * (r as f64 / gr as f64));
        }
    }
    // Turn lattice: at full AngleX the grid shifts by the mean
    // fitted feature shift (in model px) and foreshortens 15%
    // toward the face centre; at full AngleY it shifts a quarter
    // of that vertically. Zero at rest (the (0, 0) cell).
    let mean_shift = if report.turn_fits.is_empty() {
        0.0
    } else {
        report
            .turn_fits
            .iter()
            .map(|f| f.fitted_fraction)
            .sum::<f64>()
            / report.turn_fits.len() as f64
    };
    let shift_px = mean_shift * head.half_width_at_eye_row;
    let mut keyforms2d = Vec::new();
    for vy in [-30.0f64, 0.0, 30.0] {
        for vx in [-30.0f64, 0.0, 30.0] {
            let sx = shift_px * (vx / 30.0);
            let sy = shift_px * 0.25 * (vy / 30.0);
            let mut offsets = Vec::with_capacity(grid_points.len());
            for pt in grid_points.as_chunks::<2>().0 {
                offsets.push(sx - 0.15 * (vx / 30.0).abs() * (pt[0] - mx(head.centre_x)));
                offsets.push(sy);
            }
            keyforms2d.push(Keyform2d { offsets });
        }
    }
    let head_pivot = Pivot {
        x: mx(head.centre_x),
        y: my(face_box.bottom() as f64),
    };
    let deformers = vec![
        Deformer {
            kind: None,
            id: "headDeformer".to_string(),
            parent: None,
            pivot: Some(head_pivot),
            transform: None,
            bindings: vec![DeformerBinding {
                parameter: "ParamAngleZ".to_string(),
                channel: MatrixChannel::Rotate,
                from: -30.0,
                to: 30.0,
            }],
            grid: None,
            warps: Vec::new(),
            warp2d: None,
        },
        Deformer {
            kind: Some("warp".to_string()),
            id: "faceWarp".to_string(),
            parent: Some("headDeformer".to_string()),
            pivot: None,
            transform: None,
            bindings: Vec::new(),
            grid: Some(WarpGrid {
                cols: gc as u32,
                rows: gr as u32,
                points: grid_points.clone(),
            }),
            warps: Vec::new(),
            warp2d: Some(Warp2d {
                parameter: "ParamAngleX".to_string(),
                parameter_y: "ParamAngleY".to_string(),
                values_x: vec![-30.0, 0.0, 30.0],
                values_y: vec![-30.0, 0.0, 30.0],
                keyforms2d,
            }),
        },
    ];

    // ---- parts.
    let mut parts: Vec<Part> = Vec::new();
    for (i, layer) in present.iter().enumerate() {
        let role = layer.role.as_str();
        let bb: Bbox = bbox_of(role).ok_or_else(|| {
            format!("layers: role '{role}' measured empty (zero-alpha above the coverage threshold)")
        })?;
        let (cx, cy) = bb.centre();
        let mut part = Part {
            id: role.to_string(),
            color: [1.0, 1.0, 1.0, 1.0],
            width: bb.width as f64,
            height: bb.height as f64,
            transform: Transform {
                x: mx(cx),
                y: my(cy),
                rotation: None,
                scale_x: None,
                scale_y: None,
                opacity: None,
            },
            order: i as i64,
            bindings: Vec::new(),
            texture: Some(PartTexture {
                index: 0,
                uv: band_uv(i, bb),
            }),
            deformer: None,
            mesh: Some(grid_mesh(3, 3, &band_uv(i, bb))),
            warps: Vec::new(),
            warp2d: None,
            warps2d: Vec::new(),
            clip: None,
            occlusion: None,
        };
        // Which deformer a role rides.
        let rides_face = matches!(
            role,
            "face"
                | "blush_L"
                | "blush_R"
                | "nose"
                | "mouth"
                | "mouth_inner"
                | "lip_lower"
                | "lip_upper"
                | "eye_L"
                | "eye_R"
                | "iris_L"
                | "iris_R"
                | "lash_L"
                | "lash_R"
                | "brow_L"
                | "brow_R"
        );
        if rides_face {
            part.deformer = Some("faceWarp".to_string());
        } else if matches!(role, "hair_front" | "hair_side_L" | "hair_side_R") {
            part.deformer = Some("headDeformer".to_string());
        }
        let vlen = part.mesh.as_ref().expect("mesh built").vertices.len();
        match role {
            "eye_L" | "eye_R" => {
                // Eyelid fold: at open = 0 every vertex collapses
                // onto the part's bottom edge.
                let open_param = if role == "eye_L" {
                    "ParamEyeLOpen"
                } else {
                    "ParamEyeROpen"
                };
                let verts = part.mesh.as_ref().expect("mesh built").vertices.clone();
                let mut closed = Vec::with_capacity(vlen);
                for v in verts.as_chunks::<2>().0 {
                    closed.push(0.0);
                    closed.push(-(v[1] + 0.5));
                }
                part.warps.push(Warp {
                    parameter: open_param.to_string(),
                    keyforms: vec![
                        Keyform {
                            value: 0.0,
                            offsets: closed,
                        },
                        Keyform {
                            value: 1.0,
                            offsets: zeros(vlen),
                        },
                    ],
                });
            }
            "iris_L" | "iris_R" => {
                let eye_role = if role == "iris_L" { "eye_L" } else { "eye_R" };
                let eye = bbox_of(eye_role).expect("eye measured");
                let room_x = ((eye.width as f64 - bb.width as f64) / 2.0).max(0.0);
                let room_y = ((eye.height as f64 - bb.height as f64) / 2.0).max(0.0);
                part.clip = Some(Clip {
                    masks: vec![eye_role.to_string()],
                });
                part.bindings.push(Binding {
                    parameter: "ParamEyeBallX".to_string(),
                    channel: Channel::TranslateX,
                    from: -room_x,
                    to: room_x,
                });
                part.bindings.push(Binding {
                    parameter: "ParamEyeBallY".to_string(),
                    channel: Channel::TranslateY,
                    from: room_y,
                    to: -room_y,
                });
            }
            "mouth" => {
                // Open: the lower half of the mesh stretches
                // down by the measured dark-run height, as a
                // fraction of the mouth box.
                let open_frac = report
                    .mouth
                    .as_ref()
                    .map(|m| {
                        if m.bbox.height > 0 {
                            m.dark_run_height as f64 / m.bbox.height as f64
                        } else {
                            0.0
                        }
                    })
                    .unwrap_or(0.0)
                    .clamp(0.1, 1.0);
                let verts = part.mesh.as_ref().expect("mesh built").vertices.clone();
                let mut open = Vec::with_capacity(vlen);
                for v in verts.as_chunks::<2>().0 {
                    open.push(0.0);
                    open.push(if v[1] < 0.0 { -open_frac * (-v[1]) * 2.0 } else { 0.0 });
                }
                part.warps.push(Warp {
                    parameter: "ParamMouthOpenY".to_string(),
                    keyforms: vec![
                        Keyform {
                            value: 0.0,
                            offsets: zeros(vlen),
                        },
                        Keyform {
                            value: 1.0,
                            offsets: open,
                        },
                    ],
                });
                // Form: the corners lift with a smile.
                let verts = part.mesh.as_ref().expect("mesh built").vertices.clone();
                let mut smile = Vec::with_capacity(vlen);
                for v in verts.as_chunks::<2>().0 {
                    smile.push(0.0);
                    smile.push(0.25 * v[0].abs() * (0.5 - v[1]));
                }
                part.warps.push(Warp {
                    parameter: "ParamMouthForm".to_string(),
                    keyforms: vec![
                        Keyform {
                            value: -1.0,
                            offsets: smile.iter().map(|o| -o).collect(),
                        },
                        Keyform {
                            value: 0.0,
                            offsets: zeros(vlen),
                        },
                        Keyform {
                            value: 1.0,
                            offsets: smile,
                        },
                    ],
                });
            }
            "lip_lower" | "lip_upper" | "mouth_inner" => {
                // The lip set folds open: lower lip + interior
                // drop, upper lip lifts a little.
                let verts = part.mesh.as_ref().expect("mesh built").vertices.clone();
                let dir = if role == "lip_upper" { 0.3 } else { -1.0 };
                let mut open = Vec::with_capacity(vlen);
                for v in verts.as_chunks::<2>().0 {
                    open.push(0.0);
                    open.push(dir * (0.5 - v[1].abs()) * 0.8);
                }
                part.warps.push(Warp {
                    parameter: "ParamMouthOpenY".to_string(),
                    keyforms: vec![
                        Keyform {
                            value: 0.0,
                            offsets: zeros(vlen),
                        },
                        Keyform {
                            value: 1.0,
                            offsets: open,
                        },
                    ],
                });
            }
            "brow_L" | "brow_R" => {
                let p = if role == "brow_L" {
                    "ParamBrowLY"
                } else {
                    "ParamBrowRY"
                };
                part.bindings.push(Binding {
                    parameter: p.to_string(),
                    channel: Channel::TranslateY,
                    from: -3.0,
                    to: 3.0,
                });
            }
            "blush_L" | "blush_R" => {
                part.bindings.push(Binding {
                    parameter: "ParamCheek".to_string(),
                    channel: Channel::Opacity,
                    from: 0.15,
                    to: 1.0,
                });
            }
            "body" => {
                part.bindings.push(Binding {
                    parameter: "ParamBreath".to_string(),
                    channel: Channel::TranslateY,
                    from: 0.0,
                    to: 2.0,
                });
                part.bindings.push(Binding {
                    parameter: "ParamBodyAngleZ".to_string(),
                    channel: Channel::Rotate,
                    from: -10.0,
                    to: 10.0,
                });
            }
            "arm_L" | "arm_R" => {
                let p = if role == "arm_L" { "ParamArmL" } else { "ParamArmR" };
                part.bindings.push(Binding {
                    parameter: p.to_string(),
                    channel: Channel::Rotate,
                    from: -30.0,
                    to: 30.0,
                });
            }
            "hair_front" => {
                part.bindings.push(Binding {
                    parameter: "ParamHairSwayX".to_string(),
                    channel: Channel::TranslateX,
                    from: -6.0,
                    to: 6.0,
                });
            }
            "hair_back" => {
                part.bindings.push(Binding {
                    parameter: "ParamHairBackSway".to_string(),
                    channel: Channel::TranslateX,
                    from: -6.0,
                    to: 6.0,
                });
            }
            _ => {}
        }
        parts.push(part);
    }

    // ---- hair physics: springs on the hair parts, driven by
    // the head turn (lag) — the upstream profile's shape.
    let mut physics = Vec::new();
    if has("hair_front") {
        physics.push(Physics {
            id: "hairFrontSway".to_string(),
            input: Some(PhysicsInput {
                parameter: "ParamAngleX".to_string(),
                weight: 1.0,
                mode: Some("lag".to_string()),
            }),
            inputs: None,
            output: PhysicsOutput {
                parameter: "ParamHairSwayX".to_string(),
                scale: 0.5,
            },
            mass: 1.0,
            stiffness: 8.0,
            damping: 1.2,
        });
    }
    if has("hair_back") {
        physics.push(Physics {
            id: "hairBackSway".to_string(),
            input: Some(PhysicsInput {
                parameter: "ParamAngleX".to_string(),
                weight: 1.0,
                mode: Some("lag".to_string()),
            }),
            inputs: None,
            output: PhysicsOutput {
                parameter: "ParamHairBackSway".to_string(),
                scale: 0.4,
            },
            mass: 1.4,
            stiffness: 5.0,
            damping: 1.0,
        });
    }

    let model = Model {
        format: FORMAT.to_string(),
        version: VERSION,
        name: name.to_string(),
        generator: Some(Generator {
            tool: format!("ardor-rig@{}", env!("CARGO_PKG_VERSION")),
            rigger: Some(format!("ardor-rig@{}", env!("CARGO_PKG_VERSION"))),
            plugin: None,
        }),
        canvas: Canvas {
            width: fw,
            height: fh,
        },
        parameters,
        textures: vec![Texture { source: atlas_uri }],
        parts,
        deformers,
        physics,
        physics_chains: Vec::new(),
        expressions,
        motions,
        loops,
    };
    let model = round_floats(model);
    crate::validate::validate(&model).map_err(|e| format!("auto-rig produced an invalid model: {e}"))?;
    Ok((model, report))
}

/// One expression's terms: (parameter, value, blend).
type ExprTerms = Vec<(&'static str, f64, Option<&'static str>)>;

/// One clip's curves: (parameter, keys).
type ClipSpec = Vec<(&'static str, Vec<[f64; 2]>)>;

/// A declared clip table: (group, description, duration, curves).
type ClipTable = Vec<(&'static str, &'static str, f64, ClipSpec)>;

/// Filter a (parameter, value, blend) term list to the declared
/// parameters.
fn terms(declared: &[&str], list: &[(&str, f64, Option<&str>)]) -> Vec<ExpressionParameter> {
    list.iter()
        .filter(|(p, _, _)| declared.contains(p))
        .map(|(p, v, b)| ExpressionParameter {
            parameter: p.to_string(),
            value: *v,
            blend: b.map(str::to_string),
        })
        .collect()
}

/// The declared expression set (upstream's fixed eleven for the
/// core roles; `squeeze` belongs to the eyeSets zoo, out of
/// scope), each keeping only its terms on declared parameters.
pub fn default_expressions(declared: &[&str]) -> Vec<Expression> {
    let both_open = |v: f64, blend: &'static str| -> ExprTerms {
        vec![
            ("ParamEyeLOpen", v, Some(blend)),
            ("ParamEyeROpen", v, Some(blend)),
        ]
    };
    let mouth_form = |v: f64| -> ExprTerms { vec![("ParamMouthForm", v, Some("add"))] };
    let table: Vec<(&str, &str, ExprTerms)> = vec![
        (
            "smile",
            "Smiling and pleased: warm, friendly, content. For greetings, thanks, agreement and gentle happiness.",
            [
                both_open(0.85, "multiply"),
                mouth_form(0.75),
                vec![("ParamCheek", 0.5, Some("add"))],
            ]
            .concat(),
        ),
        (
            "laugh",
            "Laughing, eyes shut and mouth open: delighted, amused. For jokes, playfulness and big joy.",
            [
                both_open(0.0, "multiply"),
                mouth_form(1.0),
                vec![
                    ("ParamMouthOpenY", 0.95, Some("overwrite")),
                    ("ParamCheek", 0.65, Some("add")),
                ],
            ]
            .concat(),
        ),
        (
            "wink",
            "Winking, one eye shut over a smile: playful, teasing, a shared secret. For a joke between friends, a hint or a cheeky line.",
            [
                vec![
                    ("ParamEyeLOpen", 0.0, Some("multiply")),
                    ("ParamAngleZ", 7.0, Some("add")),
                ],
                mouth_form(0.65),
                vec![("ParamCheek", 0.5, Some("add"))],
            ]
            .concat(),
        ),
        (
            "angry",
            "Angry or annoyed, glaring from under the brows. For irritation, frustration, indignation or scolding.",
            [
                both_open(0.88, "multiply"),
                mouth_form(-0.7),
                vec![
                    ("ParamBrowLY", -0.6, Some("add")),
                    ("ParamBrowRY", -0.6, Some("add")),
                    ("ParamAngleY", -9.0, Some("add")),
                ],
            ]
            .concat(),
        ),
        (
            "sad",
            "Sad or disappointed, downcast. For sorrow, regret, apology or sympathy.",
            [
                both_open(0.78, "multiply"),
                mouth_form(-0.8),
                vec![
                    ("ParamBrowLY", 0.35, Some("add")),
                    ("ParamBrowRY", 0.35, Some("add")),
                    ("ParamAngleY", -10.0, Some("add")),
                ],
            ]
            .concat(),
        ),
        (
            "surprised",
            "Surprised, mouth dropped open: startled, amazed. For shock, sudden news or disbelief.",
            [
                mouth_form(-0.3),
                vec![
                    ("ParamMouthOpenY", 0.85, Some("overwrite")),
                    ("ParamBrowLY", 1.0, Some("add")),
                    ("ParamBrowRY", 1.0, Some("add")),
                    ("ParamAngleY", 6.0, Some("add")),
                ],
            ]
            .concat(),
        ),
        (
            "shy",
            "Shy or embarrassed: bashful, flustered. For being praised, teased or caught off guard.",
            [
                both_open(0.8, "multiply"),
                mouth_form(0.45),
                vec![
                    ("ParamCheek", 1.0, Some("add")),
                    ("ParamEyeBallX", -0.55, Some("add")),
                    ("ParamEyeBallY", -0.5, Some("add")),
                ],
            ]
            .concat(),
        ),
        (
            "nervous",
            "Nervous or worried: uneasy, tense, unsure. For a risky choice, waiting on an outcome or a close call ahead.",
            [
                both_open(0.95, "multiply"),
                mouth_form(-0.6),
                vec![
                    ("ParamEyeBallX", 0.7, Some("add")),
                    ("ParamBrowLY", 0.4, Some("add")),
                    ("ParamBrowRY", 0.4, Some("add")),
                ],
            ]
            .concat(),
        ),
        (
            "relieved",
            "Relieved or relaxed, the tension let go: eyes gently shut over a small smile. For a narrow escape, a risk that paid off, good news after worry or a calm moment.",
            [
                both_open(0.0, "multiply"),
                mouth_form(0.55),
                vec![
                    ("ParamCheek", 0.3, Some("add")),
                    ("ParamAngleY", -5.0, Some("add")),
                ],
            ]
            .concat(),
        ),
        (
            "smug",
            "Smug, half-lidded with a knowing smile and the chin up: proud, teasing, told you so. For boasting, a win or friendly provocation.",
            [
                both_open(0.65, "multiply"),
                mouth_form(0.4),
                vec![
                    ("ParamBrowLY", 0.7, Some("add")),
                    ("ParamBrowRY", -0.3, Some("add")),
                    ("ParamAngleY", 7.0, Some("add")),
                ],
            ]
            .concat(),
        ),
        (
            "unimpressed",
            "Unimpressed, a flat half-lidded stare: deadpan, bored, doubtful, sleepy. For a bad joke, a dull topic, mild disgust or being tired.",
            [
                both_open(0.5, "multiply"),
                mouth_form(-0.5),
                vec![
                    ("ParamBrowLY", -0.4, Some("add")),
                    ("ParamBrowRY", -0.4, Some("add")),
                ],
            ]
            .concat(),
        ),
    ];
    table
        .into_iter()
        .filter_map(|(id, description, list)| {
            let parameters = terms(declared, &list);
            if parameters.is_empty() {
                None
            } else {
                Some(Expression {
                    id: id.to_string(),
                    description: description.to_string(),
                    fade_in: None,
                    fade_out: None,
                    parameters,
                })
            }
        })
        .collect()
}

fn clip(
    description: &str,
    duration: f64,
    curves: ClipSpec,
    declared: &[&str],
) -> Option<MotionClip> {
    let curves: Vec<Curve> = curves
        .into_iter()
        .filter(|(p, _)| declared.contains(p))
        .map(|(p, keys)| Curve {
            parameter: p.to_string(),
            keys,
            interpolation: None,
        })
        .collect();
    if curves.is_empty() {
        None
    } else {
        Some(MotionClip {
            description: description.to_string(),
            duration,
            fade_in: None,
            fade_out: None,
            curves,
        })
    }
}

/// The declared motion set (upstream's fixed ten), curves
/// filtered to declared parameters.
pub fn default_motions(declared: &[&str]) -> BTreeMap<String, Vec<MotionClip>> {
    let table: ClipTable = vec![
        (
            "Nod",
            "Nods yes: agreement, acknowledgement, understanding.",
            1.1,
            vec![
                ("ParamAngleY", vec![[0.0, 0.0], [0.3, -12.0], [0.55, -10.0], [1.1, 0.0]]),
                ("ParamBodyAngleY", vec![[0.0, 0.0], [0.4, -3.0], [1.1, 0.0]]),
            ],
        ),
        (
            "Shake",
            "Shakes the head no: disagreement, refusal, disbelief.",
            1.2,
            vec![(
                "ParamAngleX",
                vec![[0.0, 0.0], [0.25, 14.0], [0.55, -14.0], [0.85, 10.0], [1.2, 0.0]],
            )],
        ),
        (
            "Tilt",
            "Tilts the head to one side and back: curiosity, puzzlement, a question.",
            1.7,
            vec![
                ("ParamAngleZ", vec![[0.0, 0.0], [0.44, 20.0], [1.2, 17.5], [1.7, 0.0]]),
                ("ParamAngleX", vec![[0.0, 0.0], [0.46, 6.0], [1.7, 0.0]]),
            ],
        ),
        (
            "Flinch",
            "Flinches back in a short start, blinking: a sudden scare, a jolt, something going wrong at once.",
            0.95,
            vec![
                ("ParamAngleY", vec![[0.0, 0.0], [0.12, 13.0], [0.5, 8.0], [0.95, 0.0]]),
                ("ParamEyeLOpen", vec![[0.0, 1.0], [0.05, 0.0], [0.28, 1.0], [0.95, 1.0]]),
                ("ParamEyeROpen", vec![[0.0, 1.0], [0.05, 0.0], [0.28, 1.0], [0.95, 1.0]]),
                ("ParamMouthForm", vec![[0.0, 0.0], [0.12, -0.7], [0.95, 0.0]]),
            ],
        ),
        (
            "Bounce",
            "Bounces twice with excitement: cheering, celebrating, a win or big joy.",
            1.25,
            vec![(
                "ParamBodyAngleY",
                vec![[0.0, 0.0], [0.12, -9.0], [0.28, 7.0], [0.44, -9.0], [0.6, 7.0], [1.25, 0.0]],
            )],
        ),
        (
            "Droop",
            "Breathes in, then droops the head and slumps, and slowly recovers: defeat, disappointment, a deflated sigh.",
            2.8,
            vec![
                ("ParamAngleY", vec![[0.0, 0.0], [0.95, -23.0], [1.9, -21.0], [2.8, 0.0]]),
                ("ParamEyeLOpen", vec![[0.0, 1.0], [0.95, 0.5], [2.4, 1.0], [2.8, 1.0]]),
                ("ParamEyeROpen", vec![[0.0, 1.0], [0.95, 0.5], [2.4, 1.0], [2.8, 1.0]]),
                ("ParamMouthForm", vec![[0.0, 0.0], [1.0, -0.9], [2.8, 0.0]]),
            ],
        ),
        (
            "Wink",
            "Winks once and smiles: playful, a shared secret, just kidding.",
            1.2,
            vec![
                ("ParamEyeLOpen", vec![[0.0, 1.0], [0.3, 0.0], [0.7, 0.0], [1.2, 1.0]]),
                ("ParamMouthForm", vec![[0.0, 0.0], [0.4, 0.65], [1.2, 0.0]]),
            ],
        ),
        (
            "Giggle",
            "Giggles with the eyes shut and the shoulders shaking: amused, tickled, holding in a laugh.",
            1.5,
            vec![
                ("ParamEyeLOpen", vec![[0.0, 1.0], [0.2, 0.0], [1.3, 0.0], [1.5, 1.0]]),
                ("ParamEyeROpen", vec![[0.0, 1.0], [0.2, 0.0], [1.3, 0.0], [1.5, 1.0]]),
                ("ParamBodyAngleY", vec![[0.0, 0.0], [0.3, -3.0], [0.6, 2.0], [0.9, -3.0], [1.5, 0.0]]),
                ("ParamMouthOpenY", vec![[0.0, 0.0], [0.3, 0.6], [1.2, 0.6], [1.5, 0.0]]),
            ],
        ),
        (
            "Bow",
            "Bows with the eyes closed: a formal greeting, thanks, an apology, goodbye.",
            2.4,
            vec![
                ("ParamAngleY", vec![[0.0, 0.0], [0.7, -28.0], [1.35, -28.0], [2.4, 0.0]]),
                ("ParamBodyAngleY", vec![[0.0, 0.0], [0.8, -10.0], [1.4, -10.0], [2.4, 0.0]]),
                ("ParamEyeLOpen", vec![[0.0, 1.0], [0.6, 0.0], [1.85, 1.0], [2.4, 1.0]]),
                ("ParamEyeROpen", vec![[0.0, 1.0], [0.6, 0.0], [1.85, 1.0], [2.4, 1.0]]),
            ],
        ),
        (
            "TurnAway",
            "Turns the face away with a huff, eyes shut and pouting, then peeks back: sulking, offended, embarrassed, not wanting to look.",
            2.4,
            vec![
                ("ParamAngleX", vec![[0.0, 0.0], [0.4, 26.0], [1.6, 26.0], [2.4, 0.0]]),
                ("ParamEyeLOpen", vec![[0.0, 1.0], [0.24, 0.0], [1.4, 0.85], [2.4, 1.0]]),
                ("ParamEyeROpen", vec![[0.0, 1.0], [0.24, 0.0], [1.4, 0.85], [2.4, 1.0]]),
                ("ParamMouthForm", vec![[0.0, 0.0], [0.4, -0.55], [2.4, 0.0]]),
            ],
        ),
    ];
    let mut out = BTreeMap::new();
    for (name, description, duration, curves) in table {
        if let Some(c) = clip(description, duration, curves, declared) {
            out.insert(name.to_string(), vec![c]);
        }
    }
    out
}

/// The declared loop set (upstream's fixed three). Loops never
/// animate blink, breath or ambient sway.
pub fn default_loops(declared: &[&str]) -> BTreeMap<String, Vec<MotionClip>> {
    let table: ClipTable = vec![
        (
            "Listening",
            "Listening with the head tilted a little, nodding along now and then: attentive, taking it in. For while the user is speaking or typing.",
            6.0,
            vec![
                ("ParamAngleZ", vec![[0.0, 4.0], [3.0, 4.0], [6.0, 4.0]]),
                ("ParamAngleY", vec![[0.0, 0.0], [1.5, -5.0], [2.0, 0.0], [4.5, -5.0], [5.0, 0.0], [6.0, 0.0]]),
            ],
        ),
        (
            "Thinking",
            "Thinking it over, looking up and aside with the head tilted: pondering, recalling, working something out. For the wait before a reply.",
            9.0,
            vec![
                ("ParamAngleZ", vec![[0.0, -6.0], [4.5, -6.0], [9.0, -6.0]]),
                ("ParamEyeBallX", vec![[0.0, 0.6], [4.0, 0.6], [5.0, -0.4], [9.0, -0.4]]),
                ("ParamEyeBallY", vec![[0.0, 0.5], [9.0, 0.5]]),
            ],
        ),
        (
            "Swaying",
            "Swaying side to side to a beat: singing along, humming, enjoying music. For a song, a cheerful break or waiting in a good mood.",
            4.8,
            vec![
                ("ParamAngleZ", vec![[0.0, -8.0], [1.2, 8.0], [2.4, -8.0], [3.6, 8.0], [4.8, -8.0]]),
                ("ParamBodyAngleZ", vec![[0.0, -3.0], [1.2, 3.0], [2.4, -3.0], [3.6, 3.0], [4.8, -3.0]]),
            ],
        ),
    ];
    let mut out = BTreeMap::new();
    for (name, description, duration, curves) in table {
        if let Some(c) = clip(description, duration, curves, declared) {
            out.insert(name.to_string(), vec![c]);
        }
    }
    out
}

/// Round every float in the model to 6 decimal places, via a
/// JSON walk: authored values are decimal quantities, and the
/// rounding makes write -> read -> write byte-identical (a raw
/// f64 like 9.924999999999999 re-prints after a parse as 9.925;
/// its 6dp rounding is the same f64 on both sides).
fn round_floats(model: Model) -> Model {
    fn walk(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Number(n) => {
                if !n.is_i64() && !n.is_u64()
                    && let Some(f) = n.as_f64() {
                        let r = (f * 1e6).round() / 1e6;
                        *n = serde_json::Number::from_f64(r).unwrap_or_else(|| n.clone());
                    }
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(walk),
            serde_json::Value::Object(map) => map.values_mut().for_each(walk),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(&model).expect("model serialises");
    walk(&mut value);
    serde_json::from_value(value).expect("rounded model deserialises")
}
