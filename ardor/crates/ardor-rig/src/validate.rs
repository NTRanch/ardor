//! The fail-fast validator (ITEM7-SPEC §1, §4): ONE
//! path-qualified error at a time, in the upstream validator's
//! spirit — e.g. `parts[3].mesh.indices[12] 7 is out of range`.
//! Every invariant the spec names is enforced here; the rigger
//! and the render both refuse through this gate.

use std::collections::BTreeSet;

use crate::model::*;

type V = Result<(), String>;

fn fail(message: impl Into<String>) -> String {
    message.into()
}

fn finite(v: f64, path: &str) -> V {
    if v.is_finite() {
        Ok(())
    } else {
        Err(fail(format!("{path} must be a finite number")))
    }
}

fn num_in(v: f64, lo: f64, hi: f64, path: &str) -> V {
    finite(v, path)?;
    if v < lo || v > hi {
        return Err(fail(format!("{path} {v} is outside {lo}..={hi}")));
    }
    Ok(())
}

fn non_blank(s: &str, path: &str) -> V {
    if s.chars().any(|c| !c.is_whitespace()) {
        Ok(())
    } else {
        Err(fail(format!("{path} must not be blank")))
    }
}

/// Validate a whole model. The first violation found is the
/// refusal; there is no error list.
pub fn validate(model: &Model) -> V {
    if model.format != FORMAT {
        return Err(fail(format!(
            "format must be \"{FORMAT}\", got \"{}\"",
            model.format
        )));
    }
    if model.version != VERSION {
        return Err(fail(format!(
            "version must be {VERSION}, got {}",
            model.version
        )));
    }
    non_blank(&model.name, "name")?;
    if let Some(g) = &model.generator {
        check_label(&g.tool, "generator.tool")?;
        if let Some(r) = &g.rigger {
            check_label(r, "generator.rigger")?;
        }
        if let Some(p) = &g.plugin {
            check_label(p, "generator.plugin")?;
        }
    }
    finite(model.canvas.width, "canvas.width")?;
    finite(model.canvas.height, "canvas.height")?;
    if model.canvas.width <= 0.0 {
        return Err(fail("canvas.width must be > 0"));
    }
    if model.canvas.height <= 0.0 {
        return Err(fail("canvas.height must be > 0"));
    }

    // Parameters: unique ids, min < max, default finite (an
    // out-of-range default is clamped by the runtime store,
    // per the physics contract's "engine-effective default").
    let mut param_ids: BTreeSet<&str> = BTreeSet::new();
    for (i, p) in model.parameters.iter().enumerate() {
        let path = format!("parameters[{i}]");
        non_blank(&p.id, &format!("{path}.id"))?;
        if !param_ids.insert(p.id.as_str()) {
            return Err(fail(format!("{path}.id '{}' is declared twice", p.id)));
        }
        finite(p.min, &format!("{path}.min"))?;
        finite(p.max, &format!("{path}.max"))?;
        finite(p.default, &format!("{path}.default"))?;
        if p.min >= p.max {
            return Err(fail(format!(
                "{path} min {} must be < max {}",
                p.min, p.max
            )));
        }
    }
    let declared = |id: &str| param_ids.contains(id);

    // Textures: data:image/ URIs only.
    for (i, t) in model.textures.iter().enumerate() {
        if !t.source.starts_with("data:image/") {
            return Err(fail(format!(
                "textures[{i}].source must be a data:image/ URI (v1 accepts embedded atlas pages only)"
            )));
        }
    }

    // Deformers first: parts and chains reference them.
    let mut deformer_ids: BTreeSet<&str> = BTreeSet::new();
    for (i, d) in model.deformers.iter().enumerate() {
        let path = format!("deformers[{i}]");
        non_blank(&d.id, &format!("{path}.id"))?;
        if !deformer_ids.insert(d.id.as_str()) {
            return Err(fail(format!("{path}.id '{}' is declared twice", d.id)));
        }
        match d.kind.as_deref() {
            None | Some("matrix") => {
                if d.grid.is_some() || !d.warps.is_empty() || d.warp2d.is_some() {
                    return Err(fail(format!(
                        "{path} is a matrix deformer but carries warp fields"
                    )));
                }
                if d.pivot.is_none() {
                    return Err(fail(format!("{path}.pivot is required on a matrix deformer")));
                }
                let pivot = d.pivot.unwrap();
                finite(pivot.x, &format!("{path}.pivot.x"))?;
                finite(pivot.y, &format!("{path}.pivot.y"))?;
                if let Some(t) = &d.transform {
                    check_transform(t, &format!("{path}.transform"), false)?;
                }
                for (j, b) in d.bindings.iter().enumerate() {
                    check_binding(&b.parameter, b.from, b.to, &format!("{path}.bindings[{j}]"), &declared)?;
                }
            }
            Some("warp") => {
                if d.pivot.is_some() || d.transform.is_some() || !d.bindings.is_empty() {
                    return Err(fail(format!(
                        "{path} is a warp deformer but carries matrix fields (pivot/transform/bindings)"
                    )));
                }
                let Some(grid) = &d.grid else {
                    return Err(fail(format!("{path}.grid is required on a warp deformer")));
                };
                check_grid(grid, &format!("{path}.grid"))?;
                if !d.warps.is_empty() && d.warp2d.is_some() {
                    return Err(fail(format!(
                        "{path} carries both warps and warp2d (a warp deformer carries one or the other)"
                    )));
                }
                let mut seen: BTreeSet<&str> = BTreeSet::new();
                for (j, w) in d.warps.iter().enumerate() {
                    if !seen.insert(w.parameter.as_str()) {
                        return Err(fail(format!(
                            "{path}.warps[{j}] repeats parameter '{}' inside one deformer",
                            w.parameter
                        )));
                    }
                    check_warp(w, grid.points.len(), model, &format!("{path}.warps[{j}]"))?;
                }
                if let Some(w) = &d.warp2d {
                    check_warp2d(w, grid.points.len(), model, &format!("{path}.warp2d"))?;
                }
            }
            Some(other) => {
                return Err(fail(format!(
                    "{path}.kind '{other}' is not \"matrix\" or \"warp\""
                )));
            }
        }
    }
    // Deformer hierarchy: parents exist; a warp's parent is a
    // matrix deformer or absent — never another warp; a matrix
    // deformer under a warp has its pivot inside the rest grid;
    // no cycles.
    for (i, d) in model.deformers.iter().enumerate() {
        let path = format!("deformers[{i}]");
        if let Some(parent_id) = &d.parent {
            let Some(parent) = model.deformer(parent_id) else {
                return Err(fail(format!(
                    "{path}.parent '{parent_id}' is not a declared deformer"
                )));
            };
            if d.is_warp() && parent.is_warp() {
                return Err(fail(format!(
                    "{path}.parent '{parent_id}' is a warp deformer (warp-under-warp is refused)"
                )));
            }
            if !d.is_warp() && parent.is_warp() {
                let grid = parent.grid.as_ref().expect("warp parent has a grid");
                let pivot = d.pivot.expect("matrix deformer has a pivot");
                if !grid_contains(grid, pivot.x, pivot.y) {
                    return Err(fail(format!(
                        "{path}.pivot ({}, {}) lies outside parent '{parent_id}'s rest grid",
                        pivot.x, pivot.y
                    )));
                }
            }
        }
    }
    for (i, d) in model.deformers.iter().enumerate() {
        let path = format!("deformers[{i}]");
        let mut cursor = d;
        for _ in 0..model.deformers.len() {
            match &cursor.parent {
                None => break,
                Some(p) => {
                    cursor = model.deformer(p).expect("parent checked above");
                    if cursor.id == d.id {
                        return Err(fail(format!(
                            "{path} is its own ancestor (deformer hierarchy cycle)"
                        )));
                    }
                }
            }
        }
    }

    // Parts.
    let mut part_ids: BTreeSet<&str> = BTreeSet::new();
    for (i, p) in model.parts.iter().enumerate() {
        let path = format!("parts[{i}]");
        non_blank(&p.id, &format!("{path}.id"))?;
        if !part_ids.insert(p.id.as_str()) {
            return Err(fail(format!("{path}.id '{}' is declared twice", p.id)));
        }
        if deformer_ids.contains(p.id.as_str()) {
            return Err(fail(format!(
                "{path}.id '{}' collides with a deformer id (shared namespace)",
                p.id
            )));
        }
        for (c, v) in p.color.iter().enumerate() {
            num_in(*v, 0.0, 1.0, &format!("{path}.color[{c}]"))?;
        }
        finite(p.width, &format!("{path}.width"))?;
        finite(p.height, &format!("{path}.height"))?;
        if p.width <= 0.0 {
            return Err(fail(format!("{path}.width must be > 0")));
        }
        if p.height <= 0.0 {
            return Err(fail(format!("{path}.height must be > 0")));
        }
        check_transform(&p.transform, &format!("{path}.transform"), true)?;
        for (j, b) in p.bindings.iter().enumerate() {
            check_binding(&b.parameter, b.from, b.to, &format!("{path}.bindings[{j}]"), &declared)?;
        }
        if let Some(t) = &p.texture {
            if t.index >= model.textures.len() {
                return Err(fail(format!(
                    "{path}.texture.index {} is out of range ({} textures)",
                    t.index,
                    model.textures.len()
                )));
            }
            num_in(t.uv.x, 0.0, 1.0, &format!("{path}.texture.uv.x"))?;
            num_in(t.uv.y, 0.0, 1.0, &format!("{path}.texture.uv.y"))?;
            num_in(t.uv.width, 0.0, 1.0, &format!("{path}.texture.uv.width"))?;
            num_in(t.uv.height, 0.0, 1.0, &format!("{path}.texture.uv.height"))?;
            if t.uv.width <= 0.0 || t.uv.height <= 0.0 {
                return Err(fail(format!("{path}.texture.uv width/height must be > 0")));
            }
            if t.uv.x + t.uv.width > 1.0 + 1e-9 || t.uv.y + t.uv.height > 1.0 + 1e-9 {
                return Err(fail(format!("{path}.texture.uv extends past the atlas page")));
            }
        }
        if let Some(did) = &p.deformer {
            let Some(d) = model.deformer(did) else {
                return Err(fail(format!(
                    "{path}.deformer '{did}' is not a declared deformer"
                )));
            };
            if d.is_warp() && p.mesh.is_none() {
                return Err(fail(format!(
                    "{path} hangs from warp deformer '{did}' but carries no mesh"
                )));
            }
        }
        if let Some(mesh) = &p.mesh {
            check_mesh(mesh, &format!("{path}.mesh"))?;
        }
        let vlen = p.mesh.as_ref().map(|m| m.vertices.len());
        for (j, w) in p.warps.iter().enumerate() {
            let Some(vlen) = vlen else {
                return Err(fail(format!(
                    "{path}.warps[{j}] requires a mesh on the part"
                )));
            };
            check_warp(w, vlen, model, &format!("{path}.warps[{j}]"))?;
        }
        for (j, w) in p.warps2d_all().iter().enumerate() {
            let Some(vlen) = vlen else {
                return Err(fail(format!(
                    "{path} 2D warp #{j} requires a mesh on the part"
                )));
            };
            check_warp2d(w, vlen, model, &format!("{path}.warp2d"))?;
        }
        // Clipping: masks reference mesh parts that are not
        // themselves clipped.
        if let Some(clip) = &p.clip {
            if clip.masks.is_empty() {
                return Err(fail(format!("{path}.clip.masks must not be empty")));
            }
            for (j, mask) in clip.masks.iter().enumerate() {
                let mpath = format!("{path}.clip.masks[{j}]");
                if mask == &p.id {
                    return Err(fail(format!("{mpath} references the part itself")));
                }
                let Some(mp) = model.part(mask) else {
                    return Err(fail(format!(
                        "{mpath} '{mask}' is not a declared part"
                    )));
                };
                if mp.mesh.is_none() {
                    return Err(fail(format!(
                        "{mpath} '{mask}' carries no mesh (a clip mask must be a mesh part)"
                    )));
                }
                if mp.clip.is_some() {
                    return Err(fail(format!(
                        "{mpath} '{mask}' is itself clipped (masks are flat, no nesting)"
                    )));
                }
                if mp.occlusion.is_some() {
                    return Err(fail(format!(
                        "{mpath} '{mask}' is occluded (a clip mask is never occluded)"
                    )));
                }
            }
        }
        // Occlusion.
        if let Some(occ) = &p.occlusion {
            if p.clip.is_some() {
                return Err(fail(format!(
                    "{path} is both clipped and occluded (a part is one or the other)"
                )));
            }
            let opath = format!("{path}.occlusion");
            if occ.by.is_empty() {
                return Err(fail(format!("{opath}.by must not be empty")));
            }
            for (j, by) in occ.by.iter().enumerate() {
                let bpath = format!("{opath}.by[{j}]");
                if by == &p.id {
                    return Err(fail(format!("{bpath} references the part itself")));
                }
                let Some(bp) = model.part(by) else {
                    return Err(fail(format!("{bpath} '{by}' is not a declared part")));
                };
                if bp.mesh.is_none() {
                    return Err(fail(format!(
                        "{bpath} '{by}' carries no mesh (an occluder must be a mesh part)"
                    )));
                }
                if bp.clip.is_some() || bp.occlusion.is_some() {
                    return Err(fail(format!(
                        "{bpath} '{by}' is clipped or occluded (an occluder is neither)"
                    )));
                }
            }
            let Some(param) = model.parameter(&occ.parameter) else {
                return Err(fail(format!(
                    "{opath}.parameter '{}' is not a declared parameter",
                    occ.parameter
                )));
            };
            if model.physics_outputs().contains(&occ.parameter.as_str()) {
                return Err(fail(format!(
                    "{opath}.parameter '{}' is a physics output (an occlusion may not key on one)",
                    occ.parameter
                )));
            }
            if occ.stops.is_empty() {
                return Err(fail(format!("{opath}.stops must not be empty")));
            }
            let mut prev: Option<f64> = None;
            for (j, stop) in occ.stops.iter().enumerate() {
                let spath = format!("{opath}.stops[{j}]");
                if stop.value < param.min || stop.value > param.max {
                    return Err(fail(format!(
                        "{spath}.value {} is outside the parameter's range [{}, {}]",
                        stop.value, param.min, param.max
                    )));
                }
                if let Some(prev) = prev
                    && stop.value <= prev {
                        return Err(fail(format!(
                            "{spath}.value {} is not strictly ascending",
                            stop.value
                        )));
                    }
                prev = Some(stop.value);
                num_in(stop.amount, 0.0, 1.0, &format!("{spath}.amount"))?;
            }
        }
    }

    // Physics.
    let mut physics_ids: BTreeSet<&str> = BTreeSet::new();
    for (i, r) in model.physics.iter().enumerate() {
        let path = format!("physics[{i}]");
        non_blank(&r.id, &format!("{path}.id"))?;
        if !physics_ids.insert(r.id.as_str()) {
            return Err(fail(format!("{path}.id '{}' is declared twice", r.id)));
        }
        match (&r.input, &r.inputs) {
            (Some(_), Some(_)) => {
                return Err(fail(format!(
                    "{path} carries both input and inputs (exactly one)"
                )));
            }
            (None, None) => {
                return Err(fail(format!(
                    "{path} carries neither input nor inputs (exactly one)"
                )));
            }
            (_, Some(list)) if list.is_empty() => {
                return Err(fail(format!("{path}.inputs must not be empty")));
            }
            _ => {}
        }
        if !declared(&r.output.parameter) {
            return Err(fail(format!(
                "{path}.output.parameter '{}' is not a declared parameter",
                r.output.parameter
            )));
        }
        finite(r.output.scale, &format!("{path}.output.scale"))?;
        let mut input_params: BTreeSet<&str> = BTreeSet::new();
        for (j, input) in r.inputs_all().iter().enumerate() {
            let ipath = format!("{path}.inputs[{j}]");
            if !declared(&input.parameter) {
                return Err(fail(format!(
                    "{ipath}.parameter '{}' is not a declared parameter",
                    input.parameter
                )));
            }
            if input.parameter == r.output.parameter {
                return Err(fail(format!(
                    "{ipath}.parameter '{}' equals the output parameter (a physics input may not drive itself)",
                    input.parameter
                )));
            }
            if !input_params.insert(input.parameter.as_str()) {
                return Err(fail(format!(
                    "{ipath}.parameter '{}' appears twice in one rig",
                    input.parameter
                )));
            }
            finite(input.weight, &format!("{ipath}.weight"))?;
            if let Some(mode) = &input.mode
                && mode != "follow" && mode != "lag" {
                    return Err(fail(format!(
                        "{ipath}.mode '{mode}' is not \"follow\" or \"lag\""
                    )));
                }
        }
        finite(r.mass, &format!("{path}.mass"))?;
        finite(r.stiffness, &format!("{path}.stiffness"))?;
        finite(r.damping, &format!("{path}.damping"))?;
        if r.mass <= 0.0 {
            return Err(fail(format!("{path}.mass must be > 0")));
        }
        if r.stiffness <= 0.0 {
            return Err(fail(format!("{path}.stiffness must be > 0")));
        }
        if r.damping < 0.0 {
            return Err(fail(format!("{path}.damping must be >= 0")));
        }
    }
    for (i, c) in model.physics_chains.iter().enumerate() {
        let path = format!("physicsChains[{i}]");
        non_blank(&c.id, &format!("{path}.id"))?;
        if !physics_ids.insert(c.id.as_str()) {
            return Err(fail(format!("{path}.id '{}' is declared twice", c.id)));
        }
        let Some(anchor) = model.deformer(&c.anchor_deformer) else {
            return Err(fail(format!(
                "{path}.anchorDeformer '{}' is not a declared deformer",
                c.anchor_deformer
            )));
        };
        if anchor.is_warp() {
            return Err(fail(format!(
                "{path}.anchorDeformer '{}' is a warp deformer (a chain anchors on a matrix deformer)",
                c.anchor_deformer
            )));
        }
        finite(c.gravity.angle, &format!("{path}.gravity.angle"))?;
        finite(c.gravity.strength, &format!("{path}.gravity.strength"))?;
        if c.gravity.strength < 0.0 {
            return Err(fail(format!("{path}.gravity.strength must be >= 0")));
        }
        if c.segments.is_empty() {
            return Err(fail(format!("{path}.segments must not be empty")));
        }
        for (j, s) in c.segments.iter().enumerate() {
            let spath = format!("{path}.segments[{j}]");
            if !declared(&s.output.parameter) {
                return Err(fail(format!(
                    "{spath}.output.parameter '{}' is not a declared parameter",
                    s.output.parameter
                )));
            }
            finite(s.output.scale, &format!("{spath}.output.scale"))?;
            if let Some(a) = s.rest_angle {
                finite(a, &format!("{spath}.restAngle"))?;
            }
            finite(s.mass, &format!("{spath}.mass"))?;
            finite(s.stiffness, &format!("{spath}.stiffness"))?;
            finite(s.damping, &format!("{spath}.damping"))?;
            if s.mass <= 0.0 {
                return Err(fail(format!("{spath}.mass must be > 0")));
            }
            if s.stiffness < 0.0 {
                return Err(fail(format!("{spath}.stiffness must be >= 0")));
            }
            if s.damping < 0.0 {
                return Err(fail(format!("{spath}.damping must be >= 0")));
            }
        }
    }

    // Expressions.
    let mut expression_ids: BTreeSet<&str> = BTreeSet::new();
    for (i, e) in model.expressions.iter().enumerate() {
        let path = format!("expressions[{i}]");
        non_blank(&e.id, &format!("{path}.id"))?;
        if !expression_ids.insert(e.id.as_str()) {
            return Err(fail(format!(
                "{path}.id '{}' is declared twice",
                e.id
            )));
        }
        non_blank(&e.description, &format!("{path}.description"))?;
        for (label, fade) in [("fadeIn", e.fade_in), ("fadeOut", e.fade_out)] {
            if let Some(f) = fade {
                finite(f, &format!("{path}.{label}"))?;
                if f < 0.0 {
                    return Err(fail(format!("{path}.{label} must be >= 0")));
                }
            }
        }
        if e.parameters.is_empty() {
            return Err(fail(format!("{path}.parameters must not be empty")));
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for (j, term) in e.parameters.iter().enumerate() {
            let tpath = format!("{path}.parameters[{j}]");
            if !declared(&term.parameter) {
                return Err(fail(format!(
                    "{tpath}.parameter '{}' is not a declared parameter",
                    term.parameter
                )));
            }
            if !seen.insert(term.parameter.as_str()) {
                return Err(fail(format!(
                    "{tpath}.parameter '{}' appears twice in one expression",
                    term.parameter
                )));
            }
            finite(term.value, &format!("{tpath}.value"))?;
            if let Some(blend) = &term.blend
                && !["add", "multiply", "overwrite"].contains(&blend.as_str()) {
                    return Err(fail(format!(
                        "{tpath}.blend '{blend}' is not add|multiply|overwrite"
                    )));
                }
        }
    }

    // Motions and loops.
    check_clips(&model.motions, model, false)?;
    check_clips(&model.loops, model, true)?;
    Ok(())
}

fn check_label(label: &str, path: &str) -> V {
    non_blank(label, path)?;
    if label.chars().count() > GENERATOR_LABEL_MAX {
        return Err(fail(format!(
            "{path} exceeds {GENERATOR_LABEL_MAX} characters"
        )));
    }
    if label.chars().any(|c| c.is_control()) {
        return Err(fail(format!("{path} contains a control character")));
    }
    Ok(())
}

fn check_transform(t: &Transform, path: &str, allow_opacity: bool) -> V {
    finite(t.x, &format!("{path}.x"))?;
    finite(t.y, &format!("{path}.y"))?;
    if let Some(r) = t.rotation {
        finite(r, &format!("{path}.rotation"))?;
    }
    if let Some(s) = t.scale_x {
        finite(s, &format!("{path}.scaleX"))?;
    }
    if let Some(s) = t.scale_y {
        finite(s, &format!("{path}.scaleY"))?;
    }
    if let Some(o) = t.opacity {
        if !allow_opacity {
            return Err(fail(format!(
                "{path}.opacity is not representable on a deformer (matrix channels only)"
            )));
        }
        num_in(o, 0.0, 1.0, &format!("{path}.opacity"))?;
    }
    Ok(())
}

fn check_binding(
    parameter: &str,
    from: f64,
    to: f64,
    path: &str,
    declared: &dyn Fn(&str) -> bool,
) -> V {
    if !declared(parameter) {
        return Err(fail(format!(
            "{path}.parameter '{parameter}' is not a declared parameter"
        )));
    }
    finite(from, &format!("{path}.from"))?;
    finite(to, &format!("{path}.to"))?;
    Ok(())
}

fn check_mesh(mesh: &Mesh, path: &str) -> V {
    if mesh.vertices.is_empty() || !mesh.vertices.len().is_multiple_of(2) {
        return Err(fail(format!(
            "{path}.vertices must be a non-empty flat [x, y, ...] array"
        )));
    }
    if mesh.vertices.len() / 2 > 65536 {
        return Err(fail(format!("{path}.vertices exceeds the 65536-vertex limit")));
    }
    if mesh.uvs.len() != mesh.vertices.len() {
        return Err(fail(format!(
            "{path}.uvs length must equal vertices length"
        )));
    }
    for (i, v) in mesh.vertices.iter().enumerate() {
        finite(*v, &format!("{path}.vertices[{i}]"))?;
    }
    for (i, v) in mesh.uvs.iter().enumerate() {
        num_in(*v, 0.0, 1.0, &format!("{path}.uvs[{i}]"))?;
    }
    if mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3) {
        return Err(fail(format!(
            "{path}.indices must be a non-empty triangle list (length a multiple of 3)"
        )));
    }
    let count = (mesh.vertices.len() / 2) as u32;
    for (i, v) in mesh.indices.iter().enumerate() {
        if *v >= count {
            return Err(fail(format!(
                "{path}.indices[{i}] {v} is out of range (vertex count {count})"
            )));
        }
    }
    Ok(())
}

