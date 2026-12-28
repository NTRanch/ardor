//! OpenSeeFace protocol source (VTuber grill item 2, ardor leg):
//! decode OpenSeeFace UDP frames and map them to an
//! `estate-faceparams/1` take (the C4 parameter set) that an
//! author reviews and freezes into rig data. Ardor's surface for
//! this is authoring: cast/character state, keeper portraits and
//! the rig measurement instruments (group 13) already live here;
//! a captured performance becomes a take here, never a runtime
//! dependency (C4 doctrine: the take, not the camera, is the
//! artefact).
//!
//! Frame format (little-endian, packed, no padding, exactly
//! [`FRAME_BYTES`] bytes), verified against the sender source
//! (`facetracker.py` packet construction) and the receiver
//! (`Unity/OpenSee.cs`) in the OpenSeeFace clone of record — not
//! from a live capture; sender/receiver skew is the named
//! residual.
//!
//! | offset | field |
//! |---|---|
//! | 0 | f64 timestamp (s) |
//! | 8 | i32 face id |
//! | 12 | f32 image width, f32 image height |
//! | 20 | f32 eye-open right, f32 eye-open left (0..1, 1 = open) |
//! | 28 | u8 success (1 = 3D fit ok) |
//! | 29 | f32 PnP error |
//! | 33 | f32x4 quaternion (x, y, z, w) |
//! | 49 | f32x3 euler, raw (OpenCV `RQDecomp3x3` degrees; carried, never derived from — it wraps) |
//! | 61 | f32x3 translation |
//! | 73 | f32x68 landmark confidences |
//! | 345 | 68 2D points, each packed (y, x) — row then column, image coordinates; points 66/67 are the pupils |
//! | 889 | 70 3D points, each packed (x, -y, -z) — the sender negates y and z on the wire; the decoder restores sender space (x, y, z). Points 66/67 = pupil positions, 68/69 = eyeball centres |
//! | 1729 | f32x14 features (wire order in [`Features`]) |
//!
//! Eye-open wire order: `facetracker.py` packs `eye_blink[0]`
//! then `eye_blink[1]`, and `tracker.py` sets
//! `eye_blink[0] = 1 - clamp(-feature eye_r, 0..1)` (RIGHT) and
//! `eye_blink[1]` likewise from `eye_l` (LEFT). Both are
//! openness: 1 = open.
//!
//! Gaze (receiver, `OpenSee.cs`): right gaze direction is
//! `points3D[66] - points3D[68]`, left is
//! `points3D[67] - points3D[69]`.
//!
//! # The 14 features: raw measure + normalisation
//!
//! Raw measures (`tracker.py` `FeatureExtractor.update`, on the
//! 2D projection of the fitted 3D points; distances normalised
//! by `norm_distance_y` = mean nose-bridge segment length, or
//! `norm_distance_x` = mean jaw width, as noted):
//!
//! - `eye_l` / `eye_r`: after rotating the eye so its corner pair
//!   is level, the vertical gap between the upper-lid and
//!   lower-lid point means, over `norm_distance_y`.
//! - `eyebrow_steepness_l/r`: the brow line's angle (degrees)
//!   against the frame's mean alignment angle (eyes, jaw, nose);
//!   the left brow's sign is flipped by the sender.
//! - `eyebrow_updown_l/r`: (mean y of the brow's two end points
//!   minus y of the nose-top point) over `norm_distance_y`.
//! - `eyebrow_quirk_l/r`: the largest vertical deviation of the
//!   inner brow points from the outer point, over
//!   `norm_distance_y`.
//! - `mouth_corner_updown_l/r`: (mean y of the upper-lip line
//!   minus the corner's y) over `norm_distance_y`.
//! - `mouth_corner_inout_l/r`: horizontal distance from the
//!   face centre line to the corner, over `norm_distance_x`.
//! - `mouth_open`: vertical gap between the inner-lip point
//!   means, over `norm_distance_y`.
//! - `mouth_wide`: horizontal corner-to-corner distance over
//!   `norm_distance_x`.
//!
//! Normalisation (`tracker.py` `Feature`, `remedian.py`): every
//! raw measure feeds a Remedian — a streaming median estimator
//! (nested lists of 64 medians-of-medians). Until a value
//! deviates from the running median by more than the feature's
//! relative threshold (default 0.15; 0.05 for brow
//! steepness/quirk, 0.02 for mouth inout/wide) the output is 0
//! and no extremum is latched. Past the threshold, the observed
//! min/max latch (shrunk 15% toward the median as hard bounds,
//! decaying back at 0.001) and the output is the value's
//! position between extremum and median: -1 at/below the min,
//! +1 at/above the max, ~0 at the median. The result is
//! exponentially smoothed (`last*0.2 + new*0.8`). So every wire
//! feature is median-relative: ~0 at the sitter's neutral, on a
//! roughly -1..1 scale set by the sitter's own observed range.
//!
//! # Mapping to estate-faceparams/1
//!
//! - Angles: YXZ Euler decomposition of the wire quaternion
//!   (degrees), clamped to +-30. Convention, calibrated with
//!   planted quaternions in the tests: the quaternion rotates in
//!   OpenCV camera space (x right, y down, z into the scene);
//!   `ParamAngleX` = yaw about +Y, `ParamAngleY` = pitch about
//!   +X, `ParamAngleZ` = roll about +Z, each positive in the
//!   right-hand sense about its axis.
//! - `ParamEyeROpen = eye_open_right`, `ParamEyeLOpen =
//!   eye_open_left`, clamped 0..1.
//! - Gaze: per eye, `d = pupil3D - centre3D` in restored sender
//!   space; the normalised direction components are averaged
//!   over both eyes; `ParamEyeBallX = clamp(nx * GAZE_GAIN)`,
//!   `ParamEyeBallY = clamp(-ny * GAZE_GAIN)` (camera y is
//!   down, the parameter's +Y is up).
//! - `ParamBrowLY/RY = clamp(eyebrow_updown_l/r * BROW_GAIN)`.
//! - `ParamMouthOpenY = clamp01(mouth_open * MOUTH_GAIN)`;
//!   `ParamMouthForm = clamp(mean(mouth_corner_updown_l,
//!   mouth_corner_updown_r) * FORM_GAIN)`.
//!
//! All gains are named constants below and are recorded in the
//! stream header. Non-finite inputs never panic and never reach
//! the take: they solve as 0 (centre/default) before clamping.

