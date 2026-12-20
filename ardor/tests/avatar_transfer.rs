//! The avatar-transfer adapter, exercised through ardor's real
//! dispatch (contract gate included). The fixture
//! (`tests/fixtures/avatar_pair.json`) and every expectation
//! below are the shared conformance set: the same fixture bytes
//! and the same assertions run against meister's in-tree copy
//! of the core, proving the two makers carry the same
//! capability. Expectations are hand-derived from the core's
//! SPEC.md (see crates/avatar-transfer-core/tests/document.rs
//! for the derivation).

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::Value;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-avatar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ok(r: Result<Value, ToolFailure>) -> Value {
    match r {
        Ok(v) => v,
        Err(e) => panic!("tool failed [{}]: {}", e.code, e.message),
    }
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/avatar_pair.json"))
        .expect("the conformance fixture parses")
}

/// The shared conformance assertions, identical in meister's suite.
fn assert_shared_conformance(body: &Value) {
    let report = &body["report"];
    assert_eq!(report["transforms_copied"], serde_json::json!(6));
    assert_eq!(report["components_copied"], serde_json::json!(3));
    assert_eq!(report["components_removed"], serde_json::json!(0));
    assert_eq!(report["renderers_updated"], serde_json::json!(2));
    assert_eq!(report["blendshape_weights_copied"], serde_json::json!(2));
    assert_eq!(report["missing_removed"], serde_json::json!(0));
    assert_eq!(report["missing_counted"], serde_json::json!(0));
    assert_eq!(
        report["created_nodes"],
        serde_json::json!(["Anim", "Armature", "Cap"])
    );
    assert_eq!(report["deleted_nodes"], serde_json::json!(["Junk"]));
    assert_eq!(
        report["produced_assets"],
        serde_json::json!([
            "Assets/AvatarDataTransfer/TgtAvatar/wave_ADT.anim",
            "Assets/AvatarDataTransfer/TgtAvatar/FX_ADT.controller"
        ])
    );
    assert_eq!(
        report["scale_diagnosis"],
        serde_json::json!({ "source_scale_x": 1.0, "target_scale_x": 100.0, "ratio": 100.0 })
    );
    let target = &body["target"];
    assert_eq!(target["nodes"][4], Value::Null);
    let body_node = target["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == serde_json::json!("Body"))
        .expect("Body present");
    assert_eq!(
        body_node["components"][0]["blend_weights"],
        serde_json::json!([20.0, 80.0])
    );
    assert_eq!(
        body_node["components"][0]["materials"],
        serde_json::json!([7])
    );
}

#[test]
fn avatar_transfer_matches_the_shared_conformance_expectations() {
    let mut store = Store::open(&scratch("conformance")).unwrap();
    let body = ok(dispatch(&mut store, "avatar_transfer", &fixture()));
    assert_shared_conformance(&body);
}

#[test]
fn malformed_document_is_a_typed_error_not_a_panic() {
    let mut store = Store::open(&scratch("malformed")).unwrap();
    let mut doc = fixture();
    doc["source"]["nodes"][0]["bogus"] = serde_json::json!(1);
    let err = dispatch(&mut store, "avatar_transfer", &doc).unwrap_err();
    assert_eq!(err.code, "document_invalid");
    assert!(!err.is_params);
}

#[test]
fn the_contract_gate_refuses_undeclared_argument_keys() {
    let mut store = Store::open(&scratch("gate")).unwrap();
    let mut doc = fixture();
    doc["undeclared"] = serde_json::json!(true);
    let err = dispatch(&mut store, "avatar_transfer", &doc).unwrap_err();
    assert!(
        err.is_params,
        "contract refusal is a params failure: [{}] {}",
        err.code, err.message
    );
}
