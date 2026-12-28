//! The deterministic CPU driven render (ITEM7-SPEC §3): the
//! smallest honest evaluation of the model — parameter store
//! (defaults, clamped) -> bindings -> deformer hierarchy
//! (matrix composition; warp grids sampled bilinearly) -> part
//! warps (1D clamp+lerp, 2D bilinear over the keyform lattice)
//! -> triangle rasterisation sampling the atlas, parts
//! composited back-to-front by order, clipping honoured (mask
//! alpha), occlusion honoured (coverage x amount).
//!
//! This render serves the gates and the MCP surface. It is NOT
//! a replacement for a production renderer. Physics stepping is
//! out of scope: poses are static parameter sets (named
//! residual).

use std::collections::BTreeMap;

use crate::model::*;
use crate::png::{RgbaImage, decode_data_uri};

/// A pose: parameter id -> value. Missing parameters rest at
/// their (clamped) defaults.
pub type Pose = BTreeMap<String, f64>;

/// Build the parameter store for a pose.
pub fn parameter_store(model: &Model, pose: &Pose) -> BTreeMap<String, f64> {
    let mut store = BTreeMap::new();
    for p in &model.parameters {
        let v = pose.get(&p.id).copied().unwrap_or(p.default);
        store.insert(p.id.clone(), v.clamp(p.min, p.max));
    }
    store
}

fn store_get(store: &BTreeMap<String, f64>, model: &Model, id: &str) -> f64 {
    if let Some(v) = store.get(id) {
        return *v;
    }
    model
        .parameter(id)
        .map(|p| p.default.clamp(p.min, p.max))
        .unwrap_or(0.0)
}

/// Normalise a parameter value to 0..1 across its range.
fn normalised(model: &Model, store: &BTreeMap<String, f64>, id: &str) -> f64 {
    let Some(p) = model.parameter(id) else {
        return 0.0;
    };
    if p.max <= p.min {
        return 0.0;
    }
    ((store_get(store, model, id) - p.min) / (p.max - p.min)).clamp(0.0, 1.0)
}

fn binding_value(model: &Model, store: &BTreeMap<String, f64>, param: &str, from: f64, to: f64) -> f64 {
    from + (to - from) * normalised(model, store, param)
}

/// A 2D affine transform [a b c d e f]: x' = a x + b y + e,
/// y' = c x + d y + f.
#[derive(Debug, Clone, Copy)]
struct Affine([f64; 6]);

impl Affine {
    fn identity() -> Affine {
        Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    }
    fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + b * y + e, c * x + d * y + f)
    }
    /// self ∘ other (other applied first).
    fn then(&self, other: &Affine) -> Affine {
        let [a2, b2, c2, d2, e2, f2] = other.0;
        let [a1, b1, c1, d1, e1, f1] = self.0;
        Affine([
            a1 * a2 + b1 * c2,
            a1 * b2 + b1 * d2,
            c1 * a2 + d1 * c2,
            c1 * b2 + d1 * d2,
            a1 * e2 + b1 * f2 + e1,
            c1 * e2 + d1 * f2 + f1,
        ])
    }
}

/// The effective transform of one transform block + bindings.
fn effective_transform(
    model: &Model,
    store: &BTreeMap<String, f64>,
    t: &Transform,
    bindings: &[(String, Channel, f64, f64)],
) -> (Affine, f64) {
    let (mut tx, mut ty, mut rot, mut sx, mut sy, mut opacity) = (
        t.x,
        t.y,
        t.rotation.unwrap_or(0.0),
        t.scale_x.unwrap_or(1.0),
        t.scale_y.unwrap_or(1.0),
        t.opacity.unwrap_or(1.0),
    );
    for (param, channel, from, to) in bindings {
        let v = binding_value(model, store, param, *from, *to);
        match channel {
            Channel::TranslateX => tx += v,
            Channel::TranslateY => ty += v,
            Channel::Rotate => rot += v,
            Channel::ScaleX => sx += v,
            Channel::ScaleY => sy += v,
            Channel::Opacity => opacity *= v,
        }
    }
    let rad = rot.to_radians();
    let (cos, sin) = (rad.cos(), rad.sin());
    let m = Affine([cos * sx, -sin * sy, sin * sx, cos * sy, tx, ty]);
    (m, opacity.clamp(0.0, 1.0))
}