fn check_warp(warp: &Warp, target_len: usize, model: &Model, path: &str) -> V {
    let Some(param) = model.parameter(&warp.parameter) else {
        return Err(fail(format!(
            "{path}.parameter '{}' is not a declared parameter",
            warp.parameter
        )));
    };
    if warp.keyforms.is_empty() {
        return Err(fail(format!("{path}.keyforms must be a non-empty array")));
    }
    let mut prev: Option<f64> = None;
    for (k, kf) in warp.keyforms.iter().enumerate() {
        let kpath = format!("{path}.keyforms[{k}]");
        if kf.value < param.min || kf.value > param.max {
            return Err(fail(format!(
                "{kpath}.value {} is outside the parameter's range [{}, {}]",
                kf.value, param.min, param.max
            )));
        }
        if let Some(prev) = prev
            && kf.value <= prev {
                return Err(fail(format!(
                    "{kpath}.value {} is not strictly ascending",
                    kf.value
                )));
            }
        prev = Some(kf.value);
        if kf.offsets.len() != target_len {
            return Err(fail(format!(
                "{kpath}.offsets length {} must equal the target length {target_len}",
                kf.offsets.len()
            )));
        }
        for (i, v) in kf.offsets.iter().enumerate() {
            finite(*v, &format!("{kpath}.offsets[{i}]"))?;
        }
    }
    Ok(())
}