use std::fmt;
use std::net::UdpSocket;
use std::path::Path;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

pub const FRAME_BYTES: usize = 1785;
pub const GAZE_GAIN: f32 = 2.0;
pub const BROW_GAIN: f32 = 1.0;
pub const MOUTH_GAIN: f32 = 1.0;
pub const FORM_GAIN: f32 = 1.0;

/// The 11 estate-faceparams/1 parameters: (id, min, max, default).
pub const PARAM_SPEC: [(&str, f32, f32, f32); 11] = [
    ("ParamAngleX", -30.0, 30.0, 0.0),
    ("ParamAngleY", -30.0, 30.0, 0.0),
    ("ParamAngleZ", -30.0, 30.0, 0.0),
    ("ParamEyeLOpen", 0.0, 1.0, 1.0),
    ("ParamEyeROpen", 0.0, 1.0, 1.0),
    ("ParamEyeBallX", -1.0, 1.0, 0.0),
    ("ParamEyeBallY", -1.0, 1.0, 0.0),
    ("ParamBrowLY", -1.0, 1.0, 0.0),
    ("ParamBrowRY", -1.0, 1.0, 0.0),
    ("ParamMouthOpenY", 0.0, 1.0, 0.0),
    ("ParamMouthForm", -1.0, 1.0, 0.0),
];

/// The 14 sender features, in wire order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Features {
    pub eye_l: f32,
    pub eye_r: f32,
    pub eyebrow_steepness_l: f32,
    pub eyebrow_updown_l: f32,
    pub eyebrow_quirk_l: f32,
    pub eyebrow_steepness_r: f32,
    pub eyebrow_updown_r: f32,
    pub eyebrow_quirk_r: f32,
    pub mouth_corner_updown_l: f32,
    pub mouth_corner_inout_l: f32,
    pub mouth_corner_updown_r: f32,
    pub mouth_corner_inout_r: f32,
    pub mouth_open: f32,
    pub mouth_wide: f32,
}

