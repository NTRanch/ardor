//! Dispatch-level tests for the UI reference corpus
//! (group 23, lane opengame-re-20261231 GRILL.md SS C.7):
//! half validation (seed counts reconciled mechanically against
//! the corpus file, facet + paging parity, clip carriage),
//! half adversarial (planted-bad honest empty, misspelt facet
//! values with did-you-mean, unnamed arguments refused with the
//! accepted set named, enrolment refusals leaving the corpus
//! file byte-identical).

use std::path::{Path, PathBuf};

use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-uiref-{name}-{}", std::process::id()));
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

fn call(store: &mut Store, tool: &str, args: Value) -> Result<Value, ToolFailure> {
    dispatch(store, tool, &args)
}

/// A valid new set payload (estate fixture material only).
fn new_set(slug: &str) -> Value {
    json!({
        "slug": slug,
        "title": "Enrolment Fixture Set",
        "project": null,
        "style": "vector",
        "genres": ["puzzle"],
        "platforms": ["pc"],
        "era": "contemporary",
        "view": "fixed",
        "look": "Synthetic enrolment fixture set.",
        "avg_colour": null,
        "origin_lane": "ntranch",
        "content_label": "nsfw",
        "screens": [{
            "slug": "fixture-inventory",
            "type": "inventory",
            "label": "Enrolment fixture inventory screen",
            "media_hash": "a".repeat(64),
            "generated_with": {"tool": "uiref-test", "version": "1"}
        }]
    })
}

fn corpus_bytes(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join("uiref.json")).unwrap()
}

