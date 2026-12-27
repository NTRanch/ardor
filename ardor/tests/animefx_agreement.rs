//! Agreement tests (group 26): ardor's animefx authoring
//! validators against torogao's landed effect loaders of
//! record — jiggle.rs `JiggleSet::validate` (torogao-render3d),
//! spec.rs `StagingDoc::parse` (torogao-game3d, incl. the B5
//! hitstop verb), validate.rs (torogao-segments camera shake),
//! spec.rs `ParticleSpec::from_json` (torogao-particles, B4),
//! and `EffectStack::parse` (torogao-postfx, B8).
//!
//! Half validation (documents the engines accept pass here,
//! with the engines' derived values), half adversarial (one
//! targeted delta per case, refused with the counterpart code
//! — for particles, torogao's own TG-PART-* code verbatim).

use ardor::animefx::{
    fx_jiggle_author, fx_particles_author, fx_postfx_author, fx_shake_author, fx_staging_author,
};
use ardor::store::Store;
use ardor::tools::dispatch;
use serde_json::{Value, json};

fn ok(r: Result<Value, ardor::tools::ToolFailure>) -> Value {
    r.unwrap_or_else(|e| panic!("expected Ok, got {}: {}", e.code, e.message))
}

fn code(r: &Result<Value, ardor::tools::ToolFailure>) -> String {
    match r {
        Ok(_) => panic!("expected a refusal, got Ok"),
        Err(e) => e.code.clone(),
    }
}

fn region(name: &str) -> Value {
    json!({
        "name": name,
        "anchor_bone": "chest",
        "bones": ["chest", "chest_l"],
        "damping_ratio": 0.7,
        "response_seconds": 0.35,
        "mass_proxy": 1.0,
        "amplitude_cap_m": 0.05,
    })
}

// ---------- jiggle ----------

#[test]
fn jiggle_document_validates_with_loader_derived_constants() {
    let out = ok(fx_jiggle_author(&json!({"regions": [region("chest")]})));
    assert_eq!(out["document"]["format"], "torogao-jiggle/1");
    assert_eq!(out["region_count"], 1);
    let omega = 2.0 * std::f64::consts::PI / 0.35;
    let stiffness = out["derived"][0]["stiffness"].as_f64().unwrap();
    assert!((stiffness - omega * omega).abs() < 1e-9);
    let damping = out["derived"][0]["damping_coefficient"].as_f64().unwrap();
    assert!((damping - 2.0 * 0.7 * omega).abs() < 1e-9);
}

#[test]
fn jiggle_refusals_match_the_loader() {
    // Damping ratio 0: the loader's (0, 2] band refuses it.
    let mut r = region("chest");
    r["damping_ratio"] = json!(0.0);
    assert_eq!(
        code(&fx_jiggle_author(&json!({"regions": [r]}))),
        "param_out_of_range"
    );
    // Response below the 240 Hz contract floor of 0.05 s.
    let mut r = region("chest");
    r["response_seconds"] = json!(0.01);
    assert_eq!(
        code(&fx_jiggle_author(&json!({"regions": [r]}))),
        "param_out_of_range"
    );
    // Duplicate region names.
    assert_eq!(
        code(&fx_jiggle_author(
            &json!({"regions": [region("chest"), region("chest")]})
        )),
        "duplicate_region"
    );
    // A region naming no bones.
    let mut r = region("chest");
    r["bones"] = json!([]);
    assert_eq!(
        code(&fx_jiggle_author(&json!({"regions": [r]}))),
        "empty_region"
    );
    // Unknown field: the loader denies unknown fields.
    let mut r = region("chest");
    r["stiffness"] = json!(40.0);
    assert_eq!(
        code(&fx_jiggle_author(&json!({"regions": [r]}))),
        "unknown_field"
    );
}

// ---------- staging ----------

fn staging_doc() -> Value {
    json!({
        "id": "finisher",
        "duration_ticks": 120,
        "steps": [
            {"at": 10, "do": "play", "target": "hero", "state": "attack"},
            {"at": 30, "do": "hitbox_on", "target": "hero", "collider": "fist", "damage": 10},
            {"at": 30, "do": "hitstop", "ticks": 6},
            {"at": 36, "do": "hitbox_off", "target": "hero", "collider": "fist"},
            {"at": 40, "do": "camera", "keys": [
                {"tick": 40, "pos": [0.0, 2.0, 6.0], "look_at": "grunt"}
            ]},
            {"at": 50, "do": "event", "name": "impact"},
        ],
    })
}

