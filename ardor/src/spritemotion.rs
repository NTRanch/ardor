//! Sprite-motion panel: ardor's own in-tree copy of the
//! sprite-motion core (crates/sprite-motion-core, this tree)
//! served as pure document transforms — the authoring/inspection
//! panel over the OpenSprite motion stack (presets, clips, guide
//! evaluation). Torogao carries the same core in its own tree
//! and Qompass carries the original; the orgs' trees share no
//! dependency (engine separation doctrine, 2026-12-19). The
//! shared gate vectors (the Run clip sampling and Ruby guide
//! cross-checks) run through this surface to prove the panel's
//! core is the same implementation.
//!
//! Read-only and pure, following the group-18 pattern tools: no
//! decide() gate, no store state. Documents in, documents out,
//! in the shapes the sprite-motion CLI verbs print:
//! `dump-preset` -> a clips document (an array of clip objects),
//! `sample` -> {clip, frame, progress, pose},
//! `guide-eval` -> {channel, t, value}. One named divergence
//! from the CLI: an out-of-range frame index is a typed refusal
//! here (the core's `between` indexes the frame directly, so
//! the CLI panics on that input; a server handler must not).

use serde_json::{Map, Value, json};

use sprite_motion_core::freeze::{clip_from_value, clip_value};
use sprite_motion_core::guide::{curve_value, parse_guide};
use sprite_motion_core::json as core_json;
use sprite_motion_core::pose::{self, Clip};

use crate::tools::ToolFailure;

/// Serialized byte bound for one panel document (Tiger Style:
/// no unbounded work on an untrusted document).
const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
/// Clip-count bound for one clips document.
const MAX_CLIPS: usize = 256;
/// Frame bound for one clip.
const MAX_FRAMES: usize = 100_000;

fn invalid(message: impl Into<String>) -> ToolFailure {
    ToolFailure::domain("document_invalid", message.into())
}

fn args_map(args: &Value) -> Result<&Map<String, Value>, ToolFailure> {
    args.as_object()
        .ok_or_else(|| invalid("arguments must be an object"))
}

fn req<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a Value, ToolFailure> {
    map.get(key)
        .filter(|v| !v.is_null())
        .ok_or_else(|| invalid(format!("missing required argument `{key}`")))
}

/// Convert one serde document into the core's JSON value,
/// through the serialized form (the two JSON models meet only
/// at the document boundary, exactly as on disk).
fn to_core(value: &Value) -> Result<core_json::Value, ToolFailure> {
    let text = serde_json::to_string(value)
        .map_err(|e| invalid(format!("document does not serialize: {e}")))?;
    if text.len() > MAX_DOCUMENT_BYTES {
        return Err(invalid(format!(
            "document exceeds the {MAX_DOCUMENT_BYTES}-byte panel bound"
        )));
    }
    core_json::parse(&text).map_err(|e| invalid(format!("document does not parse: {e}")))
}

/// Convert a core JSON value back to a serde document.
fn from_core(value: &core_json::Value) -> Result<Value, ToolFailure> {
    let text = core_json::write_compact(value);
    serde_json::from_str(&text).map_err(|e| invalid(format!("core result does not convert: {e}")))
}

/// The loose clips-document reading the sprite-motion CLI
/// performs: a clip object or an array of clip objects, with
/// `start`/`end`/`blend` defaulted from the frames array when
/// absent. Frame counts here are far below 2^52, so the
/// usize -> f64 casts are exact.
#[allow(clippy::cast_precision_loss)]
fn loose_clips(value: &core_json::Value) -> Result<Vec<Clip>, ToolFailure> {
    let items: Vec<&core_json::Value> = match value {
        core_json::Value::Arr(items) => items.iter().collect(),
        core_json::Value::Obj(_) => vec![value],
        _ => {
            return Err(invalid(
                "clips document must be a clip object or an array of clips",
            ));
        }
    };
    if items.len() > MAX_CLIPS {
        return Err(invalid(format!(
            "clips document holds {} clips, over the {MAX_CLIPS}-clip panel bound",
            items.len()
        )));
    }
    let mut clips = Vec::with_capacity(items.len());
    for item in items {
        let mut pairs: Vec<(String, core_json::Value)> = match item {
            core_json::Value::Obj(pairs) => pairs.clone(),
            _ => return Err(invalid("each clip must be an object")),
        };
        let frames_len = pairs
            .iter()
            .find(|(k, _)| k == "frames")
            .and_then(|(_, v)| v.as_arr())
            .map_or(0, <[core_json::Value]>::len);
        if frames_len > MAX_FRAMES {
            return Err(invalid(format!(
                "one clip holds {frames_len} frames, over the {MAX_FRAMES}-frame panel bound"
            )));
        }
        for (key, default) in [
            ("start", 0.0),
            ("end", frames_len.saturating_sub(1) as f64),
            ("blend", 0.0),
        ] {
            if !pairs.iter().any(|(k, _)| k == key) {
                pairs.push((key.to_string(), core_json::Value::Num(default)));
            }
        }
        clips.push(
            clip_from_value(&core_json::Value::Obj(pairs)).map_err(|e| invalid(e.to_string()))?,
        );
    }
    Ok(clips)
}

