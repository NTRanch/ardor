//! Group 31 agreement tests: ITEM5-SPEC oracles at 1e-4, plus
//! adversarial refusals (at least half of this battery).
use ardor::persona::*;
use serde_json::{Value, json};

fn ok<T>(r: Result<T, ardor::tools::ToolFailure>) -> T {
    r.unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message))
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-4, "{a} vs {b}");
}
fn get(v: &Value, id: &str) -> f64 {
    v["p"][id].as_f64().unwrap_or(f64::NAN)
}
fn map(weights: Vec<f64>) -> Value {
    ok(persona_arkit_map(&json!({"weights": weights})))
}

#[test]
fn oracle_all_zeros() {
    let v = map(vec![0.0; 52]);
    close(get(&v, "ParamMouthOpenY"), 0.0);
    close(get(&v, "ParamJawOpen"), 0.0);
    close(get(&v, "ParamMouthForm"), 0.5);
    close(get(&v, "ParamMouthShrug"), 0.0);
    close(get(&v, "ParamMouthFunnel"), 0.0);
    close(get(&v, "ParamMouthPuckerWiden"), 0.0);
    close(get(&v, "ParamMouthPressLipOpen"), 0.0);
    close(get(&v, "ParamMouthX"), 0.0);
    close(get(&v, "ParamCheekPuffC"), 0.0);
    close(get(&v, "ParamEyeLOpen"), 1.0);
    close(get(&v, "ParamEyeROpen"), 1.0);
    close(get(&v, "ParamBrowLY"), 0.0);
    close(get(&v, "ParamBrowRY"), 0.0);
}

#[test]
fn oracle_planted_weights() {
    let mut w = vec![0.0; 52];
    w[17] = 0.5;
    let v = map(w.clone());
    close(get(&v, "ParamJawOpen"), 0.75);
    close(get(&v, "ParamMouthOpenY"), 0.75);
    w[18] = 1.0;
    w[17] = 1.0;
    close(get(&map(w), "ParamMouthOpenY"), 0.0);
    let mut w = vec![0.0; 52];
    w[23] = 0.8;
    w[24] = 0.8;
    close(get(&map(w), "ParamMouthForm"), 0.9);
    let mut w = vec![0.0; 52];
    w[25] = 0.8;
    w[26] = 0.8;
    close(get(&map(w), "ParamMouthForm"), 0.1);
    let mut w = vec![0.0; 52];
    w[20] = 0.7;
    close(get(&map(w), "ParamMouthPuckerWiden"), -0.7);
    let mut w = vec![0.0; 52];
    w[0] = 1.0;
    close(get(&map(w), "ParamEyeLOpen"), 0.0);
    let mut w = vec![0.0; 52];
    w[6] = 1.0;
    close(get(&map(w), "ParamEyeLOpen"), 2.0);
    let mut w = vec![0.0; 52];
    w[44] = 0.6;
    close(get(&map(w), "ParamBrowLY"), 0.6);
}

#[test]
fn oracle_all_ones_in_range() {
    let v = map(vec![1.0; 52]);
    for (id, lo, hi, _) in PARAM_IDS {
        let x = get(&v, id);
        assert!(x >= lo as f64 - 1e-4 && x <= hi as f64 + 1e-4, "{id}={x}");
    }
}

// ---- adversarial: ARKit ----

#[test]
fn adv_arkit_wrong_length_refused() {
    assert!(persona_arkit_map(&json!({"weights": vec![0.0; 51]})).is_err());
    assert!(persona_arkit_map(&json!({"weights": vec![0.0; 53]})).is_err());
    assert!(persona_arkit_map(&json!({"weights": "nope"})).is_err());
    assert!(persona_arkit_map(&json!({})).is_err());
}

#[test]
fn adv_arkit_non_finite_refused() {
    // JSON cannot carry NaN; a null entry is the reachable shape.
    let mut w = vec![json!(0.0); 52];
    w[3] = Value::Null;
    assert!(persona_arkit_map(&json!({"weights": w})).is_err());
}

// ---- phoneme bake ----

