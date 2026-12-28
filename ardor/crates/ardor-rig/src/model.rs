//! The `estate-rig/1` model types (ITEM7-SPEC §1, §4).
//!
//! One JSON document: a `format: "estate-rig/1"` marker,
//! `version: 1`, parameters, atlas textures, flat parts
//! composited back-to-front by `order`, deformers, physics,
//! expressions, motions and loops. The shape mirrors iki's
//! `.iki` v1 contract (read firsthand from iki
//! `packages/format/src/types.ts`, `parameters.ts`,
//! `animations.ts`); the versioning is the estate's own.
//!
//! Serialisation is the writer: field order is fixed by these
//! struct definitions, optional fields are omitted when absent,
//! and a validated model survives load -> save -> load
//! byte-identically (the round-trip gate).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The format marker this crate writes and accepts.
pub const FORMAT: &str = "estate-rig/1";
/// The format version.
pub const VERSION: u32 = 1;
/// The longest label a `generator` field may hold.
pub const GENERATOR_LABEL_MAX: usize = 128;
/// Seconds an absent fade stands for (upstream
/// `DEFAULT_FADE_SECONDS`); a one-shot clip's effective fades
/// are capped at half its duration.
pub const DEFAULT_FADE_SECONDS: f64 = 0.4;
/// The default loop's group name; `motions` may not use it.
pub const DEFAULT_LOOP: &str = "Idle";

/// A complete estate-rig/1 model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generator: Option<Generator>,
    pub canvas: Canvas,
    pub parameters: Vec<Parameter>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<Texture>,
    pub parts: Vec<Part>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deformers: Vec<Deformer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub physics: Vec<Physics>,
    #[serde(default, rename = "physicsChains", skip_serializing_if = "Vec::is_empty")]
    pub physics_chains: Vec<PhysicsChain>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expressions: Vec<Expression>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub motions: BTreeMap<String, Vec<MotionClip>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub loops: BTreeMap<String, Vec<MotionClip>>,
}

impl Model {
    /// Parse a model from JSON text. Structural errors come back
    /// as a refusal string; call [`crate::validate`] for the
    /// format rules.
    pub fn from_json(text: &str) -> Result<Model, String> {
        serde_json::from_str(text).map_err(|e| format!("model: malformed JSON: {e}"))
    }

    /// Serialise (the writer). Deterministic: fixed field order,
    /// sorted map keys (BTreeMap), no timestamps.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a model value always serialises")
    }

    pub fn parameter(&self, id: &str) -> Option<&Parameter> {
        self.parameters.iter().find(|p| p.id == id)
    }

    pub fn part(&self, id: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.id == id)
    }

    pub fn deformer(&self, id: &str) -> Option<&Deformer> {
        self.deformers.iter().find(|d| d.id == id)
    }

    /// Ids a physics rig outputs (its output parameter may not
    /// key an occlusion, and no input may equal it).
    pub fn physics_outputs(&self) -> Vec<&str> {
        self.physics
            .iter()
            .map(|r| r.output.parameter.as_str())
            .chain(
                self.physics_chains
                    .iter()
                    .flat_map(|c| c.segments.iter().map(|s| s.output.parameter.as_str())),
            )
            .collect()
    }
}

/// What generated a model: written once, kept through load/save.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Generator {
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
}

/// The logical canvas, model-space units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    pub width: f64,
    pub height: f64,
}

/// A controllable knob.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

/// An atlas page: v1 accepts `data:image/` URIs only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    pub source: String,
}

/// A sub-rectangle of an atlas page, normalised UV, top-left
/// origin.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UvRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A triangle mesh in part-local ±0.5 unit space; UVs are
/// atlas-normalised 0..1, top-left origin, no flip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub vertices: Vec<f64>,
    pub uvs: Vec<f64>,
    pub indices: Vec<u32>,
}

/// One authored pose within a 1D warp: the parameter's own-range
/// value, and per-vertex deltas added to the rest mesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keyform {
    pub value: f64,
    pub offsets: Vec<f64>,
}

/// A per-vertex warp driven by one parameter. At runtime the
/// value is clamped to the first/last keyform and lerped
/// between neighbours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warp {
    pub parameter: String,
    pub keyforms: Vec<Keyform>,
}

/// One cell of a 2D warp lattice: per-point deltas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keyform2d {
    pub offsets: Vec<f64>,
}

