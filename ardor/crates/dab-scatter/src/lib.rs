//! dab-scatter — a deterministic surface-marking primitive.
//!
//! Given a triangle surface, a camera, and a parameter set, [`scatter`]
//! emits brush-dab placements **as data**: position, orientation,
//! scale, and colour tint per dab. The same inputs always produce
//! byte-identical output (see [`to_json`]); the seed is an input, not
//! a hidden entropy source.
//!
//! # Studied recipe (clean-room)
//!
//! The mechanism is adapted from the recipe measured by the tranche-2
//! #47 settling census of the "Painting Layer" add-on (see the
//! workspace RECORD.md): points distributed over the host mesh's
//! faces, one patch instanced per point, patches oriented by face
//! normal and a camera, per-instance scale and colour variation. The
//! original's variation source is unseeded and its dab artwork is
//! third-party stock; neither transfers. Here the variation is a
//! seeded SplitMix64 stream and the dab mark is the consumer's own
//! procedural work.
//!
//! # Conventions
//!
//! - A dab's local frame: `+Z` is the surface normal at the dab,
//!   `+Y` is the in-plane "up" of the dab (blended between a world-up
//!   reference tangent and the direction toward the camera, by
//!   [`Params::facing`]), `+X = +Y x +Z`. The dab patch lies in the
//!   local XY plane.
//! - Distribution follows face area, like the studied recipe's
//!   face-distribution step: the per-face dab count is proportional
//!   to face area (largest-remainder apportionment, deterministic
//!   tie-break by face index), and points are uniform within a face
//!   (square-root barycentric sampling).
//! - All refusal rules are named: see [`ScatterError`]. No input
//!   produces a NaN placement; degenerate geometry is either skipped
//!   by rule (a zero-area face in an otherwise live surface) or
//!   refused by name.

#![forbid(unsafe_code)]

use std::fmt;

/// A 3D point or vector.
pub type Vec3 = [f64; 3];
/// A quaternion in `(x, y, z, w)` order.
pub type Quat = [f64; 4];
/// A linear RGB colour, channels nominally in `0.0..=1.0`.
pub type Rgb = [f64; 3];

/// Faces at or below this area are treated as degenerate: they carry
/// no dabs and do not count toward the surface's total area.
const AREA_EPS: f64 = 1e-12;
/// Lengths at or below this are treated as zero (view direction,
/// projected tangents).
const LEN_EPS: f64 = 1e-9;
/// Hard bound on emitted dabs (bounded work: a density/area pair
/// asking for more is refused, never streamed out unbounded).
pub const MAX_DABS: u64 = 1_000_000;

/// One surface triangle. The winding decides the normal direction
/// (right-hand rule); normals are derived, never supplied, so a
/// surface cannot disagree with itself about which way is out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
}

impl Triangle {
    /// Twice-signed-area vector cross product `(b-a) x (c-a)`.
    fn cross(&self) -> Vec3 {
        let u = sub(self.b, self.a);
        let v = sub(self.c, self.a);
        cross(u, v)
    }

    /// Triangle area; `0.0` for a degenerate (collinear) triangle.
    pub fn area(&self) -> f64 {
        0.5 * length(self.cross())
    }

    /// Unit normal, or `None` when the triangle is degenerate.
    pub fn normal(&self) -> Option<Vec3> {
        let n = self.cross();
        let l = length(n);
        if l <= LEN_EPS {
            None
        } else {
            Some(scale(n, 1.0 / l))
        }
    }
}