fn part_bindings(part: &Part) -> Vec<(String, Channel, f64, f64)> {
    part.bindings
        .iter()
        .map(|b| (b.parameter.clone(), b.channel, b.from, b.to))
        .collect()
}

fn deformer_bindings(d: &Deformer) -> Vec<(String, Channel, f64, f64)> {
    d.bindings
        .iter()
        .map(|b| {
            let channel = match b.channel {
                MatrixChannel::TranslateX => Channel::TranslateX,
                MatrixChannel::TranslateY => Channel::TranslateY,
                MatrixChannel::Rotate => Channel::Rotate,
                MatrixChannel::ScaleX => Channel::ScaleX,
                MatrixChannel::ScaleY => Channel::ScaleY,
            };
            (b.parameter.clone(), channel, b.from, b.to)
        })
        .collect()
}

/// Clamp+lerp a 1D warp's offsets at a parameter value. The
/// offsets target a flat point array (mesh vertices or grid
/// points).
fn warp_offsets(model: &Model, store: &BTreeMap<String, f64>, warp: &Warp, target_len: usize) -> Vec<f64> {
    let value = store_get(store, model, &warp.parameter);
    let kfs = &warp.keyforms;
    if kfs.is_empty() {
        return vec![0.0; target_len];
    }
    if value <= kfs[0].value {
        return kfs[0].offsets.clone();
    }
    if value >= kfs[kfs.len() - 1].value {
        return kfs[kfs.len() - 1].offsets.clone();
    }
    for pair in kfs.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if value >= a.value && value <= b.value {
            let t = if b.value > a.value {
                (value - a.value) / (b.value - a.value)
            } else {
                0.0
            };
            return a
                .offsets
                .iter()
                .zip(b.offsets.iter())
                .map(|(x, y)| x + (y - x) * t)
                .collect();
        }
    }
    kfs[kfs.len() - 1].offsets.clone()
}

/// Bilinear-sample a 2D warp's offsets at the pose.
fn warp2d_offsets(model: &Model, store: &BTreeMap<String, f64>, w: &Warp2d, target_len: usize) -> Vec<f64> {
    let x = store_get(store, model, &w.parameter);
    let y = store_get(store, model, &w.parameter_y);
    let bracket = |values: &[f64], v: f64| -> (usize, usize, f64) {
        if v <= values[0] {
            return (0, 0, 0.0);
        }
        if v >= values[values.len() - 1] {
            let last = values.len() - 1;
            return (last, last, 0.0);
        }
        for i in 0..values.len() - 1 {
            if v >= values[i] && v <= values[i + 1] {
                let t = (v - values[i]) / (values[i + 1] - values[i]);
                return (i, i + 1, t);
            }
        }
        (0, 0, 0.0)
    };
    let (i0, i1, tx) = bracket(&w.values_x, x);
    let (j0, j1, ty) = bracket(&w.values_y, y);
    let nx = w.values_x.len();
    let cell = |i: usize, j: usize| &w.keyforms2d[j * nx + i].offsets;
    let (c00, c10, c01, c11) = (cell(i0, j0), cell(i1, j0), cell(i0, j1), cell(i1, j1));
    let mut out = vec![0.0; target_len];
    for k in 0..target_len.min(c00.len()) {
        let top = c00[k] + (c10[k] - c00[k]) * tx;
        let bottom = c01[k] + (c11[k] - c01[k]) * tx;
        out[k] = top + (bottom - top) * ty;
    }
    out
}

/// A deformer's world matrix + its deformed grid (warp only).
struct DeformerFrame {
    matrix: Affine,
    grid: Option<Vec<f64>>,
    rest_grid: Option<WarpGrid>,
}

