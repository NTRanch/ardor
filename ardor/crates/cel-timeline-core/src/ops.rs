//! Operations over `torogao-cel-timeline/1` documents:
//! hold coverage and the exposure operations (M1), camera
//! evaluation and key split/merge (M2), and seconds-true
//! sound spans (M4). Every operation validates first, runs
//! against a clone, and commits only when the result
//! re-validates — a refused operation mutates nothing.

use serde_json::{Map, Value};

use crate::error::{CelError, CelResult};
use crate::validate::{as_finite_f64, as_frame, easing_apply, point, sound_len_frames, validate};

fn find_track<'a>(doc: &'a Value, name: &str, kind: &str) -> CelResult<&'a Map<String, Value>> {
    let tracks = doc
        .get("tracks")
        .and_then(Value::as_array)
        .ok_or_else(|| CelError::shape("tracks is missing or not an array"))?;
    for track in tracks {
        let object = track
            .as_object()
            .ok_or_else(|| CelError::shape("a track is not an object"))?;
        if object.get("name").and_then(Value::as_str) == Some(name)
            && object.get("kind").and_then(Value::as_str) == Some(kind)
        {
            return Ok(object);
        }
    }
    Err(CelError::op(format!("no {kind} track named {name:?}")))
}

fn find_track_mut<'a>(
    doc: &'a mut Value,
    name: &str,
    kind: &str,
) -> CelResult<&'a mut Map<String, Value>> {
    let tracks = doc
        .get_mut("tracks")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| CelError::shape("tracks is missing or not an array"))?;
    for track in tracks.iter_mut() {
        let is_match = track
            .as_object()
            .map(|object| {
                object.get("name").and_then(Value::as_str) == Some(name)
                    && object.get("kind").and_then(Value::as_str) == Some(kind)
            })
            .unwrap_or(false);
        if is_match {
            return Ok(track.as_object_mut().expect("checked above"));
        }
    }
    Err(CelError::op(format!("no {kind} track named {name:?}")))
}

// ----------------------------------------------------------------
// M1 — hold coverage and exposure operations

#[derive(Debug, Clone, PartialEq, Eq)]
struct HoldKey {
    pos: i64,
    len: i64,
    payload: String,
}

fn hold_keys(track: &Map<String, Value>) -> CelResult<Vec<HoldKey>> {
    let keys = track
        .get("keys")
        .and_then(Value::as_array)
        .ok_or_else(|| CelError::shape("hold track keys is missing or not an array"))?;
    let mut out = Vec::with_capacity(keys.len());
    for value in keys {
        let key = value
            .as_object()
            .ok_or_else(|| CelError::shape("a hold key is not an object"))?;
        out.push(HoldKey {
            pos: as_frame(key.get("pos").unwrap_or(&Value::Null))
                .ok_or_else(|| CelError::float_frame("a hold key pos is not an integer"))?,
            len: as_frame(key.get("len").unwrap_or(&Value::Null))
                .ok_or_else(|| CelError::float_frame("a hold key len is not an integer"))?,
            payload: key
                .get("payload")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        });
    }
    Ok(out)
}

fn write_hold_keys(track: &mut Map<String, Value>, keys: &[HoldKey]) {
    let values: Vec<Value> = keys
        .iter()
        .map(|key| {
            let mut object = Map::new();
            object.insert("pos".to_string(), Value::from(key.pos));
            object.insert("len".to_string(), Value::from(key.len));
            object.insert("payload".to_string(), Value::String(key.payload.clone()));
            Value::Object(object)
        })
        .collect();
    track.insert("keys".to_string(), Value::Array(values));
}

/// The payload covering `frame` on a hold track: among
/// keys whose span covers the frame, the one with the
/// greatest `pos`; `None` in a gap.
pub fn covering_payload(doc: &Value, track: &str, frame: i64) -> CelResult<Option<String>> {
    validate(doc)?;
    let keys = hold_keys(find_track(doc, track, "hold")?)?;
    let mut covering: Option<&HoldKey> = None;
    for key in &keys {
        if key.pos > frame {
            break;
        }
        if frame <= key.pos + key.len - 1 {
            covering = Some(key);
        }
    }
    Ok(covering.map(|key| key.payload.clone()))
}