/// The scatter parameters. Every field is part of the deterministic
/// contract: two calls with equal parameters, surface, and camera
/// produce identical output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// Seed for the variation stream (barycentric draws, scale,
    /// tint). Same seed, same dabs.
    pub seed: u64,
    /// Dabs per unit of surface area. `0.0` is a named empty result,
    /// not an error.
    pub density: f64,
    /// Per-dab uniform scale range; both must be positive and
    /// `scale_min <= scale_max`.
    pub scale_min: f64,
    pub scale_max: f64,
    /// Base dab colour; per-dab tint multiplies it by
    /// `1 + (u - 0.5) * variation` for a stream draw `u`.
    pub base_color: Rgb,
    /// Colour variation amount, `0.0..=1.0`. `0.0` makes every tint
    /// exactly `base_color`.
    pub variation: f64,
    /// Camera-facing blend, `0.0..=1.0`: `0.0` aims dab up along the
    /// world-up reference tangent, `1.0` aims it fully toward the
    /// camera (the studied recipe's behaviour).
    pub facing: f64,
}

/// A camera: where it sits, and which way it looks (the direction is
/// only a fallback for a dab coincident with the camera position, and
/// for nothing else; it must be non-zero and finite).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    pub direction: Vec3,
}

/// One dab placement, as data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dab {
    /// Index of the surface face this dab lies on.
    pub face: u32,
    /// World-space position on the face.
    pub position: Vec3,
    /// Orientation as a unit quaternion `(x, y, z, w)`, sign
    /// canonicalised (`w > 0`, or `w == 0` and the first non-zero of
    /// `x, y, z` positive) so equal rotations serialise identically.
    pub orientation: Quat,
    /// The same rotation as XYZ-order Euler angles (radians), for
    /// consumers whose transport is Euler (e.g. Blender attributes).
    pub euler_xyz: [f64; 3],
    /// Uniform scale of the dab patch.
    pub scale: f64,
    /// Per-dab colour tint (base colour times the variation draw).
    pub tint: Rgb,
}

/// Named refusal rules for [`scatter`]. Every variant is a contract:
/// the input named by the variant never produces output.
#[derive(Debug, Clone, PartialEq)]
pub enum ScatterError {
    /// The surface has no faces at all.
    EmptySurface,
    /// Every face is degenerate: total live area is zero.
    ZeroArea,
    /// A coordinate or vector that must be finite (and, for the
    /// camera direction, non-zero) is not. The payload names which.
    NonFiniteInput(&'static str),
    /// Density is negative or non-finite.
    InvalidDensity,
    /// Scale range is non-finite, non-positive, or inverted.
    InvalidScaleRange,
    /// Variation is outside `0.0..=1.0` or non-finite.
    InvalidVariation,
    /// Facing is outside `0.0..=1.0` or non-finite.
    InvalidFacing,
    /// The requested dab count exceeds [`MAX_DABS`]; payload is the
    /// requested count (saturated at `u64::MAX` on overflow).
    OutputTooLarge(u64),
}

impl fmt::Display for ScatterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScatterError::EmptySurface => write!(f, "empty surface: no faces"),
            ScatterError::ZeroArea => {
                write!(f, "zero area: every face is degenerate")
            }
            ScatterError::NonFiniteInput(what) => {
                write!(f, "non-finite input: {what}")
            }
            ScatterError::InvalidDensity => {
                write!(f, "invalid density: negative or non-finite")
            }
            ScatterError::InvalidScaleRange => {
                write!(
                    f,
                    "invalid scale range: non-finite, non-positive, or inverted"
                )
            }
            ScatterError::InvalidVariation => {
                write!(f, "invalid variation: outside 0.0..=1.0 or non-finite")
            }
            ScatterError::InvalidFacing => {
                write!(f, "invalid facing: outside 0.0..=1.0 or non-finite")
            }
            ScatterError::OutputTooLarge(n) => {
                write!(f, "output too large: {n} dabs requested, cap is {MAX_DABS}")
            }
        }
    }
}

impl std::error::Error for ScatterError {}

