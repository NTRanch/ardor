//! # falloff — the accumulation field
//!
//! A clean-room estate primitive adapted from ONE idea in the
//! tranche-2 #41 coating add-on (which itself stays reference-only):
//! the Empty-anchored, noise-modulated coverage falloff. As measured
//! in the original Geometry Nodes group, a point's coating radius is
//!
//! ```text
//! d         = |point − anchor|
//! f         = (1 − F) · d + F · (noise(point) + offset)
//! g         = max(width − f, 0)          (greater-than gate × value)
//! radius    = max_thickness · curve(g)
//! ```
//!
//! with F = 0.4583333, offset = 0.4, max_thickness = 0.04 in the
//! studied file. This crate generalizes that chain into a medium-
//! neutral FIELD: per surface point it emits `coverage` (the shaped
//! falloff, in [0, 1]) and `thickness` (coverage × max_thickness) AS
//! DATA. A Geometry Nodes graph, a shader, or a sprite baker consumes
//! the field; the crate knows nothing about any of them.
//!
//! Differences from the original, by design: the noise is a seeded
//! estate value-noise fBm (Blender's hash noise is unseedable and
//! Blender-only, so no field built on it could be reproduced outside
//! Blender); the anchor is a point plus an explicit `width` (the
//! original smuggled width in as the driver Empty's scale); every
//! parameter is a named input (the original poked node defaults by
//! name from its panel).
//!
//! Determinism: integer lattice hashing and fixed-order `f32`
//! arithmetic only. Same inputs → byte-identical field, on any host.

#![forbid(unsafe_code)]

pub mod curve;
pub mod format;
pub mod noise;

pub use curve::{Curve, CurveError};

/// Hard bound on surface points per field computation.
pub const POINTS_MAX: usize = 1_000_000;
/// A normal shorter than this is degenerate (no direction to carry).
pub const NORMAL_LEN_MIN: f32 = 1e-6;

/// One surface sample: a position and its (unit) normal. Normals are
/// validated and carried as part of the surface contract; the studied
/// falloff chain does not use them, and neither does this field —
/// they exist so consumers receive the full surface description from
/// one source. (A normal-bias term is future work, not silent scope.)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfacePoint {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

/// A validated surface: non-empty, bounded, all values finite,
/// all normals non-degenerate.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    points: Vec<SurfacePoint>,
}

/// Noise parameters, in the shape of the studied Noise Texture node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseParams {
    pub seed: u64,
    /// Position multiplier before sampling (studied: 4.0).
    pub scale: f32,
    /// Float octave count; the last octave is fraction-weighted
    /// (studied: 4.5).
    pub detail: f32,
    /// Per-octave amplitude persistence (studied: 0.36666667).
    pub roughness: f32,
    /// Per-octave frequency gain (studied: 2.0).
    pub lacunarity: f32,
}

/// The full parameter surface of the field — every control the
/// original buried in node defaults, named.
#[derive(Debug, Clone, PartialEq)]
pub struct FalloffParams {
    /// Anchor point the falloff is measured from.
    pub anchor: [f32; 3],
    /// Reach of the falloff: the value the combined distance+noise
    /// field is subtracted from (the original's Empty scale).
    pub width: f32,
    /// Blend between raw distance and the noise term, in [0, 1]
    /// (studied: 0.45833334).
    pub mix_factor: f32,
    /// Constant added to the noise before blending (studied: 0.4).
    pub noise_offset: f32,
    pub noise: NoiseParams,
    /// Shaping curve applied to the gated falloff.
    pub curve: Curve,
    /// Thickness at full coverage (studied: 0.04).
    pub max_thickness: f32,
}

/// One field sample: accumulation strength and shell thickness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldPoint {
    pub coverage: f32,
    pub thickness: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FalloffError {
    EmptySurface,
    SurfaceTooLarge { points: usize },
    NonFinitePosition { index: usize },
    NonFiniteNormal { index: usize },
    DegenerateNormal { index: usize },
    NonFiniteAnchor,
    NonFiniteWidth,
    MixFactorOutOfRange,
    NonFiniteNoiseOffset,
    InvalidNoiseScale,
    InvalidNoiseDetail,
    InvalidRoughness,
    InvalidLacunarity,
    InvalidMaxThickness,
    Curve(CurveError),
}

impl std::fmt::Display for FalloffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptySurface => write!(f, "surface has no points"),
            Self::SurfaceTooLarge { points } => {
                write!(f, "surface has {points} points, max is {POINTS_MAX}")
            }
            Self::NonFinitePosition { index } => {
                write!(f, "surface point {index} has a non-finite position")
            }
            Self::NonFiniteNormal { index } => {
                write!(f, "surface point {index} has a non-finite normal")
            }
            Self::DegenerateNormal { index } => {
                write!(f, "surface point {index} has a near-zero normal")
            }
            Self::NonFiniteAnchor => write!(f, "anchor is not finite"),
            Self::NonFiniteWidth => write!(f, "width is not finite"),
            Self::MixFactorOutOfRange => write!(f, "mix_factor is outside [0, 1] or not finite"),
            Self::NonFiniteNoiseOffset => write!(f, "noise_offset is not finite"),
            Self::InvalidNoiseScale => write!(f, "noise scale must be finite and > 0"),
            Self::InvalidNoiseDetail => {
                write!(f, "noise detail must be in [0, {}]", noise::DETAIL_MAX)
            }
            Self::InvalidRoughness => write!(f, "noise roughness must be in [0, 1]"),
            Self::InvalidLacunarity => write!(f, "noise lacunarity must be finite and > 0"),
            Self::InvalidMaxThickness => write!(f, "max_thickness must be finite and >= 0"),
            Self::Curve(e) => write!(f, "curve: {e:?}"),
        }
    }
}