fn deformer_frame(model: &Model, store: &BTreeMap<String, f64>, d: &Deformer, depth: usize) -> DeformerFrame {
    if depth > model.deformers.len() + 1 {
        return DeformerFrame {
            matrix: Affine::identity(),
            grid: None,
            rest_grid: None,
        };
    }
    let parent_frame = d
        .parent
        .as_ref()
        .and_then(|p| model.deformer(p))
        .map(|p| (deformer_frame(model, store, p, depth + 1), p));
    if d.is_warp() {
        let grid = d.grid.as_ref().expect("validated warp grid");
        let mut points = grid.points.clone();
        for warp in &d.warps {
            let offsets = warp_offsets(model, store, warp, points.len());
            for (p, o) in points.iter_mut().zip(offsets.iter()) {
                *p += o;
            }
        }
        if let Some(w) = &d.warp2d {
            let offsets = warp2d_offsets(model, store, w, points.len());
            for (p, o) in points.iter_mut().zip(offsets.iter()) {
                *p += o;
            }
        }
        let matrix = parent_frame
            .as_ref()
            .map(|(f, _)| f.matrix)
            .unwrap_or_else(Affine::identity);
        return DeformerFrame {
            matrix,
            grid: Some(points),
            rest_grid: Some(grid.clone()),
        };
    }
    // Matrix deformer: pivot-relative transform, composed over
    // the parent. Under a warp parent the pivot rides the grid
    // rigidly (bilinear sample + the grid's local rotation).
    let pivot = d.pivot.unwrap_or(Pivot { x: 0.0, y: 0.0 });
    let t = d.transform.clone().unwrap_or(Transform {
        x: 0.0,
        y: 0.0,
        rotation: None,
        scale_x: None,
        scale_y: None,
        opacity: None,
    });
    let (local, _) = effective_transform(model, store, &t, &deformer_bindings(d));
    let to_pivot = Affine([1.0, 0.0, 0.0, 1.0, pivot.x, pivot.y]);
    let from_pivot = Affine([1.0, 0.0, 0.0, 1.0, -pivot.x, -pivot.y]);
    let own = to_pivot.then(&local).then(&from_pivot);
    let matrix = match &parent_frame {
        None => own,
        Some((f, parent)) => {
            if parent.is_warp() {
                if let (Some(grid_pts), Some(rest)) = (&f.grid, &f.rest_grid) {
                    let (mapped, rot) = sample_grid(grid_pts, rest, pivot.x, pivot.y);
                    let rad = rot.to_radians();
                    let (cos, sin) = (rad.cos(), rad.sin());
                    let ride = Affine([cos, -sin, sin, cos, mapped.0, mapped.1]);
                    let unride = Affine([cos, sin, -sin, cos, -pivot.x, -pivot.y]);
                    f.matrix.then(&ride).then(&own).then(&unride)
                } else {
                    f.matrix.then(&own)
                }
            } else {
                f.matrix.then(&own)
            }
        }
    };
    DeformerFrame {
        matrix,
        grid: None,
        rest_grid: None,
    }
}

/// Sample a deformed grid at a rest-space point: bilinear over
/// the rest lattice; returns the mapped point and the local
/// rotation in degrees.
fn sample_grid(points: &[f64], rest: &WarpGrid, x: f64, y: f64) -> ((f64, f64), f64) {
    let cols = rest.cols as usize;
    let rows = rest.rows as usize;
    let at = |g: &[f64], r: usize, c: usize| -> (f64, f64) {
        let k = (r * (cols + 1) + c) * 2;
        (g[k], g[k + 1])
    };
    let (x0, _) = at(&rest.points, 0, 0);
    let (x1, _) = at(&rest.points, 0, cols);
    let (_, y0) = at(&rest.points, 0, 0);
    let (_, y1) = at(&rest.points, rows, 0);
    let fx = if x1 > x0 {
        ((x - x0) / (x1 - x0) * cols as f64).clamp(0.0, cols as f64)
    } else {
        0.0
    };
    let fy = if y0 > y1 {
        ((y0 - y) / (y0 - y1) * rows as f64).clamp(0.0, rows as f64)
    } else {
        0.0
    };
    let ci = (fx.floor() as usize).min(cols.saturating_sub(1));
    let ri = (fy.floor() as usize).min(rows.saturating_sub(1));
    let tx = fx - ci as f64;
    let ty = fy - ri as f64;
    let p00 = at(points, ri, ci);
    let p10 = at(points, ri, ci + 1);
    let p01 = at(points, ri + 1, ci);
    let p11 = at(points, ri + 1, ci + 1);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let mapped = (
        lerp(lerp(p00.0, p10.0, tx), lerp(p01.0, p11.0, tx), ty),
        lerp(lerp(p00.1, p10.1, tx), lerp(p01.1, p11.1, tx), ty),
    );
    let rot = (p10.1 - p00.1).atan2(p10.0 - p00.0).to_degrees();
    (mapped, rot)
}