/// SplitMix64: a small, fast, fully deterministic stream. Chosen so
/// the variation draws are reproducible on any platform from the
/// seed alone (no dependence on a std or OS entropy source).
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        SplitMix64 { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform draw in `0.0..1.0` (53-bit mantissa draw).
    fn next_f64(&mut self) -> f64 {
        const TWO_POW_NEG_53: f64 = 1.0 / 9_007_199_254_740_992.0;
        (self.next_u64() >> 11) as f64 * TWO_POW_NEG_53
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

fn finite3(v: Vec3) -> bool {
    v.iter().all(|c| c.is_finite())
}

/// The tangent direction in the plane perpendicular to `n` that lies
/// closest to `dir`: `dir` projected onto the plane and normalised.
/// When `dir` is (near-)parallel to `n`, a deterministic fallback
/// axis is used (the world axis least aligned with `n`), so the
/// result is always a finite unit vector.
fn tangent_toward(n: Vec3, dir: Vec3) -> Vec3 {
    let t = sub(dir, scale(n, dot(dir, n)));
    if length(t) > LEN_EPS {
        return scale(t, 1.0 / length(t));
    }
    // Fallback: pick the world axis least aligned with n.
    let axes: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut best = axes[0];
    let mut best_align = f64::MAX;
    for axis in axes {
        let align = dot(axis, n).abs();
        if align < best_align {
            best_align = align;
            best = axis;
        }
    }
    let t = sub(best, scale(n, dot(best, n)));
    scale(t, 1.0 / length(t))
}

/// Build the dab orientation for a point on a face with unit normal
/// `n`, per the crate conventions (see the module docs).
fn orientation(n: Vec3, point: Vec3, camera: &Camera, facing: f64) -> Quat {
    // Direction from the dab to the camera. A dab coincident with
    // the camera position falls back to the reversed view direction
    // (the camera looks at the dab from where it faces).
    let to_cam = sub(camera.position, point);
    let view_dir = if length(to_cam) > LEN_EPS {
        scale(to_cam, 1.0 / length(to_cam))
    } else {
        scale(camera.direction, -1.0 / length(camera.direction))
    };
    let t_cam = tangent_toward(n, view_dir);
    let t = if facing <= 0.0 {
        tangent_toward(n, [0.0, 1.0, 0.0])
    } else if facing >= 1.0 {
        t_cam
    } else {
        let t_ref = tangent_toward(n, [0.0, 1.0, 0.0]);
        let blend = add(scale(t_ref, 1.0 - facing), scale(t_cam, facing));
        if length(blend) > LEN_EPS {
            scale(blend, 1.0 / length(blend))
        } else {
            // Reference and camera tangents are opposed: the camera
            // side wins by rule.
            t_cam
        }
    };
    let z = n;
    let y = t;
    let x = cross(y, z);
    quat_from_basis(x, y, z)
}

/// Quaternion from an orthonormal basis (the basis vectors are the
/// images of the local X, Y, Z axes), sign-canonicalised.
fn quat_from_basis(x: Vec3, y: Vec3, z: Vec3) -> Quat {
    // Rotation matrix with columns x, y, z.
    let (m00, m01, m02) = (x[0], y[0], z[0]);
    let (m10, m11, m12) = (x[1], y[1], z[1]);
    let (m20, m21, m22) = (x[2], y[2], z[2]);
    let trace = m00 + m11 + m22;
    let mut q: Quat;
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        q = [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s];
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        q = [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s];
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        q = [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s];
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        q = [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s];
    }
    // Normalise away rounding, then canonicalise the sign.
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    q = [q[0] / l, q[1] / l, q[2] / l, q[3] / l];
    let flip = q[3] < 0.0
        || (q[3] == 0.0
            && (q[0] < 0.0 || (q[0] == 0.0 && (q[1] < 0.0 || (q[1] == 0.0 && q[2] < 0.0)))));
    if flip {
        q = [-q[0], -q[1], -q[2], -q[3]];
    }
    q
}

/// XYZ-order Euler angles (radians) for a unit quaternion, matching
/// the convention `R = Rz * Ry * Rx` (the order Blender applies for
/// its default `'XYZ'` Euler mode).
pub fn quat_to_euler_xyz(q: Quat) -> [f64; 3] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    // Matrix elements needed for the extraction.
    let m00 = 1.0 - 2.0 * (y * y + z * z);
    let m10 = 2.0 * (x * y + z * w);
    let m20 = 2.0 * (x * z - y * w);
    let m21 = 2.0 * (y * z + x * w);
    let m22 = 1.0 - 2.0 * (x * x + y * y);
    let ey = (-m20).clamp(-1.0, 1.0).asin();
    let (ex, ez) = if m20.abs() < 1.0 - 1e-12 {
        (m21.atan2(m22), m10.atan2(m00))
    } else {
        // Gimbal lock: fold the remaining freedom into X, Z = 0.
        let m01 = 2.0 * (x * y - z * w);
        let m11 = 1.0 - 2.0 * (x * x + z * z);
        (m01.atan2(m11), 0.0)
    };
    [ex, ey, ez]
}