fn clips_arg(args: &Value) -> Result<Vec<Clip>, ToolFailure> {
    let map = args_map(args)?;
    loose_clips(&to_core(req(map, "clips")?)?)
}

/// Dump one built-in preset clip as a clips document.
pub fn preset_dump(args: &Value) -> Result<Value, ToolFailure> {
    let map = args_map(args)?;
    let name = req(map, "preset")?
        .as_str()
        .ok_or_else(|| invalid("`preset` must be a string"))?;
    let presets = pose::examples();
    let clip = presets.iter().find(|c| c.name == name).ok_or_else(|| {
        let names: Vec<&str> = presets.iter().map(|c| c.name.as_str()).collect();
        invalid(format!(
            "unknown preset `{name}`; built-in presets: {}",
            names.join(", ")
        ))
    })?;
    from_core(&core_json::Value::Arr(vec![clip_value(clip)]))
}

/// Sample one clip of a clips document at a frame index and
/// fractional progress in [0, 1].
pub fn clip_sample(args: &Value) -> Result<Value, ToolFailure> {
    let map = args_map(args)?;
    let clips = clips_arg(args)?;
    if clips.is_empty() {
        return Err(invalid("clips document holds no clips"));
    }
    let index = match map.get("clip_index") {
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| invalid("`clip_index` must be a non-negative integer"))?,
        None => 0,
    };
    let clip = clips.get(index).ok_or_else(|| {
        invalid(format!(
            "clip_index {index} out of range; the document holds {} clip(s)",
            clips.len()
        ))
    })?;
    let frame = req(map, "frame")?
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| invalid("`frame` must be a non-negative integer"))?;
    if frame >= clip.frames.len() {
        return Err(invalid(format!(
            "frame {frame} out of range; clip `{}` holds {} frame(s)",
            clip.name,
            clip.frames.len()
        )));
    }
    let progress = req(map, "progress")?
        .as_f64()
        .ok_or_else(|| invalid("`progress` must be a number"))?;
    if !progress.is_finite() || !(0.0..=1.0).contains(&progress) {
        return Err(invalid("`progress` must lie in [0, 1]"));
    }
    let loop_ = map.get("loop").and_then(Value::as_bool).unwrap_or(true);
    let sampled = pose::between(clip, frame, progress, loop_);
    Ok(json!({
        "clip": clip.name,
        "frame": frame,
        "progress": progress,
        "pose": sampled,
    }))
}

/// Evaluate one channel of a motion-guide document at time `t`.
pub fn guide_eval(args: &Value) -> Result<Value, ToolFailure> {
    let map = args_map(args)?;
    let text = serde_json::to_string(req(map, "guide")?)
        .map_err(|e| invalid(format!("guide does not serialize: {e}")))?;
    if text.len() > MAX_DOCUMENT_BYTES {
        return Err(invalid(format!(
            "guide exceeds the {MAX_DOCUMENT_BYTES}-byte panel bound"
        )));
    }
    let guide = parse_guide(&text).map_err(|e| invalid(e.to_string()))?;
    let channel = req(map, "channel")?
        .as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .ok_or_else(|| invalid("`channel` must be a channel id (0..=255)"))?;
    let t = req(map, "t")?
        .as_f64()
        .ok_or_else(|| invalid("`t` must be a number"))?;
    if !t.is_finite() {
        return Err(invalid("`t` must be finite"));
    }
    let curve = guide
        .channels
        .iter()
        .find(|(id, _)| *id == channel)
        .ok_or_else(|| invalid(format!("guide has no channel {channel}")))?;
    let value = curve_value(&curve.1.keys, t);
    Ok(json!({
        "channel": channel,
        "t": t,
        "value": value,
    }))
}