#[test]
fn phoneme_bake_timing_and_poses() {
    let v = persona_phoneme_bake(&json!({"tokens": [
        {"phonemes": "kæt", "start_ts": 1.0, "end_ts": 1.9}
    ]}))
    .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    let frames = v["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 3);
    close(frames[0]["t"].as_f64().unwrap(), 1.0);
    close(frames[1]["t"].as_f64().unwrap(), 1.3);
    close(frames[2]["t"].as_f64().unwrap(), 1.6);
    // k: press_lip 0.2, cheek_puff 0.4 (ITEM5-SPEC.json table)
    close(
        frames[0]["p"]["ParamMouthPressLipOpen"].as_f64().unwrap(),
        0.2,
    );
    close(frames[0]["p"]["ParamCheekPuffC"].as_f64().unwrap(), 0.4);
    // æ: open_y 0.7
    close(frames[1]["p"]["ParamMouthOpenY"].as_f64().unwrap(), 0.7);
}

#[test]
fn phoneme_unknown_and_stress_marks() {
    // Unknown char -> Neutral (all zeros); stress marks skipped.
    let v = persona_phoneme_bake(&json!({"tokens": [
        {"phonemes": "ˈZː", "start_ts": 0.0, "end_ts": 0.5}
    ]}))
    .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    let frames = v["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 1);
    close(frames[0]["p"]["ParamMouthOpenY"].as_f64().unwrap(), 0.0);
    assert_eq!(split_phonemes("SIL").len(), 3, "source splits char by char");
}

#[test]
fn adv_phoneme_reversed_token_refused() {
    assert!(
        persona_phoneme_bake(&json!({"tokens": [
            {"phonemes": "a", "start_ts": 2.0, "end_ts": 1.0}
        ]}))
        .is_err()
    );
    assert!(persona_phoneme_bake(&json!({"tokens": "nope"})).is_err());
}

// ---- emotion spec ----

#[test]
fn spec_author_full_set_and_hash_stable() {
    let a = persona_emotion_spec_author(&json!({}))
        .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    assert_eq!(a["tag_count"], 17);
    let b = persona_emotion_spec_author(&json!({}))
        .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    assert_eq!(a["sha256"], b["sha256"]);
    let v = persona_emotion_spec_validate(&json!({"spec": a["spec"]}))
        .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    assert_eq!(v["sha256"], a["sha256"]);
}

#[test]
fn adv_spec_unknown_tag_refused() {
    let r = persona_emotion_spec_author(&json!({"tags": ["🚀"]}));
    assert!(r.is_err());
}

#[test]
fn adv_spec_malformed_and_bad_hold_refused() {
    assert!(persona_emotion_spec_validate(&json!({"spec": "{not json"})).is_err());
    let mut spec = ok(persona_emotion_spec_author(&json!({})))["spec"].clone();
    spec["hold_seconds"] = json!(0);
    assert!(persona_emotion_spec_validate(&json!({"spec": spec})).is_err());
    let mut spec = ok(persona_emotion_spec_author(&json!({})))["spec"].clone();
    spec["hold_seconds"] = json!(-1.0);
    assert!(persona_emotion_spec_validate(&json!({"spec": spec})).is_err());
}

#[test]
fn adv_spec_duplicate_and_wrong_mapping_refused() {
    let base = ok(persona_emotion_spec_author(&json!({})))["spec"].clone();
    let mut dup = base.clone();
    let first = dup["tags"][0].clone();
    dup["tags"].as_array_mut().unwrap().push(first);
    assert!(persona_emotion_spec_validate(&json!({"spec": dup})).is_err());
    let mut wrong = base;
    wrong["tags"][0]["expression"] = json!("invented");
    assert!(persona_emotion_spec_validate(&json!({"spec": wrong})).is_err());
}

// ---- emotion mapper ----

fn seg(text_ws: Vec<(&str, &str, f64)>) -> Value {
    json!([{"tokens": text_ws.iter().map(|(t, w, s)| json!({"text": t, "whitespace": w, "start_ts": s})).collect::<Vec<_>>()}])
}

#[test]
fn emotion_offset_zero_and_revert() {
    let v = persona_emotion_map(&json!({
        "text": "[EMOTION:😊]hello world",
        "segments": seg(vec![("hello", " ", 0.5), ("world", "", 1.0)])
    }))
    .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    assert_eq!(v["clean_text"], "hello world");
    assert_eq!(v["markers"][0]["offset"], 0);
    assert_eq!(v["events"][0]["expression"], "happy");
    close(v["events"][0]["t"].as_f64().unwrap(), 0.5);
    // revert at 0.5 + 3.0 to neutral/Talking
    let rev = v["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["revert"] == true)
        .unwrap();
    close(rev["t"].as_f64().unwrap(), 3.5);
    assert_eq!(rev["expression"], "neutral");
    assert_eq!(rev["motion_group"], "Talking");
}

#[test]
fn emotion_adjacent_tags_override() {
    let v = persona_emotion_map(&json!({
        "text": "[EMOTION:😊][EMOTION:😢]hi",
        "segments": seg(vec![("hi", "", 2.0)])
    }))
    .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    assert_eq!(v["markers"].as_array().unwrap().len(), 2);
    // Both fire on the same token; no revert between them.
    let reverts = v["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["revert"] == true)
        .count();
    assert_eq!(reverts, 1);
}

#[test]
fn emotion_late_segment_cursor() {
    // Tag sits in the second segment's span: the cursor must
    // carry across segments for it to fire at segment 2's token.
    let segments = json!([
        {"tokens": [{"text": "one", "whitespace": " ", "start_ts": 0.0}]},
        {"tokens": [{"text": "two", "whitespace": "", "start_ts": 5.0}]}
    ]);
    let v = persona_emotion_map(&json!({
        "text": "one [EMOTION:🔥]two",
        "segments": segments
    }))
    .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    assert_eq!(v["events"][0]["expression"], "passionate");
    close(v["events"][0]["t"].as_f64().unwrap(), 5.0);
}

#[test]
fn emotion_empty_tag_warns_and_strips() {
    let v = persona_emotion_map(&json!({"text": "a[EMOTION:]b"}))
        .unwrap_or_else(|e| panic!("tool failed {}: {}", e.code, e.message));
    assert_eq!(v["clean_text"], "ab");
    assert_eq!(v["warnings"].as_array().unwrap().len(), 1);
    assert!(v["markers"].as_array().unwrap().is_empty());
}

#[test]
fn adv_emotion_unknown_tag_refused() {
    assert!(persona_emotion_map(&json!({"text": "[EMOTION:🚀]hi"})).is_err());
}

#[test]
fn adv_emotion_malformed_args_refused() {
    assert!(persona_emotion_map(&json!({"text": 42})).is_err());
    assert!(persona_emotion_map(&json!({})).is_err());
    assert!(
        persona_emotion_map(&json!({
            "text": "hi", "segments": [{"no_tokens": []}]
        }))
        .is_err()
    );
}