/// Rotate vector `v` by unit quaternion `q`.
pub fn quat_rotate(q: Quat, v: Vec3) -> Vec3 {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    // v + 2 * cross(q.xyz, cross(q.xyz, v) + w * v)
    let u = [x, y, z];
    let inner = add(cross(u, v), scale(v, w));
    add(v, scale(cross(u, inner), 2.0))
}

/// Scatter dabs over `surface` as seen from `camera`, under
/// `params`. See the module docs for the recipe and conventions, and
/// [`ScatterError`] for the named refusal rules.
pub fn scatter(
    surface: &[Triangle],
    camera: &Camera,
    params: &Params,
) -> Result<Vec<Dab>, ScatterError> {
    // --- Structural validation (refusals by name) ---
    if surface.is_empty() {
        return Err(ScatterError::EmptySurface);
    }
    for tri in surface {
        if !finite3(tri.a) || !finite3(tri.b) || !finite3(tri.c) {
            return Err(ScatterError::NonFiniteInput("surface vertex"));
        }
    }
    if !finite3(camera.position) {
        return Err(ScatterError::NonFiniteInput("camera position"));
    }
    if !finite3(camera.direction) || length(camera.direction) <= LEN_EPS {
        return Err(ScatterError::NonFiniteInput("camera direction"));
    }
    if !params.density.is_finite() || params.density < 0.0 {
        return Err(ScatterError::InvalidDensity);
    }
    if !params.scale_min.is_finite()
        || !params.scale_max.is_finite()
        || params.scale_min <= 0.0
        || params.scale_max < params.scale_min
    {
        return Err(ScatterError::InvalidScaleRange);
    }
    if !finite3(params.base_color) {
        return Err(ScatterError::NonFiniteInput("base color"));
    }
    if !params.variation.is_finite() || !(0.0..=1.0).contains(&params.variation) {
        return Err(ScatterError::InvalidVariation);
    }
    if !params.facing.is_finite() || !(0.0..=1.0).contains(&params.facing) {
        return Err(ScatterError::InvalidFacing);
    }

    // --- Live faces and total area ---
    let areas: Vec<f64> = surface.iter().map(Triangle::area).collect();
    let total_area: f64 = areas.iter().filter(|a| **a > AREA_EPS).sum();
    if total_area <= 0.0 {
        return Err(ScatterError::ZeroArea);
    }

    // --- Named empty result: zero density on a valid surface ---
    if params.density == 0.0 {
        return Ok(Vec::new());
    }

    // --- Dab count: area apportionment, bounded ---
    let wanted = params.density * total_area;
    if !wanted.is_finite() || wanted > MAX_DABS as f64 {
        let n = if wanted.is_finite() && wanted < u64::MAX as f64 {
            wanted as u64
        } else {
            u64::MAX
        };
        return Err(ScatterError::OutputTooLarge(n));
    }
    let target = wanted.round() as u64;
    let mut counts: Vec<u64> = vec![0; surface.len()];
    let mut fracs: Vec<(usize, f64)> = Vec::new();
    let mut assigned: u64 = 0;
    for (i, area) in areas.iter().enumerate() {
        if *area <= AREA_EPS {
            continue;
        }
        let exact = params.density * area;
        let base = exact.floor() as u64;
        counts[i] = base;
        assigned += base;
        fracs.push((i, exact - base as f64));
    }
    // Largest remainder first; ties break to the lower face index so
    // the apportionment is a pure function of the inputs.
    fracs.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    let mut remainder = target - assigned;
    for (i, _) in &fracs {
        if remainder == 0 {
            break;
        }
        counts[*i] += 1;
        remainder -= 1;
    }

    // --- Sampling: one seeded stream, fixed draw order per dab ---
    // Per dab: r1, r2 (barycentric), then scale draw, then tint draw.
    let mut rng = SplitMix64::new(params.seed);
    let mut dabs: Vec<Dab> = Vec::with_capacity(target as usize);
    for (i, tri) in surface.iter().enumerate() {
        let count = counts[i];
        if count == 0 {
            continue;
        }
        // A live face always has a normal (area > AREA_EPS).
        let n = tri.normal().expect("live face has a normal");
        for _ in 0..count {
            let r1 = rng.next_f64();
            let r2 = rng.next_f64();
            let su = r1.sqrt();
            let w0 = 1.0 - su;
            let w1 = su * (1.0 - r2);
            let w2 = su * r2;
            let position = add(add(scale(tri.a, w0), scale(tri.b, w1)), scale(tri.c, w2));
            let scale_draw = rng.next_f64();
            let dab_scale = params.scale_min + (params.scale_max - params.scale_min) * scale_draw;
            let tint_draw = rng.next_f64();
            let mult = 1.0 + (tint_draw - 0.5) * params.variation;
            let tint = [
                (params.base_color[0] * mult).clamp(0.0, 1.0),
                (params.base_color[1] * mult).clamp(0.0, 1.0),
                (params.base_color[2] * mult).clamp(0.0, 1.0),
            ];
            let q = orientation(n, position, camera, params.facing);
            dabs.push(Dab {
                face: i as u32,
                position,
                orientation: q,
                euler_xyz: quat_to_euler_xyz(q),
                scale: dab_scale,
                tint,
            });
        }
    }
    Ok(dabs)
}