fn check_warp2d(warp: &Warp2d, target_len: usize, model: &Model, path: &str) -> V {
    let Some(px) = model.parameter(&warp.parameter) else {
        return Err(fail(format!(
            "{path}.parameter '{}' is not a declared parameter",
            warp.parameter
        )));
    };
    let Some(py) = model.parameter(&warp.parameter_y) else {
        return Err(fail(format!(
            "{path}.parameterY '{}' is not a declared parameter",
            warp.parameter_y
        )));
    };
    if warp.parameter == warp.parameter_y {
        return Err(fail(format!(
            "{path}.parameter and parameterY must differ"
        )));
    }
    for (label, values, param) in [
        ("valuesX", &warp.values_x, px),
        ("valuesY", &warp.values_y, py),
    ] {
        if values.len() < 2 {
            return Err(fail(format!("{path}.{label} must have length >= 2")));
        }
        let mut prev: Option<f64> = None;
        for (i, v) in values.iter().enumerate() {
            if *v < param.min || *v > param.max {
                return Err(fail(format!(
                    "{path}.{label}[{i}] {v} is outside the parameter's range [{}, {}]",
                    param.min, param.max
                )));
            }
            if let Some(prev) = prev
                && *v <= prev {
                    return Err(fail(format!(
                        "{path}.{label} must be strictly ascending"
                    )));
                }
            prev = Some(*v);
        }
    }
    let want = warp.values_x.len() * warp.values_y.len();
    if warp.keyforms2d.len() != want {
        return Err(fail(format!(
            "{path}.keyforms2d length {} must equal valuesX * valuesY ({want})",
            warp.keyforms2d.len()
        )));
    }
    for (k, kf) in warp.keyforms2d.iter().enumerate() {
        if kf.offsets.len() != target_len {
            return Err(fail(format!(
                "{path}.keyforms2d[{k}].offsets length {} must equal the target length {target_len}",
                kf.offsets.len()
            )));
        }
        for (i, v) in kf.offsets.iter().enumerate() {
            finite(*v, &format!("{path}.keyforms2d[{k}].offsets[{i}]"))?;
        }
    }
    Ok(())
}