fn map_through_grid(points: &[f64], rest: &WarpGrid, x: f64, y: f64) -> (f64, f64) {
    sample_grid(points, rest, x, y).0
}

/// The evaluated part: world-space vertices, uvs, indices,
/// colour, opacity.
struct EvaluatedPart {
    id: String,
    vertices: Vec<(f64, f64)>,
    uvs: Vec<f64>,
    indices: Vec<u32>,
    color: [f64; 4],
    opacity: f64,
    texture_index: Option<usize>,
}

/// Evaluate every part at a pose, in draw order.
fn evaluate(model: &Model, store: &BTreeMap<String, f64>) -> Vec<EvaluatedPart> {
    let mut frames: BTreeMap<String, DeformerFrame> = BTreeMap::new();
    for d in &model.deformers {
        frames.insert(d.id.clone(), deformer_frame(model, store, d, 0));
    }
    let mut sorted: Vec<&Part> = model.parts.iter().collect();
    sorted.sort_by_key(|p| p.order);
    let mut out = Vec::new();
    for part in sorted {
        let (local, opacity) = effective_transform(model, store, &part.transform, &part_bindings(part));
        let (vertices, uvs, indices): (Vec<(f64, f64)>, Vec<f64>, Vec<u32>) = if let Some(mesh) = &part.mesh {
            let mut verts: Vec<f64> = mesh.vertices.clone();
            for warp in &part.warps {
                let offsets = warp_offsets(model, store, warp, verts.len());
                for (v, o) in verts.iter_mut().zip(offsets.iter()) {
                    *v += o;
                }
            }
            if let Some(w) = &part.warp2d {
                let offsets = warp2d_offsets(model, store, w, verts.len());
                for (v, o) in verts.iter_mut().zip(offsets.iter()) {
                    *v += o;
                }
            }
            for w in &part.warps2d {
                let offsets = warp2d_offsets(model, store, w, verts.len());
                for (v, o) in verts.iter_mut().zip(offsets.iter()) {
                    *v += o;
                }
            }
            let placed: Vec<(f64, f64)> = verts
                .as_chunks::<2>().0.iter()
                .map(|v| (v[0] * part.width, v[1] * part.height))
                .collect();
            (placed, mesh.uvs.clone(), mesh.indices.clone())
        } else {
            let (hw, hh) = (part.width / 2.0, part.height / 2.0);
            let verts = vec![(-hw, hh), (hw, hh), (-hw, -hh), (hw, -hh)];
            let uv = part.texture.as_ref().map(|t| t.uv).unwrap_or(UvRect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            });
            let uvs = vec![
                uv.x,
                uv.y,
                uv.x + uv.width,
                uv.y,
                uv.x,
                uv.y + uv.height,
                uv.x + uv.width,
                uv.y + uv.height,
            ];
            (verts, uvs, vec![0, 2, 1, 1, 2, 3])
        };
        let mut world: Vec<(f64, f64)> = vertices.iter().map(|(x, y)| local.apply(*x, *y)).collect();
        if let Some(did) = &part.deformer
            && let Some(frame) = frames.get(did) {
                if let (Some(grid), Some(rest)) = (&frame.grid, &frame.rest_grid) {
                    world = world
                        .iter()
                        .map(|(x, y)| map_through_grid(grid, rest, *x, *y))
                        .collect();
                }
                world = world.iter().map(|(x, y)| frame.matrix.apply(*x, *y)).collect();
            }
        out.push(EvaluatedPart {
            id: part.id.clone(),
            vertices: world,
            uvs,
            indices,
            color: part.color,
            opacity: opacity * part.color[3],
            texture_index: part.texture.as_ref().map(|t| t.index),
        });
    }
    out
}