#[test]
fn staging_with_hitstop_validates_and_accounts() {
    let out = ok(fx_staging_author(&staging_doc()));
    assert_eq!(out["document"]["format"], "game3d/1");
    assert_eq!(out["document"]["kind"], "staging");
    assert_eq!(out["step_count"], 6);
    assert_eq!(out["hitstop_steps"], 1);
    assert_eq!(out["hitstop_ticks_total"], 6);
}

#[test]
fn staging_refusals_match_the_loader() {
    // `shake` is NOT a game3d verb: the loader refuses it by
    // name, and so does ardor (shake lives in segments data).
    let mut d = staging_doc();
    d["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"at": 60, "do": "shake", "ticks": 6}));
    assert_eq!(code(&fx_staging_author(&d)), "unknown_verb");
    // Hitstop without its ticks field: a missing-field refusal.
    let mut d = staging_doc();
    d["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"at": 60, "do": "hitstop"}));
    assert!(fx_staging_author(&d).is_err());
    // A field outside the verb's strict set is refused.
    let mut d = staging_doc();
    d["steps"][2]["speed"] = json!(0.5);
    assert_eq!(code(&fx_staging_author(&d)), "unknown_field");
}

// ---------- shake (segments camera data) ----------

#[test]
fn shake_fragment_validates() {
    let out = ok(fx_shake_author(&json!({
        "intensity": 0.25, "duration_frames": 4, "segment_duration_frames": 10,
    })));
    assert_eq!(out["camera"]["shake_intensity"], 0.25);
    assert_eq!(out["camera"]["shake_duration_frames"], 4);
}

#[test]
fn shake_refusals_match_the_segments_validator() {
    assert_eq!(
        code(&fx_shake_author(&json!({
            "intensity": -0.5, "duration_frames": 4, "segment_duration_frames": 10,
        }))),
        "shake_intensity_invalid"
    );
    assert_eq!(
        code(&fx_shake_author(&json!({
            "intensity": 0.5, "duration_frames": 12, "segment_duration_frames": 10,
        }))),
        "shake_duration_exceeds_segment"
    );
}

// ---------- particles ----------

/// The B4 specimen shape: Yusha system 50 (level19) as a
/// torogao-particles/1 document (values in the B4 account).
fn yusha_spec() -> Value {
    json!({
        "format": "torogao-particles/1",
        "name": "yusha-level19",
        "seed": 0,
        "step_hz": 60,
        "duration_frames": 300,
        "looping": true,
        "max_particles": 1000,
        "emitter": {"position": [0.0, 0.0, 0.0], "rate_per_sec": 10.0, "bursts": []},
        "shape": {
            "geometry": {"kind": "box", "half_extents": [1.67, 2.565, 0.5]},
            "direction": [0.0, 2.0, 0.0],
            "spread_deg": 0.0,
            "random_position_amount": 0.65,
        },
        "initial": {
            "lifetime_sec": {"kind": "constant", "value": 10.0},
            "speed": {"kind": "constant", "value": 1.0},
            "size": 1.0,
            "color": [0.9481132, 0.999052, 1.0, 1.0],
            "gravity_modifier": 0.05,
            "damping": 0.0,
        },
        "color_over_life": {
            "color": [[0.0, [1.0, 1.0, 1.0]], [1.0, [1.0, 1.0, 1.0]]],
            "alpha": [[0.0, 1.0], [1.0, 0.0]],
        },
        "sprite": {"name": "Default-Particle", "uv": [0.0, 0.0, 1.0, 1.0]},
    })
}

#[test]
fn particles_specimen_validates_and_normalises() {
    let out = ok(fx_particles_author(&json!({"spec": yusha_spec()})));
    let doc = &out["document"];
    assert_eq!(doc["format"], "torogao-particles/1");
    // The loader normalises the direction once, at load.
    assert_eq!(doc["shape"]["direction"], json!([0.0, 1.0, 0.0]));
    assert_eq!(out["census"]["color_over_life_keys"], 2);
    assert_eq!(out["census"]["alpha_over_life_keys"], 2);
}

#[test]
fn particles_refusals_carry_torogaos_codes() {
    let mut s = yusha_spec();
    s["format"] = json!("torogao-particles/2");
    assert_eq!(
        code(&fx_particles_author(&json!({"spec": s}))),
        "TG-PART-001"
    );

    // Donut: the one census shape not built, refused by name.
    let mut s = yusha_spec();
    s["shape"]["geometry"] = json!({"kind": "donut", "radius": 1.0});
    assert_eq!(
        code(&fx_particles_author(&json!({"spec": s}))),
        "TG-PART-003"
    );

    // A census module the subset does not build, named under extensions.
    let mut s = yusha_spec();
    s["extensions"] = json!({"NoiseModule": {}});
    assert_eq!(
        code(&fx_particles_author(&json!({"spec": s}))),
        "TG-PART-004"
    );

    // Non-monotonic over-life key times.
    let mut s = yusha_spec();
    s["size_over_life"] = json!([[0.5, 1.0], [0.25, 2.0]]);
    assert_eq!(
        code(&fx_particles_author(&json!({"spec": s}))),
        "TG-PART-005"
    );

    // A burst outside the emitter cycle.
    let mut s = yusha_spec();
    s["emitter"]["bursts"] = json!([{"frame": 300, "count": 5}]);
    assert_eq!(
        code(&fx_particles_author(&json!({"spec": s}))),
        "TG-PART-006"
    );

    // Zero emission direction.
    let mut s = yusha_spec();
    s["shape"]["direction"] = json!([0.0, 0.0, 0.0]);
    assert_eq!(
        code(&fx_particles_author(&json!({"spec": s}))),
        "TG-PART-007"
    );

    // Unknown top-level field: the loader denies unknown fields.
    let mut s = yusha_spec();
    s["trail"] = json!(true);
    assert_eq!(
        code(&fx_particles_author(&json!({"spec": s}))),
        "TG-PART-008"
    );

    // Inverted range.
    let mut s = yusha_spec();
    s["initial"]["speed"] = json!({"kind": "between", "min": 2.0, "max": 1.0});
    assert_eq!(
        code(&fx_particles_author(&json!({"spec": s}))),
        "TG-PART-002"
    );
}

// ---------- postfx ----------

#[test]
fn postfx_cues_validate_with_title_defaults() {
    let out = ok(fx_postfx_author(&json!({"lines": [
        "# a comment line",
        "",
        "blur",
        "glitch seed=7",
        "vignette_noise",
        "darkness percent=40",
        "fill r=10 g=20 b=30 a=128",
    ]})));
    assert_eq!(out["effect_count"], 5);
    assert_eq!(
        out["cue_text"],
        "blur radius=2\nglitch seed=7 max_shift=6\nvignette_noise seed=1 vignette_milli=450 noise_milli=90\ndarkness percent=40\nfill r=10 g=20 b=30 a=128"
    );
    assert_eq!(out["stack"][0]["radius"], 2);
}

#[test]
fn postfx_refusals_match_the_parser() {
    // Unknown effect, refused with its line number.
    let r = fx_postfx_author(&json!({"lines": ["blur", "warp speed=2"]}));
    assert_eq!(code(&r), "postfx_cue_invalid");
    // Percent channel above 100.
    assert_eq!(
        code(&fx_postfx_author(&json!({"lines": ["mosaic percent=101"]}))),
        "postfx_cue_invalid"
    );
    // Malformed pair (no '=').
    assert_eq!(
        code(&fx_postfx_author(&json!({"lines": ["blur radius"]}))),
        "postfx_cue_invalid"
    );
    // Unknown parameter key (ardor-side strictness, named in
    // the module doc: the parser would silently ignore it).
    assert_eq!(
        code(&fx_postfx_author(&json!({"lines": ["blur radisu=2"]}))),
        "postfx_cue_invalid"
    );
}

// ---------- dispatch ----------

#[test]
fn animefx_tools_route_through_dispatch() {
    let dir = std::env::temp_dir().join(format!("ardor-animefx-test-{}", std::process::id()));
    let mut store = Store::open(&dir).expect("store opens");
    let out = dispatch(
        &mut store,
        "fx_jiggle_author",
        &json!({"regions": [region("chest")]}),
    );
    let out = ok(out);
    assert_eq!(out["document"]["format"], "torogao-jiggle/1");
    let out = dispatch(
        &mut store,
        "fx_postfx_author",
        &json!({"lines": ["scanline"]}),
    );
    let out = ok(out);
    assert_eq!(out["cue_text"], "scanline darken_milli=350");
    // An unadvertised argument key is refused by the contract gate.
    let r = dispatch(
        &mut store,
        "fx_shake_author",
        &json!({"intensity": 0.5, "duration_frames": 2, "segment_duration_frames": 9, "bogus": 1}),
    );
    assert!(r.is_err());
}