impl std::error::Error for FalloffError {}

impl From<CurveError> for FalloffError {
    fn from(e: CurveError) -> Self {
        Self::Curve(e)
    }
}

impl Surface {
    /// Validate and take ownership of a surface point set.
    pub fn new(points: Vec<SurfacePoint>) -> Result<Self, FalloffError> {
        if points.is_empty() {
            return Err(FalloffError::EmptySurface);
        }
        if points.len() > POINTS_MAX {
            return Err(FalloffError::SurfaceTooLarge {
                points: points.len(),
            });
        }
        for (index, p) in points.iter().enumerate() {
            if !p.position.iter().all(|c| c.is_finite()) {
                return Err(FalloffError::NonFinitePosition { index });
            }
            if !p.normal.iter().all(|c| c.is_finite()) {
                return Err(FalloffError::NonFiniteNormal { index });
            }
            let len_sq =
                p.normal[0] * p.normal[0] + p.normal[1] * p.normal[1] + p.normal[2] * p.normal[2];
            if len_sq < NORMAL_LEN_MIN * NORMAL_LEN_MIN {
                return Err(FalloffError::DegenerateNormal { index });
            }
        }
        Ok(Self { points })
    }

    pub fn points(&self) -> &[SurfacePoint] {
        &self.points
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
}

impl FalloffParams {
    /// Validate the parameter set. Called by `compute_field`;
    /// exposed so callers can fail before doing surface work.
    pub fn validate(&self) -> Result<(), FalloffError> {
        if !self.anchor.iter().all(|c| c.is_finite()) {
            return Err(FalloffError::NonFiniteAnchor);
        }
        if !self.width.is_finite() {
            return Err(FalloffError::NonFiniteWidth);
        }
        if !self.mix_factor.is_finite() || !(0.0..=1.0).contains(&self.mix_factor) {
            return Err(FalloffError::MixFactorOutOfRange);
        }
        if !self.noise_offset.is_finite() {
            return Err(FalloffError::NonFiniteNoiseOffset);
        }
        let n = &self.noise;
        if !n.scale.is_finite() || n.scale <= 0.0 {
            return Err(FalloffError::InvalidNoiseScale);
        }
        if !n.detail.is_finite() || !(0.0..=noise::DETAIL_MAX).contains(&n.detail) {
            return Err(FalloffError::InvalidNoiseDetail);
        }
        if !n.roughness.is_finite() || !(0.0..=1.0).contains(&n.roughness) {
            return Err(FalloffError::InvalidRoughness);
        }
        if !n.lacunarity.is_finite() || n.lacunarity <= 0.0 {
            return Err(FalloffError::InvalidLacunarity);
        }
        if !self.max_thickness.is_finite() || self.max_thickness < 0.0 {
            return Err(FalloffError::InvalidMaxThickness);
        }
        Ok(())
    }
}

/// Compute the accumulation field over `surface`.
///
/// Per point, in fixed order: distance to the anchor, estate fBm at
/// the scaled position, the distance/noise blend, the width gate
/// (`max(width − f, 0)`, with the original's greater-than semantics:
/// a value of exactly 0 stays 0), the shaping curve, and thickness
/// as coverage × max_thickness. Coverage is in [0, 1] because the
/// curve contract keeps it there; thickness is in [0, max_thickness].
/// No output is ever NaN for validated inputs.
pub fn compute_field(
    surface: &Surface,
    params: &FalloffParams,
) -> Result<Vec<FieldPoint>, FalloffError> {
    params.validate()?;
    let n = &params.noise;
    let distance_weight = 1.0 - params.mix_factor;
    let mut field = Vec::with_capacity(surface.len());
    for p in surface.points() {
        let dx = p.position[0] - params.anchor[0];
        let dy = p.position[1] - params.anchor[1];
        let dz = p.position[2] - params.anchor[2];
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let noise_value = noise::fbm(
            n.seed,
            [
                p.position[0] * n.scale,
                p.position[1] * n.scale,
                p.position[2] * n.scale,
            ],
            n.detail,
            n.roughness,
            n.lacunarity,
        );
        let blended =
            distance_weight * distance + params.mix_factor * (noise_value + params.noise_offset);
        let gated = {
            let s = params.width - blended;
            if s > 0.0 { s } else { 0.0 }
        };
        let coverage = params.curve.eval(gated);
        debug_assert!((0.0..=1.0).contains(&coverage));
        field.push(FieldPoint {
            coverage,
            thickness: coverage * params.max_thickness,
        });
    }
    Ok(field)
}
