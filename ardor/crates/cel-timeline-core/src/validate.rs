//! Validation of `torogao-cel-timeline/1` documents
//! (the format's specification of record is its entry in
//! the torogao tree's `FORMATS.md`). Checks run in
//! specification order and stop at the first failure; a
//! malformed document is a typed refusal, never a repair.

use serde_json::Value;

use crate::canonical::canonical_hash;
use crate::error::{CelError, CelResult};

/// The format stamp this crate operates.
pub const FORMAT: &str = "torogao-cel-timeline/1";

pub const TRACKS_MAX: usize = 64;
pub const KEYS_PER_TRACK_MAX: usize = 65_536;
pub const CLIPS_PER_TRACK_MAX: usize = 4_096;
pub const RANGE_FRAMES_MAX: i64 = 100_000;
pub const FPS_MAX: i64 = 1_000;
pub const NAME_BYTES_MAX: usize = 128;
pub const CLIP_SECONDS_MAX: f64 = 86_400.0;

/// The census a validation reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub name: String,
    pub fps: i64,
    pub range: (i64, i64),
    pub tracks: usize,
    pub hold_keys: usize,
    pub camera_keys: usize,
    pub sound_clips: usize,
    pub freeze_sha256: Option<String>,
}

/// An integer field: a JSON number that is an integer. A
/// float — even an integral one — is not an integer here.
pub fn as_frame(value: &Value) -> Option<i64> {
    value.as_i64()
}

/// A float field: any finite JSON number.
pub fn as_finite_f64(value: &Value) -> Option<f64> {
    value.as_f64().filter(|v| v.is_finite())
}

fn name_legal(name: &str) -> bool {
    !name.is_empty() && name.len() <= NAME_BYTES_MAX
}

