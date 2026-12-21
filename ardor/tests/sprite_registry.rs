//! Sprite-motion registry (DESIGN §7): validation and
//! adversarial tests for sprite_register / sprite_get, driven
//! through `tools::dispatch` against a scratch store. Roughly
//! half validation, half adversarial, per estate rule.
//!
//! Validation: register → get round-trips the manifest exactly
//! and survives a store reload; an identical re-register is
//! idempotent down to the file bytes. Adversarial: an
//! sfw-labelled manifest is refused `lane_mismatch` (its
//! registry home is the meister store) and writes nothing; an
//! unknown character is refused; malformed manifests (wrong
//! kind, non-canonical hash, empty entry, missing provenance)
//! are refused; a changed re-register is a conflict, never an
//! overwrite, and the stored entry survives it untouched.

use ardor::store::Store;
use ardor::tools::{self, ToolFailure};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

/// SHA-256 of the fixture bytes `abc` (FIPS 180-4 example vector).
const ABC_SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
/// SHA-256 of the empty string.
const EMPTY_SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ardor-sprite-registry-{tag}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn call(store: &mut Store, tool: &str, args: Value) -> Value {
    match tools::dispatch(store, tool, &args) {
        Ok(v) => v,
        Err(e) => panic!("{tool} failed [{}]: {}", e.code, e.message),
    }
}

fn refused(store: &mut Store, tool: &str, args: Value, code: &str) -> ToolFailure {
    let error = tools::dispatch(store, tool, &args).expect_err("refusal");
    assert_eq!(error.code, code, "{}", error.message);
    error
}

/// A store holding project `demo` with cast member `keeper-b`.
fn seeded_store(tag: &str) -> (PathBuf, Store) {
    let root = scratch(tag);
    let mut store = Store::open(&root).unwrap();
    call(
        &mut store,
        "create_project",
        json!({"name": "Registry Demo", "slug": "demo", "rating": "all_ages"}),
    );
    call(
        &mut store,
        "upsert_character",
        json!({"project": "demo", "character": {"id": "keeper-b", "name": "Keeper B"}}),
    );
    (root, store)
}

fn manifest(label: &str) -> Value {
    json!({
        "kind": "sprite-motion",
        "character_id": "keeper-b",
        "rig_hash": EMPTY_SHA,
        "art_hashes": [ABC_SHA],
        "frozen_clip_hashes": [EMPTY_SHA],
        "content_label": label,
        "provenance": "OpenSprite L8 keeper stress test (ADAPTATION-DESIGN §9)",
    })
}

fn register(store: &mut Store, manifest: &Value) -> Value {
    call(
        store,
        "sprite_register",
        json!({"project": "demo", "manifest": manifest}),
    )
}

fn get(store: &mut Store) -> Value {
    call(
        store,
        "sprite_get",
        json!({"project": "demo", "character_id": "keeper-b"}),
    )
}

fn sprites_file(root: &PathBuf) -> PathBuf {
    root.join("demo").join("sprites.json")
}

// ---------- validation ----------

#[test]
fn register_then_get_round_trips_the_manifest() {
    let (root, mut store) = seeded_store("roundtrip");
    let want = manifest("nsfw");
    let body = register(&mut store, &want);
    assert_eq!(body["character_id"], "keeper-b");
    assert_eq!(body["status"], "candidate");

    // The record is on the spine: the sprites document carries
    // it, born candidate with this lane's stamp.
    let text = fs::read_to_string(sprites_file(&root)).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    let record = &doc["registrations"][0];
    assert_eq!(record["record_type"], "ardor_sprite_motion");
    assert_eq!(record["status"], "candidate");
    assert_eq!(record["origin_lane"], "ntranch");
    assert_eq!(record["manifest"], want);

    let got = get(&mut store);
    assert_eq!(got["manifest"], want, "manifest must round-trip exactly");
    assert_eq!(got["status"], "candidate");

    // A fresh store over the same root reads it back: the
    // registration is persisted state, not session state.
    let mut reopened = Store::open(&root).unwrap();
    let got = get(&mut reopened);
    assert_eq!(got["manifest"], want);
}