impl Features {
    /// (wire name, value) pairs, in wire order — the take's aux block.
    pub fn named(&self) -> [(&'static str, f32); 14] {
        [
            ("eye_l", self.eye_l),
            ("eye_r", self.eye_r),
            ("eyebrow_steepness_l", self.eyebrow_steepness_l),
            ("eyebrow_updown_l", self.eyebrow_updown_l),
            ("eyebrow_quirk_l", self.eyebrow_quirk_l),
            ("eyebrow_steepness_r", self.eyebrow_steepness_r),
            ("eyebrow_updown_r", self.eyebrow_updown_r),
            ("eyebrow_quirk_r", self.eyebrow_quirk_r),
            ("mouth_corner_updown_l", self.mouth_corner_updown_l),
            ("mouth_corner_inout_l", self.mouth_corner_inout_l),
            ("mouth_corner_updown_r", self.mouth_corner_updown_r),
            ("mouth_corner_inout_r", self.mouth_corner_inout_r),
            ("mouth_open", self.mouth_open),
            ("mouth_wide", self.mouth_wide),
        ]
    }
}

/// One decoded OpenSeeFace frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub timestamp_s: f64,
    pub face_id: i32,
    pub image_width: f32,
    pub image_height: f32,
    /// 0..1 openness, 1 = open. Wire order is right first.
    pub eye_open_right: f32,
    pub eye_open_left: f32,
    /// Sender's 3D-fit success flag (wire byte != 0).
    pub success: bool,
    pub pnp_error: f32,
    /// (x, y, z, w).
    pub quaternion: [f32; 4],
    /// Raw sender Euler angles; carried, never derived from.
    pub euler_raw: [f32; 3],
    pub translation: [f32; 3],
    pub confidences: [f32; 68],
    /// Image coordinates as (row, column) = (y, x), as packed.
    pub points_2d: [[f32; 2]; 68],
    /// Sender space (x, y, z): the wire's y/z negation undone.
    pub points_3d: [[f32; 3]; 70],
    pub features: Features,
}

/// A frame that is not exactly one packet is refused, by name.
#[derive(Debug, Clone, PartialEq)]
pub enum DecodeError {
    BadLength { got: usize },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::BadLength { got } => {
                write!(
                    f,
                    "bad_frame_length: expected {FRAME_BYTES} bytes, got {got}"
                )
            }
        }
    }
}

impl std::error::Error for DecodeError {}

fn f32_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(bytes[at..at + 4].try_into().expect("frame length checked"))
}

/// Decode one frame. Pure on bytes; the only failure is length.
pub fn decode(bytes: &[u8]) -> Result<Frame, DecodeError> {
    if bytes.len() != FRAME_BYTES {
        return Err(DecodeError::BadLength { got: bytes.len() });
    }
    let mut confidences = [0.0f32; 68];
    for (i, c) in confidences.iter_mut().enumerate() {
        *c = f32_at(bytes, 73 + 4 * i);
    }
    let mut points_2d = [[0.0f32; 2]; 68];
    for (i, p) in points_2d.iter_mut().enumerate() {
        *p = [f32_at(bytes, 345 + 8 * i), f32_at(bytes, 349 + 8 * i)];
    }
    let mut points_3d = [[0.0f32; 3]; 70];
    for (i, p) in points_3d.iter_mut().enumerate() {
        let at = 889 + 12 * i;
        // Wire packs (x, -y, -z); restore sender space.
        *p = [
            f32_at(bytes, at),
            -f32_at(bytes, at + 4),
            -f32_at(bytes, at + 8),
        ];
    }
    let feat = |i: usize| f32_at(bytes, 1729 + 4 * i);
    Ok(Frame {
        timestamp_s: f64::from_le_bytes(bytes[0..8].try_into().expect("frame length checked")),
        face_id: i32::from_le_bytes(bytes[8..12].try_into().expect("frame length checked")),
        image_width: f32_at(bytes, 12),
        image_height: f32_at(bytes, 16),
        eye_open_right: f32_at(bytes, 20),
        eye_open_left: f32_at(bytes, 24),
        success: bytes[28] != 0,
        pnp_error: f32_at(bytes, 29),
        quaternion: [
            f32_at(bytes, 33),
            f32_at(bytes, 37),
            f32_at(bytes, 41),
            f32_at(bytes, 45),
        ],
        euler_raw: [f32_at(bytes, 49), f32_at(bytes, 53), f32_at(bytes, 57)],
        translation: [f32_at(bytes, 61), f32_at(bytes, 65), f32_at(bytes, 69)],
        confidences,
        points_2d,
        points_3d,
        features: Features {
            eye_l: feat(0),
            eye_r: feat(1),
            eyebrow_steepness_l: feat(2),
            eyebrow_updown_l: feat(3),
            eyebrow_quirk_l: feat(4),
            eyebrow_steepness_r: feat(5),
            eyebrow_updown_r: feat(6),
            eyebrow_quirk_r: feat(7),
            mouth_corner_updown_l: feat(8),
            mouth_corner_inout_l: feat(9),
            mouth_corner_updown_r: feat(10),
            mouth_corner_inout_r: feat(11),
            mouth_open: feat(12),
            mouth_wide: feat(13),
        },
    })
}