/// The warp grid regularity rule (the spec's named invariant):
/// (cols+1)*(rows+1) points; column 0 smallest x, x strictly
/// increasing; row 0 largest y, y strictly decreasing; nonzero
/// cells. A bottom-row-first grid fails the row rule by name.
fn check_grid(grid: &WarpGrid, path: &str) -> V {
    if grid.cols == 0 {
        return Err(fail(format!("{path}.cols must be a positive integer")));
    }
    if grid.rows == 0 {
        return Err(fail(format!("{path}.rows must be a positive integer")));
    }
    let want = ((grid.cols + 1) * (grid.rows + 1) * 2) as usize;
    if grid.points.len() != want {
        return Err(fail(format!(
            "{path}.points length {} must equal (cols+1)*(rows+1)*2 ({want})",
            grid.points.len()
        )));
    }
    for (i, v) in grid.points.iter().enumerate() {
        finite(*v, &format!("{path}.points[{i}]"))?;
    }
    let cols = grid.cols as usize;
    let rows = grid.rows as usize;
    let at = |r: usize, c: usize| -> (f64, f64) {
        let k = (r * (cols + 1) + c) * 2;
        (grid.points[k], grid.points[k + 1])
    };
    for r in 0..=rows {
        for c in 0..=cols {
            let (x, y) = at(r, c);
            if c > 0 && x <= at(r, c - 1).0 {
                return Err(fail(format!(
                    "{path}.points is not a regular lattice: x must strictly increase with column (row {r}, column {c})"
                )));
            }
            if r > 0 && y >= at(r - 1, c).1 {
                return Err(fail(format!(
                    "{path}.points is not a regular lattice: row 0 is the TOP row (largest y) and y must strictly decrease with row (row {r}, column {c}) — a bottom-row-first grid is refused"
                )));
            }
        }
    }
    Ok(())
}