fn commit(doc: &mut Value, next: Value) -> CelResult<()> {
    validate(&next)?;
    *doc = next;
    Ok(())
}

/// Frame arithmetic for the operations: a caller-supplied
/// count is an unbounded `i64`, so every shift is checked
/// — an overflowing shift is a `TG-CEL-OP` refusal, never
/// a wrap or a panic.
fn shifted(value: i64, delta: i64) -> CelResult<i64> {
    value
        .checked_add(delta)
        .ok_or_else(|| CelError::op("the operation overflows the frame space".to_string()))
}

/// Exposure insert: the key covering `frame` grows by
/// `count` and every later key shifts by `count`. A frame
/// in a gap refuses — there is no key to grow.
pub fn insert_exposure(doc: &mut Value, track: &str, frame: i64, count: i64) -> CelResult<()> {
    if count < 1 {
        return Err(CelError::op(format!(
            "exposure insert count {count} is under 1"
        )));
    }
    validate(doc)?;
    let mut next = doc.clone();
    let keys = {
        let track_value = find_track(&next, track, "hold")?;
        hold_keys(track_value)?
    };
    let covering = keys
        .iter()
        .filter(|key| key.pos <= frame && frame <= key.pos + key.len - 1)
        .last()
        .map(|key| key.pos);
    let covering = match covering {
        Some(pos) => pos,
        None => {
            return Err(CelError::op(format!(
                "no key on track {track:?} covers frame {frame} to grow"
            )));
        }
    };
    let mut keys = keys;
    for key in &mut keys {
        if key.pos == covering {
            key.len = shifted(key.len, count)?;
        } else if key.pos > frame {
            key.pos = shifted(key.pos, count)?;
        }
    }
    let track_mut = find_track_mut(&mut next, track, "hold")?;
    write_hold_keys(track_mut, &keys);
    commit(doc, next)
}

/// Exposure extend: the key at `pos` grows by `count` and
/// every later key shifts by `count`.
pub fn extend_key(doc: &mut Value, track: &str, pos: i64, count: i64) -> CelResult<()> {
    if count < 1 {
        return Err(CelError::op(format!(
            "exposure extend count {count} is under 1"
        )));
    }
    validate(doc)?;
    let mut next = doc.clone();
    let mut keys = hold_keys(find_track(&next, track, "hold")?)?;
    if !keys.iter().any(|key| key.pos == pos) {
        return Err(CelError::op(format!(
            "no key at {pos} on track {track:?} to extend"
        )));
    }
    for key in &mut keys {
        if key.pos == pos {
            key.len = shifted(key.len, count)?;
        } else if key.pos > pos {
            key.pos = shifted(key.pos, count)?;
        }
    }
    let track_mut = find_track_mut(&mut next, track, "hold")?;
    write_hold_keys(track_mut, &keys);
    commit(doc, next)
}

/// Exposure shrink: the key at `pos` shrinks by `count`
/// and every later key shifts back by `count`. A shrink
/// that would take the key under length 1 refuses; it is
/// never clamped.
pub fn shrink_key(doc: &mut Value, track: &str, pos: i64, count: i64) -> CelResult<()> {
    if count < 1 {
        return Err(CelError::op(format!(
            "exposure shrink count {count} is under 1"
        )));
    }
    validate(doc)?;
    let mut next = doc.clone();
    let mut keys = hold_keys(find_track(&next, track, "hold")?)?;
    let current = keys.iter().find(|key| key.pos == pos).map(|key| key.len);
    let current = match current {
        Some(len) => len,
        None => {
            return Err(CelError::op(format!(
                "no key at {pos} on track {track:?} to shrink"
            )));
        }
    };
    if count >= current {
        return Err(CelError::op(format!(
            "shrinking the key at {pos} on track {track:?} by {count} would take it under length 1"
        )));
    }
    for key in &mut keys {
        if key.pos == pos {
            key.len = shifted(key.len, -count)?;
        } else if key.pos > pos {
            key.pos = shifted(key.pos, -count)?;
        }
    }
    let track_mut = find_track_mut(&mut next, track, "hold")?;
    write_hold_keys(track_mut, &keys);
    commit(doc, next)
}