/// Summarize a clips document: one entry per clip with its
/// name, rate, frame/channel counts, and trim window.
pub fn clip_inspect(args: &Value) -> Result<Value, ToolFailure> {
    let clips = clips_arg(args)?;
    let summaries: Vec<Value> = clips
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "fps": c.fps,
                "frames": c.frames.len(),
                "channels": c.frames.first().map_or(0, Vec::len),
                "start": c.start,
                "end": c.end,
                "blend": c.blend,
                "source": c.source,
            })
        })
        .collect();
    Ok(json!({
        "clips": summaries,
        "count": summaries.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(r: Result<Value, ToolFailure>) -> Value {
        match r {
            Ok(v) => v,
            Err(e) => panic!("tool failed [{}]: {}", e.code, e.message),
        }
    }

    fn ramp_clip() -> Value {
        // Four 2-channel frames on a constant ramp (per-frame
        // delta [1, 2]): every Hermite slope on the ramp equals
        // the delta, so a midpoint sample is exact.
        json!({
            "name": "Ramp",
            "fps": 24,
            "frames": [[0.0, 0.0], [1.0, 2.0], [2.0, 4.0], [3.0, 6.0]],
        })
    }

    fn two_key_guide() -> Value {
        json!({
            "format": "OpenSprite/curves-1",
            "channels": {
                "2": {"keys": [[0.0, 0.0], [1.0, 1.0]], "allowance": 4}
            }
        })
    }

    #[test]
    fn preset_dump_run_is_the_24fps_14_frame_preset() {
        let out = ok(preset_dump(&json!({"preset": "Run"})));
        let clips = out.as_array().expect("array document");
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0]["name"], json!("Run"));
        assert_eq!(clips[0]["fps"], json!(24));
        assert_eq!(clips[0]["frames"].as_array().expect("frames").len(), 14);
    }

    #[test]
    fn sample_midpoint_on_a_ramp_is_exact() {
        let out = ok(clip_sample(&json!({
            "clips": ramp_clip(),
            "frame": 1,
            "progress": 0.5,
            "loop": false,
        })));
        assert_eq!(out["clip"], json!("Ramp"));
        assert_eq!(out["pose"], json!([1.5, 3.0]));
    }

    #[test]
    fn sample_at_zero_progress_is_the_frame_itself() {
        let out = ok(clip_sample(&json!({
            "clips": ramp_clip(),
            "frame": 2,
            "progress": 0.0,
        })));
        assert_eq!(out["pose"], json!([2.0, 4.0]));
    }

    #[test]
    fn guide_eval_two_key_midpoint_is_one_half() {
        let out = ok(guide_eval(&json!({
            "guide": two_key_guide(),
            "channel": 2,
            "t": 0.5,
        })));
        assert_eq!(out["value"], json!(0.5));
    }

    #[test]
    fn inspect_reports_the_document_shape() {
        let out = ok(clip_inspect(&json!({"clips": [ramp_clip()]})));
        assert_eq!(out["count"], json!(1));
        assert_eq!(out["clips"][0]["name"], json!("Ramp"));
        assert_eq!(out["clips"][0]["frames"], json!(4));
        assert_eq!(out["clips"][0]["channels"], json!(2));
        assert_eq!(out["clips"][0]["end"], json!(3));
    }

    #[test]
    fn unknown_preset_is_refused_with_the_names() {
        let err = preset_dump(&json!({"preset": "Nope"})).expect_err("refused");
        assert_eq!(err.code, "document_invalid");
        assert!(err.message.contains("Run"), "{}", err.message);
    }

    #[test]
    fn progress_outside_the_unit_interval_is_refused() {
        let err = clip_sample(&json!({
            "clips": ramp_clip(),
            "frame": 0,
            "progress": 1.5,
        }))
        .expect_err("refused");
        assert_eq!(err.code, "document_invalid");
    }

    #[test]
    fn frame_past_the_clip_end_is_refused_not_a_panic() {
        let err = clip_sample(&json!({
            "clips": ramp_clip(),
            "frame": 4,
            "progress": 0.0,
        }))
        .expect_err("refused");
        assert_eq!(err.code, "document_invalid");
        assert!(err.message.contains("out of range"), "{}", err.message);
    }

    #[test]
    fn absent_guide_channel_is_refused() {
        let err = guide_eval(&json!({
            "guide": two_key_guide(),
            "channel": 7,
            "t": 0.5,
        }))
        .expect_err("refused");
        assert_eq!(err.code, "document_invalid");
        assert!(err.message.contains("no channel 7"), "{}", err.message);
    }

    #[test]
    fn non_document_clips_are_refused() {
        let err = clip_sample(&json!({
            "clips": 42,
            "frame": 0,
            "progress": 0.0,
        }))
        .expect_err("refused");
        assert_eq!(err.code, "document_invalid");
    }

    #[test]
    fn empty_clips_array_is_refused() {
        let err = clip_sample(&json!({
            "clips": [],
            "frame": 0,
            "progress": 0.0,
        }))
        .expect_err("refused");
        assert_eq!(err.code, "document_invalid");
    }

    #[test]
    fn malformed_guide_is_refused() {
        let err = guide_eval(&json!({
            "guide": {"format": "nope", "channels": {}},
            "channel": 2,
            "t": 0.5,
        }))
        .expect_err("refused");
        assert_eq!(err.code, "document_invalid");
    }
}