/// The 11 solved parameters of one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub angle_x: f32,
    pub angle_y: f32,
    pub angle_z: f32,
    pub eye_l_open: f32,
    pub eye_r_open: f32,
    pub eye_ball_x: f32,
    pub eye_ball_y: f32,
    pub brow_l_y: f32,
    pub brow_r_y: f32,
    pub mouth_open_y: f32,
    pub mouth_form: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            angle_x: 0.0,
            angle_y: 0.0,
            angle_z: 0.0,
            eye_l_open: 1.0,
            eye_r_open: 1.0,
            eye_ball_x: 0.0,
            eye_ball_y: 0.0,
            brow_l_y: 0.0,
            brow_r_y: 0.0,
            mouth_open_y: 0.0,
            mouth_form: 0.0,
        }
    }
}

impl Params {
    fn to_json(&self) -> Value {
        json!({
            "ParamAngleX": self.angle_x,
            "ParamAngleY": self.angle_y,
            "ParamAngleZ": self.angle_z,
            "ParamEyeLOpen": self.eye_l_open,
            "ParamEyeROpen": self.eye_r_open,
            "ParamEyeBallX": self.eye_ball_x,
            "ParamEyeBallY": self.eye_ball_y,
            "ParamBrowLY": self.brow_l_y,
            "ParamBrowRY": self.brow_r_y,
            "ParamMouthOpenY": self.mouth_open_y,
            "ParamMouthForm": self.mouth_form,
        })
    }
}

/// Non-finite solves as 0 (centre), then clamp. Never NaN out.
fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        0.0f32.clamp(lo, hi)
    }
}

fn clamp01(v: f32) -> f32 {
    clamp(v, 0.0, 1.0)
}

/// YXZ Euler angles (degrees) of a quaternion (x, y, z, w):
/// returns (yaw about Y, pitch about X, roll about Z).
fn yxz_euler_deg(q: [f32; 4]) -> (f32, f32, f32) {
    let [x, y, z, w] = q;
    let n = (x * x + y * y + z * z + w * w).sqrt();
    if !n.is_finite() || n < 1e-12 {
        return (0.0, 0.0, 0.0);
    }
    let (x, y, z, w) = (x / n, y / n, z / n, w / n);
    // Rotation matrix elements the YXZ extraction reads.
    let m02 = 2.0 * (x * z + w * y);
    let m12 = 2.0 * (y * z - w * x);
    let m22 = 1.0 - 2.0 * (x * x + y * y);
    let m10 = 2.0 * (x * y + w * z);
    let m11 = 1.0 - 2.0 * (x * x + z * z);
    let yaw = m02.atan2(m22).to_degrees();
    let pitch = (-m12).clamp(-1.0, 1.0).asin().to_degrees();
    let roll = m10.atan2(m11).to_degrees();
    (yaw, pitch, roll)
}

/// Normalised (pupil - centre) direction for one eye; (0, 0)
/// when the geometry carries no direction.
fn gaze_dir(pupil: [f32; 3], centre: [f32; 3]) -> (f32, f32) {
    let d = [
        pupil[0] - centre[0],
        pupil[1] - centre[1],
        pupil[2] - centre[2],
    ];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if !len.is_finite() || len < 1e-9 {
        (0.0, 0.0)
    } else {
        (d[0] / len, d[1] / len)
    }
}