// ----------------------------------------------------------------
// M2 — camera evaluation and key split/merge

/// The evaluated camera state at a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraState {
    pub translate: [f64; 2],
    pub rotate: f64,
    pub scale: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct CamKey {
    pos: i64,
    translate: [f64; 2],
    rotate: f64,
    scale: f64,
    easing: String,
    path_ctrl: Option<[f64; 2]>,
}

fn cam_keys(track: &Map<String, Value>, name: &str) -> CelResult<Vec<CamKey>> {
    let keys = track
        .get("keys")
        .and_then(Value::as_array)
        .ok_or_else(|| CelError::shape("camera track keys is missing or not an array"))?;
    let mut out = Vec::with_capacity(keys.len());
    for value in keys {
        let key = value
            .as_object()
            .ok_or_else(|| CelError::shape("a camera key is not an object"))?;
        out.push(CamKey {
            pos: as_frame(key.get("pos").unwrap_or(&Value::Null))
                .ok_or_else(|| CelError::float_frame("a camera key pos is not an integer"))?,
            translate: point(key, "translate", name)?,
            rotate: as_finite_f64(key.get("rotate").unwrap_or(&Value::Null))
                .ok_or_else(|| CelError::camera("a camera key rotate is not finite"))?,
            scale: as_finite_f64(key.get("scale").unwrap_or(&Value::Null))
                .ok_or_else(|| CelError::camera("a camera key scale is not finite"))?,
            easing: key
                .get("easing")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            path_ctrl: match key.get("path_ctrl") {
                Some(value) if !value.is_null() => {
                    let wrapped = serde_json::json!({"path_ctrl": value});
                    Some(point(
                        wrapped.as_object().expect("a literal object"),
                        "path_ctrl",
                        name,
                    )?)
                }
                _ => None,
            },
        });
    }
    Ok(out)
}

fn write_cam_keys(track: &mut Map<String, Value>, keys: &[CamKey]) {
    let values: Vec<Value> = keys
        .iter()
        .map(|key| {
            let mut object = Map::new();
            object.insert("pos".to_string(), Value::from(key.pos));
            object.insert(
                "translate".to_string(),
                Value::Array(vec![
                    Value::from(key.translate[0]),
                    Value::from(key.translate[1]),
                ]),
            );
            object.insert("rotate".to_string(), Value::from(key.rotate));
            object.insert("scale".to_string(), Value::from(key.scale));
            object.insert("easing".to_string(), Value::String(key.easing.clone()));
            if let Some(ctrl) = key.path_ctrl {
                object.insert(
                    "path_ctrl".to_string(),
                    Value::Array(vec![Value::from(ctrl[0]), Value::from(ctrl[1])]),
                );
            }
            Value::Object(object)
        })
        .collect();
    track.insert("keys".to_string(), Value::Array(values));
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn lerp_point(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t)]
}

fn quad_bezier(p0: [f64; 2], ctrl: [f64; 2], p1: [f64; 2], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    [
        u * u * p0[0] + 2.0 * u * t * ctrl[0] + t * t * p1[0],
        u * u * p0[1] + 2.0 * u * t * ctrl[1] + t * t * p1[1],
    ]
}

/// The control point a segment resolves to: the left
/// key's `path_ctrl` when set, else the centred default —
/// the midpoint of the segment's endpoints.
fn resolved_ctrl(a: &CamKey, b: &CamKey) -> [f64; 2] {
    a.path_ctrl.unwrap_or([
        (a.translate[0] + b.translate[0]) / 2.0,
        (a.translate[1] + b.translate[1]) / 2.0,
    ])
}

fn eval_keys(keys: &[CamKey], frame: i64) -> CelResult<CameraState> {
    let first = keys
        .first()
        .ok_or_else(|| CelError::camera("the camera track carries no keys"))?;
    let last = keys.last().expect("checked non-empty");
    let state = |key: &CamKey| CameraState {
        translate: key.translate,
        rotate: key.rotate,
        scale: key.scale,
    };
    if frame <= first.pos {
        return Ok(state(first));
    }
    if frame >= last.pos {
        return Ok(state(last));
    }
    for pair in keys.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if frame == b.pos {
            return Ok(state(b));
        }
        if frame > a.pos && frame < b.pos {
            let raw = (frame - a.pos) as f64 / (b.pos - a.pos) as f64;
            let t = easing_apply(&a.easing, raw)?;
            return Ok(CameraState {
                translate: quad_bezier(a.translate, resolved_ctrl(a, b), b.translate, t),
                rotate: lerp(a.rotate, b.rotate, t),
                scale: lerp(a.scale, b.scale, t),
            });
        }
    }
    Ok(state(last))
}

