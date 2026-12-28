//! Agreement tests (group 27): ardor's param-inject drive
//! profile authoring/validation against the estate spec of
//! record, hatch `param-inject-1.md` (VTuber grill item 1):
//! the fixed estate-faceparams/1 built-in registry, custom
//! parameter rules and caps (300 global / 100 per plugin),
//! InjectParameterData set/add/weight semantics, and the
//! 1000 ms watchdog — refusals under the spec's own errorIDs.
//!
//! Half validation (a spec-conforming profile authors,
//! round-trips through the validator, and resolves to the
//! estate-faceparams/1 default vector), half adversarial (one
//! targeted delta per case, refused by the spec's name).

use ardor::parminject::{drive_profile_author, drive_profile_validate};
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

fn custom(name: &str) -> Value {
    json!({
        "parameterName": name,
        "explanation": "test parameter",
        "min": -1.0,
        "max": 1.0,
        "defaultValue": 0.0,
    })
}

fn author_args() -> Value {
    json!({
        "plugin_name": "TestDriver",
        "plugin_developer": "Estate Tests",
        "capabilities": ["create_parameters", "inject_parameters"],
        "custom_parameters": [custom("ParamCheekPuff")],
        "injection": {
            "faceFound": true,
            "mode": "set",
            "values": [{"id": "ParamCheekPuff", "value": 0.5, "weight": 0.75}],
        },
    })
}

// ---------- validation half ----------