/// A warp keyed on two parameters: `keyforms2d` has
/// `values_x.len() * values_y.len()` cells, cell (i, j) at
/// index `j * values_x.len() + i`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warp2d {
    pub parameter: String,
    #[serde(rename = "parameterY")]
    pub parameter_y: String,
    #[serde(rename = "valuesX")]
    pub values_x: Vec<f64>,
    #[serde(rename = "valuesY")]
    pub values_y: Vec<f64>,
    #[serde(rename = "keyforms2d")]
    pub keyforms2d: Vec<Keyform2d>,
}

/// Which channel of a transform a binding drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    TranslateX,
    TranslateY,
    Rotate,
    ScaleX,
    ScaleY,
    Opacity,
}

/// Matrix-only subset of [`Channel`] (a matrix cannot represent
/// opacity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatrixChannel {
    TranslateX,
    TranslateY,
    Rotate,
    ScaleX,
    ScaleY,
}

/// A linear mapping from one parameter onto a transform
/// channel: the value is normalised 0..1 across [min, max],
/// mapped to [from, to]; summed onto the base transform for
/// translate/rotate/scale, multiplied for opacity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    pub parameter: String,
    pub channel: Channel,
    pub from: f64,
    pub to: f64,
}

/// A deformer binding: matrix channels only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeformerBinding {
    pub parameter: String,
    pub channel: MatrixChannel,
    pub from: f64,
    pub to: f64,
}

/// A base transform in model space (origin at canvas centre,
/// +y up; rotation degrees, counter-clockwise positive).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(rename = "scaleX", default, skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f64>,
    #[serde(rename = "scaleY", default, skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
}

/// A part's texture reference: atlas index + UV rect (the rect
/// drives implicit-quad parts; mesh parts carry per-vertex UVs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartTexture {
    pub index: usize,
    pub uv: UvRect,
}

/// A clipping mask set: the part renders only inside the union
/// of the mask parts' alpha coverage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub masks: Vec<String>,
}

/// One stop of an occlusion: the hide amount at a value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcclusionStop {
    pub value: f64,
    pub amount: f64,
}

/// How far a part is hidden behind other parts, keyed on one
/// parameter. Coverage = an occluder's drawn alpha >= 0.5.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Occlusion {
    pub by: Vec<String>,
    pub parameter: String,
    pub stops: Vec<OcclusionStop>,
}

/// One drawable piece of the character.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub id: String,
    /// RGBA 0..1; a tint multiplier when textured.
    pub color: [f64; 4],
    pub width: f64,
    pub height: f64,
    pub transform: Transform,
    /// Paint order; lower draws first.
    pub order: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<Binding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<PartTexture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deformer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<Mesh>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warps: Vec<Warp>,
    #[serde(default, rename = "warp2d", skip_serializing_if = "Option::is_none")]
    pub warp2d: Option<Warp2d>,
    #[serde(default, rename = "warps2d", skip_serializing_if = "Vec::is_empty")]
    pub warps2d: Vec<Warp2d>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<Clip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occlusion: Option<Occlusion>,
}

impl Part {
    /// Every 2D warp of the part, `warp2d` first, then
    /// `warps2d` (the upstream accessor's order).
    pub fn warps2d_all(&self) -> Vec<&Warp2d> {
        let mut out: Vec<&Warp2d> = Vec::new();
        if let Some(w) = &self.warp2d {
            out.push(w);
        }
        out.extend(self.warps2d.iter());
        out
    }
}

/// A pivot point in model space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pivot {
    pub x: f64,
    pub y: f64,
}

/// A 2D control-point grid in model space: `(cols+1)*(rows+1)`
/// points, row-major. The REST grid must be a regular
/// axis-aligned lattice: column 0 smallest x, x strictly
/// increasing; row 0 largest y (top), y strictly decreasing;
/// nonzero cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WarpGrid {
    pub cols: u32,
    pub rows: u32,
    pub points: Vec<f64>,
}

/// A deformer node: a matrix deformer (`kind` absent or
/// `"matrix"`) or a warp deformer (`kind: "warp"`). One flat
/// struct with the kind-tagged field sets, matching the JSON
/// contract; the validator enforces which fields each kind may
/// carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deformer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    // Matrix-deformer fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<Pivot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<DeformerBinding>,
    // Warp-deformer fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<WarpGrid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warps: Vec<Warp>,
    #[serde(default, rename = "warp2d", skip_serializing_if = "Option::is_none")]
    pub warp2d: Option<Warp2d>,
}

impl Deformer {
    pub fn is_warp(&self) -> bool {
        self.kind.as_deref() == Some("warp")
    }
}