/// Evaluates the camera track at `frame`. Outside the
/// keyed span the end values hold; inside a segment,
/// progress runs through the segment-start key's easing,
/// translation follows the quadratic Bezier through the
/// resolved control point at the eased progress, and
/// rotation and scale are lerped at the eased progress.
pub fn camera_eval(doc: &Value, track: &str, frame: i64) -> CelResult<CameraState> {
    validate(doc)?;
    let keys = cam_keys(find_track(doc, track, "camera")?, track)?;
    eval_keys(&keys, frame)
}

/// Camera key insert: splits the segment containing
/// `frame` by de Casteljau at the eased progress. The
/// inserted key carries the evaluated state at the frame
/// and the left key's easing. For a linear segment the
/// resolved path is reproduced exactly; for an eased
/// segment the split preserves the curve geometry and
/// the inserted key's state, and the sub-segments then
/// re-apply the easing over their own spans. A frame on
/// an existing key, or outside every segment, refuses.
pub fn insert_camera_key(doc: &mut Value, track: &str, frame: i64) -> CelResult<()> {
    validate(doc)?;
    let mut next = doc.clone();
    let mut keys = cam_keys(find_track(&next, track, "camera")?, track)?;
    if keys.iter().any(|key| key.pos == frame) {
        return Err(CelError::op(format!(
            "a camera key already stands at {frame} on track {track:?}"
        )));
    }
    let index = keys
        .windows(2)
        .position(|pair| frame > pair[0].pos && frame < pair[1].pos);
    let index = match index {
        Some(index) => index,
        None => {
            return Err(CelError::op(format!(
                "frame {frame} is inside no camera segment on track {track:?}"
            )));
        }
    };
    let a = keys[index].clone();
    let b = keys[index + 1].clone();
    let raw = (frame - a.pos) as f64 / (b.pos - a.pos) as f64;
    let t = easing_apply(&a.easing, raw)?;
    let ctrl = resolved_ctrl(&a, &b);
    let left_ctrl = lerp_point(a.translate, ctrl, t);
    let right_ctrl = lerp_point(ctrl, b.translate, t);
    let state = eval_keys(&keys, frame)?;
    keys[index].path_ctrl = Some(left_ctrl);
    keys.insert(
        index + 1,
        CamKey {
            pos: frame,
            translate: state.translate,
            rotate: state.rotate,
            scale: state.scale,
            easing: a.easing.clone(),
            path_ctrl: Some(right_ctrl),
        },
    );
    let track_mut = find_track_mut(&mut next, track, "camera")?;
    write_cam_keys(track_mut, &keys);
    commit(doc, next)
}

/// Camera key delete: removes the key at `pos`. Between
/// two segments, the surviving left key's control point
/// becomes the midpoint of the two segments' resolved
/// control points. Deleting a track's only key refuses.
pub fn delete_camera_key(doc: &mut Value, track: &str, pos: i64) -> CelResult<()> {
    validate(doc)?;
    let mut next = doc.clone();
    let mut keys = cam_keys(find_track(&next, track, "camera")?, track)?;
    let index = keys.iter().position(|key| key.pos == pos);
    let index = match index {
        Some(index) => index,
        None => {
            return Err(CelError::op(format!(
                "no camera key at {pos} on track {track:?} to delete"
            )));
        }
    };
    if keys.len() == 1 {
        return Err(CelError::op(format!(
            "track {track:?} would be left with no camera key"
        )));
    }
    if index > 0 && index + 1 < keys.len() {
        let left_ctrl = resolved_ctrl(&keys[index - 1], &keys[index]);
        let right_ctrl = resolved_ctrl(&keys[index], &keys[index + 1]);
        keys[index - 1].path_ctrl = Some([
            (left_ctrl[0] + right_ctrl[0]) / 2.0,
            (left_ctrl[1] + right_ctrl[1]) / 2.0,
        ]);
    }
    keys.remove(index);
    let track_mut = find_track_mut(&mut next, track, "camera")?;
    write_cam_keys(track_mut, &keys);
    commit(doc, next)
}