/// Solve one frame's parameters. Pure; see the module docs for
/// the mapping and its conventions.
pub fn map(frame: &Frame) -> Params {
    let (yaw, pitch, roll) = yxz_euler_deg(frame.quaternion);
    let (rx, ry) = gaze_dir(frame.points_3d[66], frame.points_3d[68]);
    let (lx, ly) = gaze_dir(frame.points_3d[67], frame.points_3d[69]);
    let f = &frame.features;
    Params {
        angle_x: clamp(yaw, -30.0, 30.0),
        angle_y: clamp(pitch, -30.0, 30.0),
        angle_z: clamp(roll, -30.0, 30.0),
        eye_l_open: clamp01(frame.eye_open_left),
        eye_r_open: clamp01(frame.eye_open_right),
        eye_ball_x: clamp((rx + lx) * 0.5 * GAZE_GAIN, -1.0, 1.0),
        eye_ball_y: clamp(-(ry + ly) * 0.5 * GAZE_GAIN, -1.0, 1.0),
        brow_l_y: clamp(f.eyebrow_updown_l * BROW_GAIN, -1.0, 1.0),
        brow_r_y: clamp(f.eyebrow_updown_r * BROW_GAIN, -1.0, 1.0),
        mouth_open_y: clamp01(f.mouth_open * MOUTH_GAIN),
        mouth_form: clamp(
            (f.mouth_corner_updown_l + f.mouth_corner_updown_r) * 0.5 * FORM_GAIN,
            -1.0,
            1.0,
        ),
    }
}

/// The estate-faceparams/1 header line for an OpenSeeFace take.
pub fn header_json() -> Value {
    json!({
        "format": "estate-faceparams/1",
        "source": {
            "kind": "OpenSeeFace protocol",
            "frame_bytes": FRAME_BYTES,
            "gains": {
                "GAZE_GAIN": GAZE_GAIN,
                "BROW_GAIN": BROW_GAIN,
                "MOUTH_GAIN": MOUTH_GAIN,
                "FORM_GAIN": FORM_GAIN,
            },
            "angle_convention": "YXZ Euler from the wire quaternion, degrees, OpenCV camera space (x right, y down, z into scene): ParamAngleX = yaw about +Y, ParamAngleY = pitch about +X, ParamAngleZ = roll about +Z",
        },
        "params": PARAM_SPEC.iter().map(|(id, min, max, default)| {
            json!({"id": id, "min": min, "max": max, "default": default})
        }).collect::<Vec<_>>(),
    })
}

/// Stateful source: frames in, estate-faceparams/1 lines out.
/// On a `success = 0` frame it emits `face: false` with the
/// previous parameters held (C4 doctrine: hold, never invent);
/// before the first good frame the held set is the spec
/// defaults.
pub struct Source {
    held: Params,
    index: u64,
}

impl Default for Source {
    fn default() -> Self {
        Self::new()
    }
}

impl Source {
    pub fn new() -> Self {
        Source {
            held: Params::default(),
            index: 0,
        }
    }

    pub fn header_line(&self) -> String {
        header_json().to_string()
    }

    /// Decode one frame and emit its take line.
    pub fn push(&mut self, bytes: &[u8]) -> Result<String, DecodeError> {
        let frame = decode(bytes)?;
        if frame.success {
            self.held = map(&frame);
        }
        let mut aux = Map::new();
        for (name, value) in frame.features.named() {
            aux.insert(name.to_string(), json!(clean(value)));
        }
        aux.insert(
            "eye_open_right".to_string(),
            json!(clean(frame.eye_open_right)),
        );
        aux.insert(
            "eye_open_left".to_string(),
            json!(clean(frame.eye_open_left)),
        );
        aux.insert("pnp_error".to_string(), json!(clean(frame.pnp_error)));
        let line = json!({
            "i": self.index,
            "t": if frame.timestamp_s.is_finite() { frame.timestamp_s } else { 0.0 },
            "face": frame.success,
            "p": self.held.to_json(),
            "aux": aux,
        });
        self.index += 1;
        Ok(line.to_string())
    }
}