/// Serialise placements as canonical JSON: fixed key order, fixed
/// six-decimal floats, `-0.0` normalised to `0.0`. Two runs over the
/// same placements produce byte-identical text.
pub fn to_json(dabs: &[Dab]) -> String {
    let mut out = String::from("[\n");
    for (i, d) in dabs.iter().enumerate() {
        out.push_str(&format!(
            "{{\"face\":{},\"position\":[{}],\"orientation\":[{}],\"euler\":[{}],\"scale\":{},\"tint\":[{}]}}",
            d.face,
            fmt3(d.position),
            fmt4(d.orientation),
            fmt3(d.euler_xyz),
            fmt_f64(d.scale),
            fmt3(d.tint),
        ));
        if i + 1 < dabs.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("]\n");
    out
}

fn fmt_f64(v: f64) -> String {
    let v = if v == 0.0 { 0.0 } else { v }; // normalise -0.0
    format!("{v:.6}")
}

fn fmt3(v: [f64; 3]) -> String {
    format!("{},{},{}", fmt_f64(v[0]), fmt_f64(v[1]), fmt_f64(v[2]))
}

fn fmt4(v: [f64; 4]) -> String {
    format!(
        "{},{},{},{}",
        fmt_f64(v[0]),
        fmt_f64(v[1]),
        fmt_f64(v[2]),
        fmt_f64(v[3])
    )
}

/// The deterministic fixture surface used by the tests and the
/// reference consumer: a 4x4-cell grid over `[-1, 1]^2` displaced by
/// a fixed height function, triangulated with consistent winding.
/// Shared by construction so the crate and the consumer can never
/// disagree about the fixture.
pub fn fixture_surface() -> Vec<Triangle> {
    fn height(x: f64, y: f64) -> f64 {
        0.18 * (1.8 * x).sin() * (1.4 * y).cos() + 0.05 * x
    }
    let cells = 4usize;
    let verts: Vec<Vec3> = (0..=cells)
        .flat_map(|iy| {
            (0..=cells).map(move |ix| {
                let x = -1.0 + 2.0 * ix as f64 / cells as f64;
                let y = -1.0 + 2.0 * iy as f64 / cells as f64;
                [x, y, height(x, y)]
            })
        })
        .collect();
    let idx = |ix: usize, iy: usize| iy * (cells + 1) + ix;
    let mut tris = Vec::new();
    for iy in 0..cells {
        for ix in 0..cells {
            let v00 = verts[idx(ix, iy)];
            let v10 = verts[idx(ix + 1, iy)];
            let v01 = verts[idx(ix, iy + 1)];
            let v11 = verts[idx(ix + 1, iy + 1)];
            tris.push(Triangle {
                a: v00,
                b: v10,
                c: v11,
            });
            tris.push(Triangle {
                a: v00,
                b: v11,
                c: v01,
            });
        }
    }
    tris
}

/// Write a surface as a minimal OBJ (vertices + triangular faces),
/// six-decimal fixed formatting.
pub fn surface_to_obj(surface: &[Triangle]) -> String {
    let mut out = String::new();
    for tri in surface {
        for v in [tri.a, tri.b, tri.c] {
            out.push_str(&format!(
                "v {} {} {}\n",
                fmt_f64(v[0]),
                fmt_f64(v[1]),
                fmt_f64(v[2])
            ));
        }
    }
    for i in 0..surface.len() {
        let base = i * 3 + 1;
        out.push_str(&format!("f {} {} {}\n", base, base + 1, base + 2));
    }
    out
}

/// Parse the OBJ subset this crate writes and consumes: `v x y z`
/// vertex lines and `f a b c ...` face lines (1-based indices,
/// optional `/...` suffixes ignored; faces with more than three
/// vertices are fan-triangulated in order). Anything else is
/// ignored. Malformed numbers or indices are an error, never a
/// silent skip.
pub fn surface_from_obj(text: &str) -> Result<Vec<Triangle>, String> {
    let mut verts: Vec<Vec3> = Vec::new();
    let mut tris: Vec<Triangle> = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let mut coords = [0.0f64; 3];
                for c in &mut coords {
                    let tok = parts
                        .next()
                        .ok_or_else(|| format!("line {}: short vertex", line_no + 1))?;
                    *c = tok
                        .parse::<f64>()
                        .map_err(|_| format!("line {}: bad vertex number", line_no + 1))?;
                }
                verts.push(coords);
            }
            Some("f") => {
                let mut idxs: Vec<usize> = Vec::new();
                for tok in parts {
                    let head = tok.split('/').next().unwrap_or("");
                    let n: i64 = head
                        .parse()
                        .map_err(|_| format!("line {}: bad face index", line_no + 1))?;
                    if n < 1 || n as usize > verts.len() {
                        return Err(format!("line {}: face index out of range", line_no + 1));
                    }
                    idxs.push((n - 1) as usize);
                }
                if idxs.len() < 3 {
                    return Err(format!("line {}: face with <3 vertices", line_no + 1));
                }
                for k in 1..idxs.len() - 1 {
                    tris.push(Triangle {
                        a: verts[idxs[0]],
                        b: verts[idxs[k]],
                        c: verts[idxs[k + 1]],
                    });
                }
            }
            _ => {}
        }
    }
    Ok(tris)
}