// ----------------------------------------------------------------
// M4 — seconds-true sound spans

/// The span of clip `index` on a sound track at `fps`
/// (the document fps when `fps` is `None`): start frame,
/// length in frames, and end-exclusive frame.
pub fn sound_span(
    doc: &Value,
    track: &str,
    index: usize,
    fps: Option<i64>,
) -> CelResult<(i64, i64, i64)> {
    let summary = validate(doc)?;
    let fps = fps.unwrap_or(summary.fps);
    if !(1..=crate::validate::FPS_MAX).contains(&fps) {
        return Err(CelError::fps(format!(
            "fps must be an integer in 1..={}",
            crate::validate::FPS_MAX
        )));
    }
    let track_value = find_track(doc, track, "sound")?;
    let clips = track_value
        .get("clips")
        .and_then(Value::as_array)
        .ok_or_else(|| CelError::shape("sound track clips is missing or not an array"))?;
    let clip = clips.get(index).ok_or_else(|| {
        CelError::op(format!(
            "sound track {track:?} carries no clip at index {index}"
        ))
    })?;
    let start = as_frame(clip.get("start_frame").unwrap_or(&Value::Null))
        .ok_or_else(|| CelError::float_frame("a clip start_frame is not an integer"))?;
    let duration = as_finite_f64(clip.get("duration_seconds").unwrap_or(&Value::Null))
        .ok_or_else(|| CelError::sound("a clip duration_seconds is not finite"))?;
    let len = sound_len_frames(duration, fps);
    Ok((start, len, start + len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The shared fixture — the same document the engine
    /// leg's acceptance tables are computed over.
    fn fixture() -> Value {
        json!({
            "format": "torogao-cel-timeline/1",
            "name": "fixture",
            "fps": 24,
            "range": {"start": 0, "end": 95},
            "tracks": [
                {"name": "cel", "kind": "hold", "keys": [
                    {"pos": 0, "len": 4, "payload": "cel-a"},
                    {"pos": 8, "len": 4, "payload": "cel-c"}
                ]},
                {"name": "cam", "kind": "camera", "keys": [
                    {"pos": 0, "translate": [0.0, 0.0], "rotate": 0.0, "scale": 1.0,
                     "easing": "linear", "path_ctrl": [0.0, 100.0]},
                    {"pos": 4, "translate": [100.0, 0.0], "rotate": 90.0, "scale": 2.0,
                     "easing": "linear"}
                ]},
                {"name": "bgm", "kind": "sound", "clips": [
                    {"start_frame": 10, "duration_seconds": 1.5}
                ]}
            ]
        })
    }

    #[test]
    fn fixture_validates() {
        let summary = validate(&fixture()).expect("the fixture validates");
        assert_eq!(summary.tracks, 3);
        assert_eq!(summary.hold_keys, 2);
        assert_eq!(summary.camera_keys, 2);
        assert_eq!(summary.sound_clips, 1);
    }

    #[test]
    fn covering_matches_the_table() {
        let doc = fixture();
        assert_eq!(
            covering_payload(&doc, "cel", 0).unwrap(),
            Some("cel-a".to_string())
        );
        assert_eq!(covering_payload(&doc, "cel", 6).unwrap(), None);
        assert_eq!(
            covering_payload(&doc, "cel", 9).unwrap(),
            Some("cel-c".to_string())
        );
    }

    #[test]
    fn insert_exposure_matches_the_table() {
        let mut doc = fixture();
        insert_exposure(&mut doc, "cel", 2, 2).expect("insert applies");
        let keys = hold_keys(find_track(&doc, "cel", "hold").unwrap()).unwrap();
        assert_eq!(keys[0].len, 6);
        assert_eq!(keys[1].pos, 10);
    }

    #[test]
    fn camera_table_matches() {
        let doc = fixture();
        let expected = [
            (0, [0.0, 0.0]),
            (1, [6.25, 37.5]),
            (2, [25.0, 50.0]),
            (3, [56.25, 37.5]),
            (4, [100.0, 0.0]),
            (9, [100.0, 0.0]),
        ];
        for (frame, translate) in expected {
            assert_eq!(
                camera_eval(&doc, "cam", frame).unwrap().translate,
                translate,
                "frame {frame}"
            );
        }
        let mid = camera_eval(&doc, "cam", 2).unwrap();
        assert_eq!(mid.rotate, 45.0);
        assert_eq!(mid.scale, 1.5);
    }

    #[test]
    fn camera_split_and_merge_match() {
        let mut doc = fixture();
        insert_camera_key(&mut doc, "cam", 2).expect("split applies");
        let keys = cam_keys(find_track(&doc, "cam", "camera").unwrap(), "cam").unwrap();
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0].path_ctrl, Some([0.0, 50.0]));
        assert_eq!(keys[1].translate, [25.0, 50.0]);
        assert_eq!(keys[1].rotate, 45.0);
        assert_eq!(keys[1].scale, 1.5);
        assert_eq!(keys[1].path_ctrl, Some([50.0, 50.0]));
        delete_camera_key(&mut doc, "cam", 2).expect("delete applies");
        let keys = cam_keys(find_track(&doc, "cam", "camera").unwrap(), "cam").unwrap();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].path_ctrl, Some([25.0, 50.0]));
    }

    #[test]
    fn sound_spans_match_the_table() {
        let doc = fixture();
        assert_eq!(sound_span(&doc, "bgm", 0, None).unwrap(), (10, 36, 46));
        assert_eq!(sound_span(&doc, "bgm", 0, Some(30)).unwrap(), (10, 45, 55));
        assert_eq!(sound_span(&doc, "bgm", 0, Some(12)).unwrap(), (10, 18, 28));
        assert_eq!(sound_len_frames(0.5, 25), 13);
    }

    #[test]
    fn refusals_mutate_nothing() {
        let mut doc = fixture();
        let before = doc.clone();
        assert_eq!(
            insert_exposure(&mut doc, "cel", 6, 2).unwrap_err().code,
            "TG-CEL-OP"
        );
        assert_eq!(
            shrink_key(&mut doc, "cel", 0, 4).unwrap_err().code,
            "TG-CEL-OP"
        );
        assert_eq!(
            insert_camera_key(&mut doc, "cam", 4).unwrap_err().code,
            "TG-CEL-OP"
        );
        assert_eq!(doc, before);
    }

    #[test]
    fn float_frame_and_unknown_easing_refuse() {
        let mut doc = fixture();
        doc["tracks"][0]["keys"][0]["pos"] = json!(2.0);
        assert_eq!(validate(&doc).unwrap_err().code, "TG-CEL-FLOAT-FRAME");
        let mut doc = fixture();
        doc["tracks"][1]["keys"][0]["easing"] = json!("bounce");
        assert_eq!(validate(&doc).unwrap_err().code, "TG-CEL-EASING");
    }

    #[test]
    fn key_at_the_i64_edge_refuses_without_overflow() {
        // A key pos near i64::MAX must refuse TG-CEL-KEYS,
        // not overflow the span arithmetic.
        let mut doc = fixture();
        doc["tracks"][0]["keys"][0]["pos"] = json!(i64::MAX);
        doc["tracks"][0]["keys"][0]["len"] = json!(2);
        assert_eq!(validate(&doc).unwrap_err().code, "TG-CEL-KEYS");
    }

    #[test]
    fn exposure_count_at_the_i64_edge_refuses_without_overflow() {
        let mut doc = fixture();
        let before = doc.clone();
        assert_eq!(
            insert_exposure(&mut doc, "cel", 2, i64::MAX)
                .unwrap_err()
                .code,
            "TG-CEL-OP"
        );
        assert_eq!(
            extend_key(&mut doc, "cel", 0, i64::MAX).unwrap_err().code,
            "TG-CEL-OP"
        );
        assert_eq!(
            shrink_key(&mut doc, "cel", 0, i64::MAX).unwrap_err().code,
            "TG-CEL-OP"
        );
        assert_eq!(doc, before, "refused ops mutate nothing");
    }
}