/// Non-finite aux values travel as 0, never as a NaN literal.
fn clean(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Thin UDP receive: one datagram from `sock`, as raw bytes.
/// All logic stays in [`decode`]/[`Source::push`]; tests use
/// bytes only.
pub fn receive_frame(sock: &UdpSocket) -> std::io::Result<Vec<u8>> {
    let mut buf = [0u8; 4096];
    let (n, _) = sock.recv_from(&mut buf)?;
    Ok(buf[..n].to_vec())
}

fn args_object(args: &Value) -> R<Map<String, Value>> {
    match args.as_object() {
        Some(object) => Ok(object.clone()),
        None => Err(ToolFailure::params("arguments must be a JSON object")),
    }
}

/// Tool handler (`osf_decode_take`): decode a capture file of
/// concatenated OpenSeeFace frames into an estate-faceparams/1
/// take. With `out`, the take is also written to that path and
/// its SHA-256 returned — the take file is the artefact.
pub fn osf_decode_take(args: &Value) -> R<Value> {
    let map = args_object(args)?;
    let capture = match map.get("capture").and_then(Value::as_str) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => {
            return Err(ToolFailure::params(
                "missing or empty string argument: capture",
            ));
        }
    };
    let bytes = std::fs::read(&capture).map_err(|e| {
        ToolFailure::domain(
            "capture_unreadable",
            format!("cannot read capture {capture}: {e}"),
        )
    })?;
    if bytes.is_empty() || bytes.len() % FRAME_BYTES != 0 {
        return Err(ToolFailure::domain(
            "bad_frame_length",
            format!(
                "capture is {} bytes, not a whole number of {FRAME_BYTES}-byte frames",
                bytes.len()
            ),
        ));
    }
    let mut source = Source::new();
    let mut lines = vec![source.header_line()];
    let mut face_frames = 0u64;
    for chunk in bytes.chunks_exact(FRAME_BYTES) {
        if chunk[28] != 0 {
            face_frames += 1;
        }
        let line = source
            .push(chunk)
            .map_err(|e| ToolFailure::domain("bad_frame", e.to_string()))?;
        lines.push(line);
    }
    let take = lines.join("\n") + "\n";
    let frames = (bytes.len() / FRAME_BYTES) as u64;
    let mut out = json!({
        "frames": frames,
        "face_frames": face_frames,
        "take": take,
    });
    if let Some(path) = map
        .get("out")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        std::fs::write(Path::new(path), &take).map_err(|e| {
            ToolFailure::domain("take_unwritable", format!("cannot write take {path}: {e}"))
        })?;
        out["out"] = json!(path);
        out["take_sha256"] = json!(format!("{:x}", Sha256::digest(take.as_bytes())));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic-frame builder: a neutral, successful frame with
    /// planted values the caller overrides.
    struct Builder {
        b: Vec<u8>,
    }

    impl Builder {
        fn new() -> Self {
            let mut b = vec![0u8; FRAME_BYTES];
            b[0..8].copy_from_slice(&1.5f64.to_le_bytes());
            b[8..12].copy_from_slice(&7i32.to_le_bytes());
            b[28] = 1;
            // Identity quaternion (x, y, z, w) at offset 33.
            b[45..49].copy_from_slice(&1.0f32.to_le_bytes());
            Builder { b }
        }
        fn f32(mut self, at: usize, v: f32) -> Self {
            self.b[at..at + 4].copy_from_slice(&v.to_le_bytes());
            self
        }
        fn quat(self, q: [f32; 4]) -> Self {
            let mut s = self;
            for (i, v) in q.iter().enumerate() {
                s = s.f32(33 + 4 * i, *v);
            }
            s
        }
        /// Plant a 3D point in sender space; the builder applies
        /// the wire's y/z negation, as the sender does.
        fn point3(self, idx: usize, p: [f32; 3]) -> Self {
            let at = 889 + 12 * idx;
            self.f32(at, p[0]).f32(at + 4, -p[1]).f32(at + 8, -p[2])
        }
        fn feature(self, wire_idx: usize, v: f32) -> Self {
            self.f32(1729 + 4 * wire_idx, v)
        }
        fn build(self) -> Vec<u8> {
            self.b
        }
    }

    fn quat_axis(axis: [f32; 3], deg: f32) -> [f32; 4] {
        let half = deg.to_radians() * 0.5;
        let s = half.sin();
        [axis[0] * s, axis[1] * s, axis[2] * s, half.cos()]
    }

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    #[test]
    fn round_trip_full_frame() {
        let mut bytes = Builder::new()
            .f32(12, 640.0)
            .f32(16, 480.0)
            .f32(20, 0.25) // eye_open_right
            .f32(24, 0.75) // eye_open_left
            .f32(29, 0.5) // pnp_error
            .f32(49, 11.0)
            .f32(53, 22.0)
            .f32(57, 33.0) // euler_raw
            .f32(61, 1.0)
            .f32(65, 2.0)
            .f32(69, 3.0) // translation
            .f32(73, 0.9) // confidence 0
            .f32(73 + 4 * 67, 0.8) // confidence 67
            // 2D point 3: packed (y, x) = (30, 40).
            .f32(345 + 8 * 3, 30.0)
            .f32(345 + 8 * 3 + 4, 40.0)
            // 3D point 5 in sender space (1, 2, 3).
            .point3(5, [1.0, 2.0, 3.0])
            .feature(0, 0.1)
            .feature(13, -0.2)
            .build();
        assert_eq!(bytes.len(), FRAME_BYTES);
        let frame = decode(&bytes).unwrap();
        assert_eq!(frame.timestamp_s, 1.5);
        assert_eq!(frame.face_id, 7);
        assert_eq!(frame.image_width, 640.0);
        assert_eq!(frame.image_height, 480.0);
        assert_eq!(frame.eye_open_right, 0.25);
        assert_eq!(frame.eye_open_left, 0.75);
        assert!(frame.success);
        assert_eq!(frame.pnp_error, 0.5);
        assert_eq!(frame.quaternion, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(frame.euler_raw, [11.0, 22.0, 33.0]);
        assert_eq!(frame.translation, [1.0, 2.0, 3.0]);
        assert_eq!(frame.confidences[0], 0.9);
        assert_eq!(frame.confidences[67], 0.8);
        // (y, x) order preserved: [row, column].
        assert_eq!(frame.points_2d[3], [30.0, 40.0]);
        // Wire negation restored to sender space.
        assert_eq!(frame.points_3d[5], [1.0, 2.0, 3.0]);
        assert_eq!(frame.features.eye_l, 0.1);
        assert_eq!(frame.features.mouth_wide, -0.2);
        bytes.clear();
    }

    #[test]
    fn mapping_planted_blink_yaw_gaze_brow_mouth() {
        // Blink: right eye closed, left open.
        let frame = decode(&Builder::new().f32(20, 0.0).f32(24, 1.0).build()).unwrap();
        let p = map(&frame);
        assert_eq!(p.eye_r_open, 0.0);
        assert_eq!(p.eye_l_open, 1.0);

        // Known yaw: +20 degrees about +Y -> ParamAngleX = +20.
        let frame = decode(
            &Builder::new()
                .quat(quat_axis([0.0, 1.0, 0.0], 20.0))
                .build(),
        )
        .unwrap();
        let p = map(&frame);
        close(p.angle_x, 20.0);
        close(p.angle_y, 0.0);
        close(p.angle_z, 0.0);
        // Pitch and roll conventions, planted the same way.
        let frame = decode(
            &Builder::new()
                .quat(quat_axis([1.0, 0.0, 0.0], 15.0))
                .build(),
        )
        .unwrap();
        close(map(&frame).angle_y, 15.0);
        let frame = decode(
            &Builder::new()
                .quat(quat_axis([0.0, 0.0, 1.0], -10.0))
                .build(),
        )
        .unwrap();
        close(map(&frame).angle_z, -10.0);
        // Over-range yaw clamps to the +-30 spec range.
        let frame = decode(
            &Builder::new()
                .quat(quat_axis([0.0, 1.0, 0.0], 80.0))
                .build(),
        )
        .unwrap();
        assert_eq!(map(&frame).angle_x, 30.0);

        // Gaze: both pupils displaced +x from their centres in
        // sender space (looking to image right): nx = 1/sqrt(2)
        // for a (1, 0, 1) offset, so X = nx * GAZE_GAIN clamps
        // at 1; a pure +x offset of (1,0,0) gives exactly gain/2
        // scaling headroom — use (0.25, 0, sqrt(1-0.25^2)).
        let z = (1.0f32 - 0.0625).sqrt();
        let frame = decode(
            &Builder::new()
                .point3(68, [0.0, 0.0, 0.0])
                .point3(66, [0.25, 0.0, z])
                .point3(69, [10.0, 0.0, 0.0])
                .point3(67, [10.25, 0.0, z])
                .build(),
        )
        .unwrap();
        let p = map(&frame);
        close(p.eye_ball_x, 0.25 * GAZE_GAIN);
        close(p.eye_ball_y, 0.0);
        // Gaze up: pupil above centre in sender space is -y
        // (camera y down), so EyeBallY must read positive.
        let frame = decode(
            &Builder::new()
                .point3(68, [0.0, 0.0, 0.0])
                .point3(66, [0.0, -0.25, z])
                .point3(69, [10.0, 0.0, 0.0])
                .point3(67, [10.0, -0.25, z])
                .build(),
        )
        .unwrap();
        close(map(&frame).eye_ball_y, 0.25 * GAZE_GAIN);

        // Brow / mouth features (wire indices: updown_l = 3,
        // updown_r = 6, corner_updown_l = 8, corner_updown_r =
        // 10, mouth_open = 12).
        let frame = decode(
            &Builder::new()
                .feature(3, 0.4)
                .feature(6, -0.6)
                .feature(8, 0.2)
                .feature(10, 0.6)
                .feature(12, 0.7)
                .build(),
        )
        .unwrap();
        let p = map(&frame);
        close(p.brow_l_y, 0.4 * BROW_GAIN);
        close(p.brow_r_y, -0.6 * BROW_GAIN);
        close(p.mouth_open_y, 0.7 * MOUTH_GAIN);
        close(p.mouth_form, 0.4 * FORM_GAIN);
    }

    #[test]
    fn adversarial_lengths_refused_never_panic() {
        for len in [0usize, 1, 1784, 1786, 10000] {
            let bytes = vec![0u8; len];
            assert_eq!(
                decode(&bytes),
                Err(DecodeError::BadLength { got: len }),
                "len {len}"
            );
            let mut source = Source::new();
            assert!(source.push(&bytes).is_err(), "len {len}");
        }
    }

    #[test]
    fn nan_frame_no_panic_and_held_on_failure() {
        // NaN-laden frame: every f32 field NaN, quaternion NaN.
        let mut bytes = Builder::new().build();
        for at in (12..FRAME_BYTES - 4).step_by(4) {
            if at == 28 {
                continue; // the success byte is not a float field
            }
            bytes[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        }
        bytes[28] = 1;
        let frame = decode(&bytes).unwrap();
        let p = map(&frame); // must not panic, must not emit NaN
        let v = p.to_json();
        for (_, value) in v.as_object().unwrap() {
            assert!(value.as_f64().unwrap().is_finite(), "{value}");
        }

        // success = 0: face:false with the previous params held.
        let mut source = Source::new();
        let good = Builder::new().f32(20, 0.3).f32(24, 0.3).build();
        let first: Value = serde_json::from_str(&source.push(&good).unwrap()).unwrap();
        assert_eq!(first["face"], true);
        close(first["p"]["ParamEyeROpen"].as_f64().unwrap() as f32, 0.3);
        let mut bad = Builder::new().f32(20, 0.9).f32(24, 0.9).build();
        bad[28] = 0;
        let held: Value = serde_json::from_str(&source.push(&bad).unwrap()).unwrap();
        assert_eq!(held["face"], false);
        assert_eq!(held["p"], first["p"], "params held, never invented");
        assert_eq!(held["i"], 1);
    }

    #[test]
    fn header_carries_format_source_and_spec() {
        let header = header_json();
        assert_eq!(header["format"], "estate-faceparams/1");
        assert_eq!(header["source"]["frame_bytes"], FRAME_BYTES);
        assert_eq!(header["source"]["gains"]["GAZE_GAIN"], GAZE_GAIN);
        assert_eq!(header["params"].as_array().unwrap().len(), 11);
    }
}