fn grid_contains(grid: &WarpGrid, x: f64, y: f64) -> bool {
    let cols = grid.cols as usize;
    let rows = grid.rows as usize;
    let min_x = grid.points[0];
    let max_x = grid.points[cols * 2];
    let max_y = grid.points[1];
    let min_y = grid.points[(rows * (cols + 1)) * 2 + 1];
    x >= min_x && x <= max_x && y >= min_y && y <= max_y
}

/// Parameters a loop may never animate (procedural).
const LOOP_FORBIDDEN: &[&str] = &[
    "ParamEyeLOpen",
    "ParamEyeROpen",
    "ParamBreath",
    "ParamAmbientSway",
];

fn check_clips(
    groups: &std::collections::BTreeMap<String, Vec<MotionClip>>,
    model: &Model,
    is_loop: bool,
) -> V {
    let kind = if is_loop { "loops" } else { "motions" };
    for (group, clips) in groups {
        let gpath = format!("{kind}.{group}");
        non_blank(group, &format!("{kind} group name"))?;
        if !is_loop && group == DEFAULT_LOOP {
            return Err(fail(format!(
                "motions may not name the default loop '{DEFAULT_LOOP}' (it belongs in loops)"
            )));
        }
        if clips.is_empty() {
            return Err(fail(format!("{gpath} must not be an empty group")));
        }
        let mut group_params: Option<BTreeSet<&str>> = None;
        for (i, clip) in clips.iter().enumerate() {
            let cpath = format!("{gpath}[{i}]");
            non_blank(&clip.description, &format!("{cpath}.description"))?;
            finite(clip.duration, &format!("{cpath}.duration"))?;
            if clip.duration <= 0.0 {
                return Err(fail(format!("{cpath}.duration must be > 0")));
            }
            for (label, fade) in [("fadeIn", clip.fade_in), ("fadeOut", clip.fade_out)] {
                if let Some(f) = fade {
                    finite(f, &format!("{cpath}.{label}"))?;
                    if f < 0.0 {
                        return Err(fail(format!("{cpath}.{label} must be >= 0")));
                    }
                    if !is_loop && f > clip.duration {
                        return Err(fail(format!(
                            "{cpath}.{label} {f} exceeds the clip duration {}",
                            clip.duration
                        )));
                    }
                }
            }
            if clip.curves.is_empty() {
                return Err(fail(format!("{cpath}.curves must not be empty")));
            }
            let mut clip_params: BTreeSet<&str> = BTreeSet::new();
            for (j, curve) in clip.curves.iter().enumerate() {
                let upath = format!("{cpath}.curves[{j}]");
                let Some(param) = model.parameter(&curve.parameter) else {
                    return Err(fail(format!(
                        "{upath}.parameter '{}' is not a declared parameter",
                        curve.parameter
                    )));
                };
                if !clip_params.insert(curve.parameter.as_str()) {
                    return Err(fail(format!(
                        "{upath}.parameter '{}' appears twice in one clip",
                        curve.parameter
                    )));
                }
                if is_loop && LOOP_FORBIDDEN.contains(&curve.parameter.as_str()) {
                    return Err(fail(format!(
                        "{upath}.parameter '{}' is procedural (a loop may not animate EyeOpen L/R, Breath or AmbientSway)",
                        curve.parameter
                    )));
                }
                if let Some(interp) = &curve.interpolation
                    && interp != "smooth" && interp != "linear" {
                        return Err(fail(format!(
                            "{upath}.interpolation '{interp}' is not smooth|linear"
                        )));
                    }
                if curve.keys.is_empty() {
                    return Err(fail(format!("{upath}.keys must not be empty")));
                }
                let mut prev: Option<f64> = None;
                for (k, key) in curve.keys.iter().enumerate() {
                    let kpath = format!("{upath}.keys[{k}]");
                    finite(key[0], &format!("{kpath}[0]"))?;
                    finite(key[1], &format!("{kpath}[1]"))?;
                    if key[0] < 0.0 || key[0] > clip.duration {
                        return Err(fail(format!(
                            "{kpath}[0] {} is outside [0, duration {}]",
                            key[0], clip.duration
                        )));
                    }
                    if let Some(prev) = prev
                        && key[0] <= prev {
                            return Err(fail(format!(
                                "{kpath}[0] {} is not strictly increasing",
                                key[0]
                            )));
                        }
                    prev = Some(key[0]);
                    if key[1] < param.min || key[1] > param.max {
                        return Err(fail(format!(
                            "{kpath}[1] {} is outside the parameter's range [{}, {}]",
                            key[1], param.min, param.max
                        )));
                    }
                }
            }
            if is_loop {
                match &group_params {
                    None => group_params = Some(clip_params),
                    Some(want) => {
                        if *want != clip_params {
                            return Err(fail(format!(
                                "{cpath} animates a different parameter set than the loop's other clips (every clip of one loop animates the same set)"
                            )));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