/// Occlusion amount at the pose for one part (0 when none).
fn occlusion_amount(model: &Model, store: &BTreeMap<String, f64>, part: &Part) -> f64 {
    let Some(occ) = &part.occlusion else {
        return 0.0;
    };
    let v = store_get(store, model, &occ.parameter);
    let stops = &occ.stops;
    if stops.is_empty() {
        return 0.0;
    }
    if v <= stops[0].value {
        return stops[0].amount;
    }
    if v >= stops[stops.len() - 1].value {
        return stops[stops.len() - 1].amount;
    }
    for pair in stops.windows(2) {
        if v >= pair[0].value && v <= pair[1].value {
            let t = (v - pair[0].value) / (pair[1].value - pair[0].value);
            return pair[0].amount + (pair[1].amount - pair[0].amount) * t;
        }
    }
    stops[stops.len() - 1].amount
}

/// Render one pose to an RGBA frame of the model's canvas size.
/// Validates first: an invalid model is a refusal, not a render.
pub fn render_pose(model: &Model, pose: &Pose) -> Result<RgbaImage, String> {
    crate::validate::validate(model)?;
    let store = parameter_store(model, pose);
    let evaluated = evaluate(model, &store);
    let w = model.canvas.width.round() as u32;
    let h = model.canvas.height.round() as u32;
    if w == 0 || h == 0 || (w as u64) * (h as u64) > 64_000_000 {
        return Err("canvas: render size exceeds the 64 MP cap".to_string());
    }
    let mut pages: Vec<Option<RgbaImage>> = Vec::new();
    for t in &model.textures {
        pages.push(decode_data_uri(&t.source).ok());
    }
    let mut frame = RgbaImage {
        width: w,
        height: h,
        rgba: vec![0; (w * h * 4) as usize],
    };
    // Coverage buffers for clip masks and occluders, keyed by
    // part id: alpha in 0..1 per pixel of that part alone.
    let mut coverage: BTreeMap<String, Vec<f32>> = BTreeMap::new();
    let needed: Vec<String> = model
        .parts
        .iter()
        .flat_map(|p| {
            let mut ids: Vec<String> = p.clip.as_ref().map(|c| c.masks.clone()).unwrap_or_default();
            if let Some(o) = &p.occlusion {
                ids.extend(o.by.iter().cloned());
            }
            ids
        })
        .collect();
    for part in &evaluated {
        if needed.contains(&part.id) {
            let mut buf = vec![0.0f32; (w * h) as usize];
            rasterise(part, &pages, w, h, None, &mut buf, None);
            coverage.insert(part.id.clone(), buf);
        }
    }
    for part in &evaluated {
        let model_part = model.part(&part.id).expect("evaluated part");
        let clip_buf: Option<Vec<f32>> = model_part.clip.as_ref().map(|clip| {
            let mut buf = vec![0.0f32; (w * h) as usize];
            for mask in &clip.masks {
                if let Some(cov) = coverage.get(mask) {
                    for (b, c) in buf.iter_mut().zip(cov.iter()) {
                        *b = (*b).max(*c);
                    }
                }
            }
            buf
        });
        let amount = occlusion_amount(model, &store, model_part);
        let occ_buf: Option<Vec<f32>> = if amount > 0.0 {
            model_part.occlusion.as_ref().map(|occ| {
                let mut buf = vec![0.0f32; (w * h) as usize];
                for by in &occ.by {
                    if let Some(cov) = coverage.get(by) {
                        for (b, c) in buf.iter_mut().zip(cov.iter()) {
                            *b = (*b).max(*c);
                        }
                    }
                }
                buf
            })
        } else {
            None
        };
        let mods = RasterMods {
            clip: clip_buf.as_deref(),
            occlusion: occ_buf.as_deref(),
            occlusion_amount: amount,
        };
        rasterise(part, &pages, w, h, Some(&mut frame.rgba), &mut [], Some(&mods));
    }
    Ok(frame)
}