#[test]
fn counts_reconcile_with_corpus_file() {
    let dir = scratch("counts");
    let mut store = Store::open(&dir).unwrap();
    let listed = ok(call(&mut store, "uiref_list_types", json!({})));
    // Mechanical count over the corpus file itself (parser count,
    // not the tool's tally restated).
    let text = std::fs::read_to_string(dir.join("uiref.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let sets = file["sets"].as_array().unwrap();
    let screens: usize = sets
        .iter()
        .map(|s| s["screens"].as_array().unwrap().len())
        .sum();
    let clips = sets.iter().filter(|s| !s["clip"].is_null()).count();
    assert_eq!(listed["counts"]["sets"], sets.len());
    assert_eq!(listed["counts"]["screens"], screens);
    assert_eq!(listed["counts"]["sets_with_video"], clips);
    assert!(
        sets.len() >= 12,
        "seed target: >= 12 sets, got {}",
        sets.len()
    );
    assert!(screens >= 60, "seed target: >= 60 screens, got {screens}");
    assert!(clips >= 3, "seed target: >= 3 clip sets, got {clips}");
    // Taxonomy shape: 8 categories / 29 types.
    let cats = listed["taxonomy"]["categories"].as_array().unwrap();
    assert_eq!(cats.len(), 8);
    let types: usize = cats
        .iter()
        .map(|c| c["types"].as_array().unwrap().len())
        .sum();
    assert_eq!(types, 29);
    // Every taxonomy type appears at least once in the seed.
    for cat in cats {
        for t in cat["types"].as_array().unwrap() {
            let key = t["key"].as_str().unwrap();
            let found = sets.iter().any(|s| {
                s["screens"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|sc| sc["type"] == key)
            });
            assert!(found, "seed covers type {key}");
        }
    }
    assert!(listed["licence"].as_str().unwrap().contains("estate"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn planted_bad_query_is_honest_empty() {
    let dir = scratch("bad");
    let mut store = Store::open(&dir).unwrap();
    let sets = ok(call(
        &mut store,
        "uiref_search_sets",
        json!({"query": "zzz-no-such-set-qqq"}),
    ));
    assert_eq!(sets["total_sets"], 0);
    assert_eq!(sets["results"], json!([]));
    assert!(sets["licence"].is_string());
    let screens = ok(call(
        &mut store,
        "uiref_search_screens",
        json!({"query": "zzz-no-such-screen-qqq"}),
    ));
    assert_eq!(screens["total_screens"], 0);
    assert_eq!(screens["results"], json!([]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn did_you_mean_parity() {
    let dir = scratch("dym");
    let mut store = Store::open(&dir).unwrap();
    let all = ok(call(
        &mut store,
        "uiref_search_screens",
        json!({"limit": 100}),
    ));
    let misspelt = ok(call(
        &mut store,
        "uiref_search_screens",
        json!({"type": ["inventori"], "limit": 100}),
    ));
    assert_eq!(misspelt["not_understood"], json!(["type \"inventori\""]));
    assert_eq!(misspelt["did_you_mean"]["inventori"], "inventory");
    // The bad value is excluded, the search still runs unfiltered.
    assert_eq!(misspelt["total_screens"], all["total_screens"]);
    // A value with no close match gets no invented suggestion.
    let alien = ok(call(
        &mut store,
        "uiref_search_screens",
        json!({"type": ["zzzzzz"]}),
    ));
    assert_eq!(alien["not_understood"], json!(["type \"zzzzzz\""]));
    assert!(alien["did_you_mean"].as_object().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn argument_discipline_names_accepted_set() {
    let dir = scratch("args");
    let mut store = Store::open(&dir).unwrap();
    let err = call(&mut store, "uiref_search_sets", json!({"q": "x"})).unwrap_err();
    assert!(err.is_params);
    assert!(
        err.message.contains("unknown argument: q")
            && err.message.contains("accepted:")
            && err.message.contains("query")
            && err.message.contains("has_video"),
        "refusal names the accepted set: {}",
        err.message
    );
    let err = call(&mut store, "uiref_search_sets", json!({"limit": "twenty"})).unwrap_err();
    assert!(err.is_params);
    let err = call(&mut store, "uiref_nope", json!({})).unwrap_err();
    assert!(err.is_params);
    assert!(err.message.contains("unknown tool"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn facet_and_paging_partition() {
    let dir = scratch("page");
    let mut store = Store::open(&dir).unwrap();
    let full = ok(call(
        &mut store,
        "uiref_search_screens",
        json!({"style": "vector", "limit": 100}),
    ));
    let total = full["total_screens"].as_u64().unwrap();
    assert!(total >= 10, "seed vector screens: {total}");
    let p1 = ok(call(
        &mut store,
        "uiref_search_screens",
        json!({"style": "vector", "limit": 2, "offset": 0}),
    ));
    let p2 = ok(call(
        &mut store,
        "uiref_search_screens",
        json!({"style": "vector", "limit": 2, "offset": 2}),
    ));
    assert_eq!(p1["total_screens"], total);
    let slugs1: Vec<&str> = p1["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["slug"].as_str().unwrap())
        .collect();
    let slugs2: Vec<&str> = p2["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["slug"].as_str().unwrap())
        .collect();
    assert_eq!(slugs1.len(), 2);
    assert_eq!(slugs2.len(), 2);
    assert!(slugs1.iter().all(|s| !slugs2.contains(s)), "pages disjoint");
    // Offset past the end: empty page, true total, no error.
    let past = ok(call(
        &mut store,
        "uiref_search_screens",
        json!({"style": "vector", "limit": 2, "offset": 9999}),
    ));
    assert_eq!(past["results"], json!([]));
    assert_eq!(past["total_screens"], total);
    // Facet total equals a mechanical count over the corpus file.
    let text = std::fs::read_to_string(dir.join("uiref.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let manual: usize = file["sets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["style"] == "vector")
        .map(|s| s["screens"].as_array().unwrap().len())
        .sum();
    assert_eq!(total, manual as u64);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn enrolment_refusals_leave_store_byte_identical() {
    let dir = scratch("refuse");
    let mut store = Store::open(&dir).unwrap();
    let _ = ok(call(&mut store, "uiref_list_types", json!({}))); // seed the file
    let before = corpus_bytes(&dir);
    // Type in no category.
    let mut bad = new_set("refuse-type");
    bad["screens"][0]["type"] = json!("not-a-type");
    let err = call(&mut store, "uiref_enrol_set", json!({"set": bad})).unwrap_err();
    assert_eq!(err.code, "uiref_type_unknown");
    assert_eq!(corpus_bytes(&dir), before);
    // Duplicated screen slug.
    let mut bad = new_set("refuse-dup");
    bad["screens"] = json!([bad["screens"][0].clone(), bad["screens"][0].clone()]);
    let err = call(&mut store, "uiref_enrol_set", json!({"set": bad})).unwrap_err();
    assert_eq!(err.code, "uiref_screen_duplicate");
    assert_eq!(corpus_bytes(&dir), before);
    // Facet value outside its closed list.
    let mut bad = new_set("refuse-facet");
    bad["style"] = json!("watercolour");
    let err = call(&mut store, "uiref_enrol_set", json!({"set": bad})).unwrap_err();
    assert_eq!(err.code, "uiref_facet_invalid");
    assert_eq!(corpus_bytes(&dir), before);
    // Missing generated_with.
    let mut bad = new_set("refuse-prov");
    bad["screens"][0]
        .as_object_mut()
        .unwrap()
        .remove("generated_with");
    let err = call(&mut store, "uiref_enrol_set", json!({"set": bad})).unwrap_err();
    assert_eq!(err.code, "generated_with_required");
    assert_eq!(corpus_bytes(&dir), before);
    // Clip naming a source screen not in the set.
    let mut bad = new_set("refuse-clip");
    bad["clip"] = json!({
        "source_screen": "no-such-screen",
        "media_hash": "b".repeat(64),
        "seconds": 12,
        "has_sound": false,
        "generated_with": {"tool": "uiref-test", "version": "1"}
    });
    let err = call(&mut store, "uiref_enrol_set", json!({"set": bad})).unwrap_err();
    assert_eq!(err.code, "uiref_clip_source_unknown");
    assert_eq!(corpus_bytes(&dir), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn enrolment_and_clip_carriage() {
    let dir = scratch("enrol");
    let mut store = Store::open(&dir).unwrap();
    let before = ok(call(&mut store, "uiref_list_types", json!({})));
    let mut set = new_set("enrolled-fixture");
    set["clip"] = json!({
        "source_screen": "fixture-inventory",
        "media_hash": "c".repeat(64),
        "seconds": 30,
        "has_sound": true,
        "generated_with": {"tool": "uiref-test", "version": "1"}
    });
    let out = ok(call(&mut store, "uiref_enrol_set", json!({"set": set})));
    assert_eq!(out["enrolled"], "enrolled-fixture");
    // Duplicate set slug refused.
    let err = call(
        &mut store,
        "uiref_enrol_set",
        json!({"set": new_set("enrolled-fixture")}),
    )
    .unwrap_err();
    assert_eq!(err.code, "uiref_set_duplicate");
    // Clip carriage: counts +1, has_video finds exactly the clip sets.
    let after = ok(call(&mut store, "uiref_list_types", json!({})));
    assert_eq!(
        after["counts"]["sets_with_video"].as_u64().unwrap(),
        before["counts"]["sets_with_video"].as_u64().unwrap() + 1
    );
    let video = ok(call(
        &mut store,
        "uiref_search_sets",
        json!({"has_video": true, "limit": 100}),
    ));
    assert_eq!(video["total_sets"], after["counts"]["sets_with_video"]);
    // Get surfaces carry the clip, provenance, and licence.
    let got = ok(call(
        &mut store,
        "uiref_get_set",
        json!({"set": "enrolled-fixture"}),
    ));
    assert_eq!(got["clip"]["seconds"], 30);
    assert_eq!(got["clip"]["has_sound"], true);
    assert_eq!(got["screens"][0]["generated_with"]["tool"], "uiref-test");
    assert!(
        got["screens"][0]["addresses"]["1920"]
            .as_str()
            .unwrap()
            .ends_with("-1920.webp")
    );
    assert_eq!(got["screens"][0]["media_present"], false);
    assert!(got["licence"].is_string());
    let screen = ok(call(
        &mut store,
        "uiref_get_screen",
        json!({"set": "enrolled-fixture", "screen": "fixture-inventory"}),
    ));
    assert_eq!(screen["category"], "gear");
    assert_eq!(screen["clip"]["source_screen"], "fixture-inventory");
    // Unknown set/screen are domain refusals, never fabrications.
    let err = call(&mut store, "uiref_get_set", json!({"set": "nope"})).unwrap_err();
    assert_eq!(err.code, "uiref_set_not_found");
    let _ = std::fs::remove_dir_all(&dir);
}