/// Round half up, for the non-negative quantities the
/// sound rules derive.
pub fn round_half_up(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// The span a sound clip derives at `fps`, in frames:
/// `round_half_up(duration_seconds * fps)`. Nothing per
/// clip is stored against an fps, so re-derivation is
/// exact and drift-free.
pub fn sound_len_frames(duration_seconds: f64, fps: i64) -> i64 {
    round_half_up(duration_seconds * fps as f64)
}

/// Validates a document and reports its census. A
/// document carrying a `freeze` block is held to the
/// frozen rule: the block's `sha256` must reproduce over
/// the document without it.
pub fn validate(doc: &Value) -> CelResult<Summary> {
    let root = doc
        .as_object()
        .ok_or_else(|| CelError::shape("the document root is not an object"))?;
    match root.get("format").and_then(Value::as_str) {
        Some(token) if token == FORMAT => {}
        Some(token) => {
            return Err(CelError::format(format!(
                "format stamp is {token:?}, not {FORMAT:?}"
            )));
        }
        None => {
            return Err(CelError::format(format!(
                "format stamp is missing, not {FORMAT:?}"
            )));
        }
    }
    let name = match root.get("name").and_then(Value::as_str) {
        Some(name) if name_legal(name) => name.to_string(),
        _ => {
            return Err(CelError::name(format!(
                "document name is missing, empty, or over {NAME_BYTES_MAX} bytes"
            )));
        }
    };
    let fps = match root.get("fps") {
        Some(value) => match as_frame(value) {
            Some(fps) if (1..=FPS_MAX).contains(&fps) => fps,
            _ => {
                return Err(CelError::fps(format!(
                    "fps must be an integer in 1..={FPS_MAX}"
                )));
            }
        },
        None => return Err(CelError::fps("fps is missing")),
    };
    let range = parse_range(root.get("range"))?;
    let tracks_value = match root.get("tracks").and_then(Value::as_array) {
        Some(tracks) => tracks,
        None => return Err(CelError::shape("tracks is missing or not an array")),
    };
    if tracks_value.len() > TRACKS_MAX {
        return Err(CelError::tracks(format!(
            "document carries {} tracks, over the {TRACKS_MAX} track limit",
            tracks_value.len()
        )));
    }
    let mut summary = Summary {
        name,
        fps,
        range,
        tracks: tracks_value.len(),
        hold_keys: 0,
        camera_keys: 0,
        sound_clips: 0,
        freeze_sha256: None,
    };
    let mut names: Vec<&str> = Vec::with_capacity(tracks_value.len());
    for value in tracks_value {
        let object = value
            .as_object()
            .ok_or_else(|| CelError::shape("a track is not an object"))?;
        let track_name = match object.get("name").and_then(Value::as_str) {
            Some(name) if name_legal(name) => name,
            _ => {
                return Err(CelError::name(format!(
                    "a track name is missing, empty, or over {NAME_BYTES_MAX} bytes"
                )));
            }
        };
        if names.contains(&track_name) {
            return Err(CelError::tracks(format!(
                "track name {track_name:?} is carried twice"
            )));
        }
        names.push(track_name);
        match object.get("kind").and_then(Value::as_str) {
            Some("hold") => summary.hold_keys += validate_hold(object, track_name, range)?,
            Some("camera") => summary.camera_keys += validate_camera(object, track_name, range)?,
            Some("sound") => summary.sound_clips += validate_sound(object, track_name, range, fps)?,
            Some(kind) => {
                return Err(CelError::shape(format!(
                    "track {track_name:?} has unknown kind {kind:?}"
                )));
            }
            None => {
                return Err(CelError::shape(format!(
                    "track {track_name:?} carries no kind"
                )));
            }
        }
    }
    if let Some(freeze) = root.get("freeze") {
        let recorded = freeze
            .as_object()
            .and_then(|block| block.get("sha256"))
            .and_then(Value::as_str);
        let computed = canonical_hash(doc);
        match recorded {
            Some(hash) if hash == computed => summary.freeze_sha256 = Some(computed),
            _ => {
                return Err(CelError::freeze(
                    "the freeze block's sha256 does not reproduce over the document",
                ));
            }
        }
    }
    Ok(summary)
}

fn parse_range(value: Option<&Value>) -> CelResult<(i64, i64)> {
    let object = match value.and_then(Value::as_object) {
        Some(object) => object,
        None => return Err(CelError::range("range is missing or not an object")),
    };
    let start = match object.get("start") {
        Some(value) => as_frame(value)
            .ok_or_else(|| CelError::float_frame("range start is not an integer frame"))?,
        None => return Err(CelError::range("range start is missing")),
    };
    let end = match object.get("end") {
        Some(value) => as_frame(value)
            .ok_or_else(|| CelError::float_frame("range end is not an integer frame"))?,
        None => return Err(CelError::range("range end is missing")),
    };
    if start < 0 || end < start || end - start > RANGE_FRAMES_MAX {
        return Err(CelError::range(format!(
            "range {start}..={end} is inverted, negative, or spans over {RANGE_FRAMES_MAX} frames"
        )));
    }
    Ok((start, end))
}

fn validate_hold(
    object: &serde_json::Map<String, Value>,
    track: &str,
    range: (i64, i64),
) -> CelResult<usize> {
    let keys = match object.get("keys").and_then(Value::as_array) {
        Some(keys) => keys,
        None => {
            return Err(CelError::shape(format!(
                "hold track {track:?} keys is missing or not an array"
            )));
        }
    };
    if keys.len() > KEYS_PER_TRACK_MAX {
        return Err(CelError::keys(format!(
            "hold track {track:?} carries {} keys, over the {KEYS_PER_TRACK_MAX} key limit",
            keys.len()
        )));
    }
    let mut previous: Option<i64> = None;
    for value in keys {
        let key = value.as_object().ok_or_else(|| {
            CelError::shape(format!("hold track {track:?} carries a non-object key"))
        })?;
        let pos = match key.get("pos") {
            Some(value) => as_frame(value).ok_or_else(|| {
                CelError::float_frame(format!(
                    "hold track {track:?} carries a key whose pos is not an integer frame"
                ))
            })?,
            None => {
                return Err(CelError::keys(format!(
                    "hold track {track:?} carries a key with no pos"
                )));
            }
        };
        let len = match key.get("len") {
            Some(value) => as_frame(value).ok_or_else(|| {
                CelError::float_frame(format!(
                    "hold track {track:?} carries a key whose len is not an integer"
                ))
            })?,
            None => {
                return Err(CelError::keys(format!(
                    "hold track {track:?} carries a key with no len"
                )));
            }
        };
        match key.get("payload").and_then(Value::as_str) {
            Some(payload) if name_legal(payload) => {}
            _ => {
                return Err(CelError::name(format!(
                    "hold track {track:?} carries a key whose payload is missing, empty, or over {NAME_BYTES_MAX} bytes"
                )));
            }
        }
        if len < 1 {
            return Err(CelError::keys(format!(
                "hold track {track:?} key at {pos} has exposure length {len}, under 1"
            )));
        }
        // Ordered so no intermediate can overflow: `pos`
        // is inside the range before `range.1 - pos` is
        // formed, and `len` is at least 1 (checked above)
        // before `len - 1` is formed.
        if pos < range.0 || pos > range.1 || len - 1 > range.1 - pos {
            return Err(CelError::keys(format!(
                "hold track {track:?} key at {pos} with length {len} leaves the range {}..={}",
                range.0, range.1
            )));
        }
        if let Some(previous) = previous {
            if pos <= previous {
                return Err(CelError::keys(format!(
                    "hold track {track:?} keys are not in strictly increasing pos order at {pos}"
                )));
            }
        }
        previous = Some(pos);
    }
    Ok(keys.len())
}

/// Reads a two-component finite point field.
pub fn point(
    key: &serde_json::Map<String, Value>,
    field: &str,
    track: &str,
) -> CelResult<[f64; 2]> {
    let items = match key.get(field).and_then(Value::as_array) {
        Some(items) if items.len() == 2 => items,
        _ => {
            return Err(CelError::camera(format!(
                "camera track {track:?} {field} is missing or not a two-component array"
            )));
        }
    };
    let mut out = [0.0; 2];
    for (index, item) in items.iter().enumerate() {
        out[index] = as_finite_f64(item).ok_or_else(|| {
            CelError::camera(format!(
                "camera track {track:?} {field} carries a non-finite component"
            ))
        })?;
    }
    Ok(out)
}

/// The closed easing vocabulary: the standard curves,
/// re-derived. Each maps 0 to 0 and 1 to 1. The endpoints
/// are exact by definition: the sine curves'
/// floating-point forms land an ulp off 1.0 at `t = 1`
/// (`1.0 - cos(pi/2)` is `0.9999999999999999` in f64), so
/// both endpoints short-circuit.
pub fn easing_apply(name: &str, t: f64) -> CelResult<f64> {
    if t == 0.0 {
        return Ok(0.0);
    }
    if t == 1.0 {
        return Ok(1.0);
    }
    Ok(match name {
        "linear" => t,
        "quad_in" => t * t,
        "quad_out" => 1.0 - (1.0 - t) * (1.0 - t),
        "quad_in_out" => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                let u = -2.0 * t + 2.0;
                1.0 - u * u / 2.0
            }
        }
        "cubic_in" => t * t * t,
        "cubic_out" => {
            let u = 1.0 - t;
            1.0 - u * u * u
        }
        "cubic_in_out" => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                let u = -2.0 * t + 2.0;
                1.0 - u * u * u / 2.0
            }
        }
        "sine_in" => 1.0 - (t * std::f64::consts::FRAC_PI_2).cos(),
        "sine_out" => (t * std::f64::consts::FRAC_PI_2).sin(),
        "sine_in_out" => (1.0 - (std::f64::consts::PI * t).cos()) / 2.0,
        _ => return Err(CelError::easing(format!("unknown easing {name:?}"))),
    })
}