/// One driver of a physics rig.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicsInput {
    pub parameter: String,
    pub weight: f64,
    /// `follow` (also when absent) or `lag`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

/// A physics rig's driven parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicsOutput {
    pub parameter: String,
    pub scale: f64,
}

/// A 1D spring-mass-damper secondary-motion rig. Carries
/// `input` XOR `inputs`, exactly one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Physics {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<PhysicsInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Vec<PhysicsInput>>,
    pub output: PhysicsOutput,
    pub mass: f64,
    pub stiffness: f64,
    pub damping: f64,
}

impl Physics {
    /// Every input, whichever form the rig declares (the
    /// upstream accessor's contract).
    pub fn inputs_all(&self) -> Vec<&PhysicsInput> {
        match (&self.input, &self.inputs) {
            (_, Some(list)) => list.iter().collect(),
            (Some(one), None) => vec![one],
            _ => Vec::new(),
        }
    }
}

/// One segment of a physics chain; its output receives the
/// angular displacement from rest, in degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicsChainSegment {
    pub output: PhysicsOutput,
    #[serde(rename = "restAngle", default, skip_serializing_if = "Option::is_none")]
    pub rest_angle: Option<f64>,
    pub mass: f64,
    pub stiffness: f64,
    pub damping: f64,
}

/// A multi-segment angular-pendulum chain rig, root -> tip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicsChain {
    pub id: String,
    #[serde(rename = "anchorDeformer")]
    pub anchor_deformer: String,
    pub gravity: Gravity,
    pub segments: Vec<PhysicsChainSegment>,
}

/// World gravity for a physics chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gravity {
    /// Downward direction in degrees (-90 = straight down in
    /// +y-up space).
    pub angle: f64,
    pub strength: f64,
}

/// One parameter an expression drives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExpressionParameter {
    pub parameter: String,
    pub value: f64,
    /// `add` (absent = add) | `multiply` | `overwrite`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<String>,
}

/// A named, held parameter pose a host plays by id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Expression {
    pub id: String,
    /// Non-blank; the semantic layer a host's picker chooses by.
    pub description: String,
    #[serde(rename = "fadeIn", default, skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<f64>,
    #[serde(rename = "fadeOut", default, skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<f64>,
    pub parameters: Vec<ExpressionParameter>,
}

/// One animated parameter of a clip: `[t, value]` keys,
/// strictly increasing inside [0, duration].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub parameter: String,
    pub keys: Vec<[f64; 2]>,
    /// `smooth` (absent = smooth) | `linear`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpolation: Option<String>,
}

/// One clip in a motion or loop group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionClip {
    /// Non-blank.
    pub description: String,
    pub duration: f64,
    #[serde(rename = "fadeIn", default, skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<f64>,
    #[serde(rename = "fadeOut", default, skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<f64>,
    pub curves: Vec<Curve>,
}

/// The recommended standard parameter ids (iki's
/// `StandardParameter` set, read firsthand from
/// `packages/format/src/parameters.ts`): the Cubism-standard
/// vocabulary `estate-faceparams/1` already emits. Left/Right
/// name the CHARACTER's side.
pub const STANDARD_PARAMETERS: &[&str] = &[
    "ParamMouthOpenY",
    "ParamMouthForm",
    "ParamMouthWidth",
    "ParamMouthX",
    "ParamMouthCorner",
    "ParamEyeLOpen",
    "ParamEyeROpen",
    "ParamEyeLSmile",
    "ParamEyeRSmile",
    "ParamEyeLForm",
    "ParamEyeRForm",
    "ParamEyeBallX",
    "ParamEyeBallY",
    "ParamAngleX",
    "ParamAngleY",
    "ParamAngleZ",
    "ParamBodyAngleX",
    "ParamBodyAngleY",
    "ParamBodyAngleZ",
    "ParamBreath",
    "ParamAmbientSway",
    "ParamBrowLY",
    "ParamBrowRY",
    "ParamBrowLAngle",
    "ParamBrowRAngle",
    "ParamCheek",
    "ParamHairSwayX",
    "ParamHairSwayZ",
    "ParamHairBackSway",
    "ParamHairBackWave",
    "ParamHairBackLift",
    "ParamHairFrontLift",
    "ParamHairFrontLiftB",
    "ParamHairSideWave",
    "ParamHairSideLift",
    "ParamArmL",
    "ParamArmR",
    "ParamElbowL",
    "ParamElbowR",
    "ParamArmPoseL",
    "ParamArmPoseR",
    "ParamArmPoseAngleL",
    "ParamArmPoseAngleR",
];