#[test]
fn authored_profile_carries_the_fixed_builtin_registry() {
    let out = ok(drive_profile_author(&author_args()));
    let profile = &out["profile"];
    assert_eq!(profile["format"], "param-inject/1");
    assert_eq!(profile["apiName"], "EstateParamInject");
    assert_eq!(profile["apiVersion"], "1.0");
    assert_eq!(profile["watchdog_ms"], 1000);
    assert_eq!(out["parameter_count"], 12);
    assert_eq!(out["custom_parameter_count"], 1);
    let params = profile["parameters"].as_array().unwrap();
    // The spec §4 built-in table, verbatim and in order.
    let expected = [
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
    for (i, (id, min, max, d)) in expected.iter().enumerate() {
        assert_eq!(params[i]["parameterName"], *id);
        assert_eq!(params[i]["min"], *min);
        assert_eq!(params[i]["max"], *max);
        assert_eq!(params[i]["defaultValue"], *d);
    }
    assert_eq!(params[11]["parameterName"], "ParamCheekPuff");
}

#[test]
fn injection_semantics_round_trip_and_validate() {
    let out = ok(drive_profile_author(&author_args()));
    let inj = &out["profile"]["injection"];
    assert_eq!(inj["mode"], "set");
    assert_eq!(inj["faceFound"], true);
    assert_eq!(inj["values"][0]["weight"], 0.75);
    // The authored profile validates whole, and its resolved
    // vector is the estate-faceparams/1 default map.
    let v = ok(drive_profile_validate(&json!({"profile": out["profile"]})));
    assert_eq!(v["valid"], true);
    assert_eq!(v["parameter_count"], 12);
    assert_eq!(v["resolved_defaults"]["ParamEyeLOpen"], 1.0);
    assert_eq!(v["resolved_defaults"]["ParamCheekPuff"], 0.0);
    // Add mode with a defaulted weight (1.0) also round-trips.
    let mut args = author_args();
    args["injection"] = json!({
        "faceFound": false,
        "mode": "add",
        "values": [{"id": "ParamAngleX", "value": 10.0}],
    });
    let out = ok(drive_profile_author(&args));
    assert_eq!(out["profile"]["injection"]["values"][0]["weight"], 1.0);
    assert!(drive_profile_validate(&json!({"profile": out["profile"]})).is_ok());
}

#[test]
fn injection_values_clamp_to_the_parameter_range() {
    let mut args = author_args();
    args["injection"]["values"] = json!([{"id": "ParamEyeLOpen", "value": 7.5}]);
    let out = ok(drive_profile_author(&args));
    assert_eq!(out["profile"]["injection"]["values"][0]["value"], 1.0);
}

// ---------- adversarial half ----------

#[test]
fn invalid_custom_name_refuses_parameter_invalid() {
    let mut args = author_args();
    args["custom_parameters"] = json!([custom("Bad Name!")]);
    assert_eq!(code(&drive_profile_author(&args)), "parameter_invalid");
    // min >= max, and a default outside the range, are the
    // same named refusal.
    let mut bad = custom("ParamFine");
    bad["min"] = json!(1.0);
    args["custom_parameters"] = json!([bad]);
    assert_eq!(code(&drive_profile_author(&args)), "parameter_invalid");
    let mut bad = custom("ParamFine");
    bad["defaultValue"] = json!(2.0);
    args["custom_parameters"] = json!([bad]);
    assert_eq!(code(&drive_profile_author(&args)), "parameter_invalid");
}

#[test]
fn name_collision_refuses_parameter_exists() {
    // Collision with a built-in.
    let mut args = author_args();
    args["custom_parameters"] = json!([custom("ParamAngleX")]);
    assert_eq!(code(&drive_profile_author(&args)), "parameter_exists");
    // Collision with another custom.
    args["custom_parameters"] = json!([custom("ParamA"), custom("ParamA")]);
    assert_eq!(code(&drive_profile_author(&args)), "parameter_exists");
}

#[test]
fn over_cap_refuses_parameter_cap_exceeded() {
    // 101 customs: past the 100 per-plugin cap.
    let many: Vec<Value> = (0..101).map(|i| custom(&format!("ParamC{i}"))).collect();
    let mut args = author_args();
    args["custom_parameters"] = json!(many);
    assert_eq!(code(&drive_profile_author(&args)), "parameter_cap_exceeded");
    // 301 customs in a validated profile: past the 300 global cap.
    let mut profile = ok(drive_profile_author(&author_args()))["profile"].clone();
    let mut params: Vec<Value> = profile["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p.get("builtin").is_some())
        .cloned()
        .collect();
    params.extend((0..301).map(|i| custom(&format!("ParamG{i}"))));
    profile["parameters"] = json!(params);
    assert_eq!(
        code(&drive_profile_validate(&json!({"profile": profile}))),
        "parameter_cap_exceeded"
    );
}

#[test]
fn unknown_injected_parameter_refuses_parameter_unknown() {
    let mut args = author_args();
    args["injection"]["values"] = json!([{"id": "ParamNope", "value": 0.5}]);
    assert_eq!(code(&drive_profile_author(&args)), "parameter_unknown");
}

#[test]
fn weight_out_of_range_refuses_by_name() {
    let mut args = author_args();
    args["injection"]["values"] = json!([{"id": "ParamAngleX", "value": 0.5, "weight": 1.5}]);
    assert_eq!(code(&drive_profile_author(&args)), "weight_out_of_range");
    args["injection"]["values"] = json!([{"id": "ParamAngleX", "value": 0.5, "weight": -0.1}]);
    assert_eq!(code(&drive_profile_author(&args)), "weight_out_of_range");
}

#[test]
fn capability_and_profile_tampering_refusals() {
    // A capability the host cannot grant.
    let mut args = author_args();
    args["capabilities"] = json!(["create_parameters", "inject_parameters", "teleport"]);
    assert_eq!(code(&drive_profile_author(&args)), "permission_denied");
    // Customs declared without the create_parameters grant.
    args["capabilities"] = json!(["inject_parameters"]);
    assert_eq!(code(&drive_profile_author(&args)), "permission_denied");
    // An altered built-in in a validated profile.
    let mut profile = ok(drive_profile_author(&author_args()))["profile"].clone();
    profile["parameters"][0]["max"] = json!(99.0);
    assert_eq!(
        code(&drive_profile_validate(&json!({"profile": profile}))),
        "parameter_invalid"
    );
    // A watchdog other than the spec's 1000 ms.
    let mut profile = ok(drive_profile_author(&author_args()))["profile"].clone();
    profile["watchdog_ms"] = json!(500);
    assert_eq!(
        code(&drive_profile_validate(&json!({"profile": profile}))),
        "parameter_invalid"
    );
}

// ---------- dispatch ----------

#[test]
fn parminject_tools_route_through_dispatch() {
    let dir = std::env::temp_dir().join(format!("ardor-parminject-test-{}", std::process::id()));
    let mut store = Store::open(&dir).expect("store opens");
    let out = ok(dispatch(&mut store, "drive_profile_author", &author_args()));
    assert_eq!(out["profile"]["format"], "param-inject/1");
    let out = ok(dispatch(
        &mut store,
        "drive_profile_validate",
        &json!({"profile": out["profile"]}),
    ));
    assert_eq!(out["valid"], true);
    // An unadvertised argument key is refused by the contract gate.
    let mut args = author_args();
    args["bogus"] = json!(1);
    assert!(dispatch(&mut store, "drive_profile_author", &args).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