#[test]
fn identical_reregister_is_idempotent() {
    let (root, mut store) = seeded_store("idem");
    let want = manifest("nsfw");
    register(&mut store, &want);
    let bytes_before = fs::read(sprites_file(&root)).unwrap();
    register(&mut store, &want);
    let bytes_after = fs::read(sprites_file(&root)).unwrap();
    assert_eq!(bytes_before, bytes_after, "record must not change");
}

// ---------- adversarial ----------

#[test]
fn sfw_manifest_is_refused_and_writes_nothing() {
    let (root, mut store) = seeded_store("sfw");
    let bytes_before = fs::read(sprites_file(&root)).unwrap();
    refused(
        &mut store,
        "sprite_register",
        json!({"project": "demo", "manifest": manifest("sfw")}),
        "lane_mismatch",
    );
    assert_eq!(
        fs::read(sprites_file(&root)).unwrap(),
        bytes_before,
        "a refused call writes nothing"
    );
}

#[test]
fn unknown_character_is_refused() {
    let (root, mut store) = seeded_store("unknown");
    let bytes_before = fs::read(sprites_file(&root)).unwrap();
    let mut m = manifest("nsfw");
    m["character_id"] = json!("ghost");
    refused(
        &mut store,
        "sprite_register",
        json!({"project": "demo", "manifest": m}),
        "unknown_character",
    );
    assert_eq!(
        fs::read(sprites_file(&root)).unwrap(),
        bytes_before,
        "a refused call writes nothing"
    );
}

#[test]
fn malformed_manifests_are_refused() {
    let (root, mut store) = seeded_store("malformed");
    let bytes_before = fs::read(sprites_file(&root)).unwrap();
    // Wrong kind.
    let mut m = manifest("nsfw");
    m["kind"] = json!("asset");
    refused(
        &mut store,
        "sprite_register",
        json!({"project": "demo", "manifest": m}),
        "invalid_record",
    );
    // Uppercase (non-canonical) hash.
    let mut m = manifest("nsfw");
    m["rig_hash"] = json!(EMPTY_SHA.to_uppercase());
    refused(
        &mut store,
        "sprite_register",
        json!({"project": "demo", "manifest": m}),
        "invalid_content_hash",
    );
    // Entry registering nothing.
    let mut m = manifest("nsfw");
    m["art_hashes"] = json!([]);
    m["frozen_clip_hashes"] = json!([]);
    refused(
        &mut store,
        "sprite_register",
        json!({"project": "demo", "manifest": m}),
        "invalid_record",
    );
    // Missing provenance.
    let mut m = manifest("nsfw");
    m["provenance"] = json!("");
    refused(
        &mut store,
        "sprite_register",
        json!({"project": "demo", "manifest": m}),
        "provenance_required",
    );
    assert_eq!(
        fs::read(sprites_file(&root)).unwrap(),
        bytes_before,
        "refusals write nothing"
    );
}

#[test]
fn changed_reregister_is_a_conflict_and_the_entry_survives() {
    let (root, mut store) = seeded_store("conflict");
    let want = manifest("nsfw");
    register(&mut store, &want);
    let bytes_before = fs::read(sprites_file(&root)).unwrap();
    let mut changed = manifest("nsfw");
    changed["frozen_clip_hashes"] = json!([ABC_SHA]);
    refused(
        &mut store,
        "sprite_register",
        json!({"project": "demo", "manifest": changed}),
        "conflict",
    );
    let bytes_after = fs::read(sprites_file(&root)).unwrap();
    assert_eq!(
        bytes_before, bytes_after,
        "the entry must survive untouched"
    );
    let got = get(&mut store);
    assert_eq!(
        got["manifest"], want,
        "the original entry survives the refused overwrite"
    );
}

#[test]
fn get_without_registration_is_not_found() {
    let (_root, mut store) = seeded_store("absent");
    refused(
        &mut store,
        "sprite_get",
        json!({"project": "demo", "character_id": "keeper-b"}),
        "not_found",
    );
}