fn validate_camera(
    object: &serde_json::Map<String, Value>,
    track: &str,
    range: (i64, i64),
) -> CelResult<usize> {
    let keys = match object.get("keys").and_then(Value::as_array) {
        Some(keys) => keys,
        None => {
            return Err(CelError::shape(format!(
                "camera track {track:?} keys is missing or not an array"
            )));
        }
    };
    if keys.is_empty() {
        return Err(CelError::camera(format!(
            "camera track {track:?} carries no keys"
        )));
    }
    if keys.len() > KEYS_PER_TRACK_MAX {
        return Err(CelError::keys(format!(
            "camera track {track:?} carries {} keys, over the {KEYS_PER_TRACK_MAX} key limit",
            keys.len()
        )));
    }
    let mut previous: Option<i64> = None;
    for value in keys {
        let key = value.as_object().ok_or_else(|| {
            CelError::shape(format!("camera track {track:?} carries a non-object key"))
        })?;
        let pos = match key.get("pos") {
            Some(value) => as_frame(value).ok_or_else(|| {
                CelError::float_frame(format!(
                    "camera track {track:?} carries a key whose pos is not an integer frame"
                ))
            })?,
            None => {
                return Err(CelError::keys(format!(
                    "camera track {track:?} carries a key with no pos"
                )));
            }
        };
        if pos < range.0 || pos > range.1 {
            return Err(CelError::keys(format!(
                "camera track {track:?} key at {pos} leaves the range {}..={}",
                range.0, range.1
            )));
        }
        if let Some(previous) = previous {
            if pos <= previous {
                return Err(CelError::keys(format!(
                    "camera track {track:?} keys are not in strictly increasing pos order at {pos}"
                )));
            }
        }
        previous = Some(pos);
        point(key, "translate", track)?;
        match key.get("rotate") {
            Some(value) => {
                as_finite_f64(value).ok_or_else(|| {
                    CelError::camera(format!(
                        "camera track {track:?} key at {pos} has a non-finite rotate"
                    ))
                })?;
            }
            None => {
                return Err(CelError::camera(format!(
                    "camera track {track:?} key at {pos} carries no rotate"
                )));
            }
        }
        match key.get("scale") {
            Some(value) => match as_finite_f64(value) {
                Some(scale) if scale > 0.0 => {}
                _ => {
                    return Err(CelError::camera(format!(
                        "camera track {track:?} key at {pos} has a non-finite or non-positive scale"
                    )));
                }
            },
            None => {
                return Err(CelError::camera(format!(
                    "camera track {track:?} key at {pos} carries no scale"
                )));
            }
        }
        match key.get("easing").and_then(Value::as_str) {
            Some(name) => easing_apply(name, 0.0)?,
            None => {
                return Err(CelError::easing(format!(
                    "camera track {track:?} key at {pos} carries no easing"
                )));
            }
        };
        if let Some(ctrl) = key.get("path_ctrl") {
            if !ctrl.is_null() {
                let wrapped = serde_json::json!({"path_ctrl": ctrl});
                point(
                    wrapped.as_object().expect("a literal object"),
                    "path_ctrl",
                    track,
                )?;
            }
        }
    }
    Ok(keys.len())
}