struct RasterMods<'a> {
    clip: Option<&'a [f32]>,
    occlusion: Option<&'a [f32]>,
    occlusion_amount: f64,
}

/// Rasterise one part. With `target` set, composites into the
/// frame; without, writes coverage alpha into `cover` only.
#[allow(clippy::too_many_arguments)]
fn rasterise(
    part: &EvaluatedPart,
    pages: &[Option<RgbaImage>],
    w: u32,
    h: u32,
    mut target: Option<&mut [u8]>,
    cover: &mut [f32],
    mods: Option<&RasterMods>,
) {
    let (fw, fh) = (w as f64, h as f64);
    for tri in part.indices.as_chunks::<3>().0 {
        let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        if idx.iter().any(|&i| i >= part.vertices.len()) {
            continue;
        }
        let pts: [(f64, f64); 3] = std::array::from_fn(|k| {
            let (x, y) = part.vertices[idx[k]];
            (x + fw / 2.0, fh / 2.0 - y)
        });
        let uv: [(f64, f64); 3] =
            std::array::from_fn(|k| (part.uvs[idx[k] * 2], part.uvs[idx[k] * 2 + 1]));
        let area = edge(pts[0], pts[1], pts[2]);
        if area.abs() < 1e-12 {
            continue;
        }
        let minx = pts.iter().map(|p| p.0).fold(f64::MAX, f64::min).floor().max(0.0) as u32;
        let maxx = pts
            .iter()
            .map(|p| p.0)
            .fold(f64::MIN, f64::max)
            .ceil()
            .min(fw - 1.0) as u32;
        let miny = pts.iter().map(|p| p.1).fold(f64::MAX, f64::min).floor().max(0.0) as u32;
        let maxy = pts
            .iter()
            .map(|p| p.1)
            .fold(f64::MIN, f64::max)
            .ceil()
            .min(fh - 1.0) as u32;
        if maxx < minx || maxy < miny {
            continue;
        }
        for py in miny..=maxy {
            for px in minx..=maxx {
                let p = (px as f64 + 0.5, py as f64 + 0.5);
                let w0 = edge(pts[1], pts[2], p) / area;
                let w1 = edge(pts[2], pts[0], p) / area;
                let w2 = edge(pts[0], pts[1], p) / area;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let u = uv[0].0 * w0 + uv[1].0 * w1 + uv[2].0 * w2;
                let v = uv[0].1 * w0 + uv[1].1 * w1 + uv[2].1 * w2;
                let (mut r, mut g, mut b, mut a) = (part.color[0], part.color[1], part.color[2], part.opacity);
                if let Some(ti) = part.texture_index
                    && let Some(Some(page)) = pages.get(ti) {
                        let tx = ((u.clamp(0.0, 1.0) * page.width as f64) as u32).min(page.width - 1);
                        let ty = ((v.clamp(0.0, 1.0) * page.height as f64) as u32).min(page.height - 1);
                        let px4 = page.pixel(tx, ty);
                        r *= px4[0] as f64 / 255.0;
                        g *= px4[1] as f64 / 255.0;
                        b *= px4[2] as f64 / 255.0;
                        a *= px4[3] as f64 / 255.0;
                    }
                let pi = (py * w + px) as usize;
                if let Some(m) = mods {
                    if let Some(clip) = m.clip {
                        a *= clip[pi] as f64;
                    }
                    if let Some(occ) = m.occlusion
                        && occ[pi] >= 0.5 {
                            a *= 1.0 - m.occlusion_amount;
                        }
                }
                match &mut target {
                    Some(frame) => {
                        let dst = pi * 4;
                        let da = frame[dst + 3] as f64 / 255.0;
                        let out_a = a + da * (1.0 - a);
                        if out_a > 0.0 {
                            for (c, s) in [(0usize, r), (1, g), (2, b)] {
                                let dcol = frame[dst + c] as f64 / 255.0;
                                frame[dst + c] = (((s * a + dcol * da * (1.0 - a)) / out_a) * 255.0)
                                    .round()
                                    .clamp(0.0, 255.0)
                                    as u8;
                            }
                        }
                        frame[dst + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                    None => {
                        cover[pi] = cover[pi].max(a as f32);
                    }
                }
            }
        }
    }
}

fn edge(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    (p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)
}

/// The probe report: the driven self-check's findings.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ProbeReport {
    /// Poses rendered: rest plus one extreme per parameter.
    pub poses_rendered: usize,
    /// Findings: folded/degenerate triangles and parts landing
    /// wholly out of canvas, by pose and part.
    pub findings: Vec<String>,
    /// Whether the rest pose drew anything at all.
    pub rest_draws: bool,
}

/// Probe a model: render rest + the extremes of every declared
/// parameter, and check the evaluated geometry for folds
/// (negative-area triangles against the rest pose) and
/// degenerate triangles, and parts wholly out of canvas.
pub fn probe(model: &Model) -> Result<ProbeReport, String> {
    crate::validate::validate(model)?;
    let mut findings = Vec::new();
    let rest_store = parameter_store(model, &Pose::new());
    let rest = evaluate(model, &rest_store);
    let tri_areas = |p: &EvaluatedPart| -> Vec<f64> {
        p.indices
            .as_chunks::<3>().0.iter()
            .map(|t| {
                let (a, b, c) = (
                    p.vertices[t[0] as usize],
                    p.vertices[t[1] as usize],
                    p.vertices[t[2] as usize],
                );
                edge(a, b, c) / 2.0
            })
            .collect()
    };
    let rest_areas: BTreeMap<String, Vec<f64>> =
        rest.iter().map(|p| (p.id.clone(), tri_areas(p))).collect();
    let mut poses: Vec<(String, Pose)> = vec![("rest".to_string(), Pose::new())];
    for p in &model.parameters {
        for (label, v) in [("min", p.min), ("max", p.max)] {
            let mut pose = Pose::new();
            pose.insert(p.id.clone(), v);
            poses.push((format!("{}={label}", p.id), pose));
        }
    }
    let (cw, ch) = (model.canvas.width, model.canvas.height);
    for (pose_name, pose) in &poses {
        let frame = render_pose(model, pose)?;
        if pose_name == "rest" && frame.rgba.iter().skip(3).step_by(4).all(|&a| a == 0) {
            findings.push("rest pose draws nothing (every pixel transparent)".to_string());
        }
        let store = parameter_store(model, pose);
        for part in evaluate(model, &store) {
            for (i, area) in tri_areas(&part).iter().enumerate() {
                if area.abs() < 1e-9 {
                    findings.push(format!(
                        "pose {pose_name}: part '{}' triangle {i} is degenerate (zero area)",
                        part.id
                    ));
                } else if let Some(rest_area) = rest_areas.get(&part.id).and_then(|v| v.get(i))
                    && rest_area.abs() >= 1e-9 && (area.signum() != rest_area.signum()) {
                        findings.push(format!(
                            "pose {pose_name}: part '{}' triangle {i} is folded (area sign flips vs rest)",
                            part.id
                        ));
                    }
            }
            let out = part.vertices.iter().all(|(x, y)| {
                *x < -cw / 2.0 || *x > cw / 2.0 || *y < -ch / 2.0 || *y > ch / 2.0
            });
            if out && !part.vertices.is_empty() {
                findings.push(format!(
                    "pose {pose_name}: part '{}' lands wholly out of canvas",
                    part.id
                ));
            }
        }
    }
    let rest_draws = !findings.iter().any(|f| f.starts_with("rest pose draws nothing"));
    Ok(ProbeReport {
        poses_rendered: poses.len(),
        findings,
        rest_draws,
    })
}