fn validate_sound(
    object: &serde_json::Map<String, Value>,
    track: &str,
    range: (i64, i64),
    fps: i64,
) -> CelResult<usize> {
    let clips = match object.get("clips").and_then(Value::as_array) {
        Some(clips) => clips,
        None => {
            return Err(CelError::shape(format!(
                "sound track {track:?} clips is missing or not an array"
            )));
        }
    };
    if clips.len() > CLIPS_PER_TRACK_MAX {
        return Err(CelError::sound(format!(
            "sound track {track:?} carries {} clips, over the {CLIPS_PER_TRACK_MAX} clip limit",
            clips.len()
        )));
    }
    for value in clips {
        let clip = value.as_object().ok_or_else(|| {
            CelError::shape(format!("sound track {track:?} carries a non-object clip"))
        })?;
        let start_frame = match clip.get("start_frame") {
            Some(value) => as_frame(value).ok_or_else(|| {
                CelError::float_frame(format!(
                    "sound track {track:?} carries a clip whose start_frame is not an integer frame"
                ))
            })?,
            None => {
                return Err(CelError::sound(format!(
                    "sound track {track:?} carries a clip with no start_frame"
                )));
            }
        };
        if start_frame < range.0 || start_frame > range.1 {
            return Err(CelError::sound(format!(
                "sound track {track:?} clip at frame {start_frame} leaves the range {}..={}",
                range.0, range.1
            )));
        }
        let duration = match clip.get("duration_seconds") {
            Some(value) => match as_finite_f64(value) {
                Some(seconds) if seconds > 0.0 && seconds <= CLIP_SECONDS_MAX => seconds,
                _ => {
                    return Err(CelError::sound(format!(
                        "sound track {track:?} clip at frame {start_frame} has a duration outside (0, {CLIP_SECONDS_MAX}] seconds"
                    )));
                }
            },
            None => {
                return Err(CelError::sound(format!(
                    "sound track {track:?} carries a clip with no duration_seconds"
                )));
            }
        };
        if sound_len_frames(duration, fps) < 1 {
            return Err(CelError::sound(format!(
                "sound track {track:?} clip at frame {start_frame} spans no frame at {fps} fps"
            )));
        }
    }
    Ok(clips.len())
}
