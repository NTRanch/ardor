//! Agreement tests (group 29): ardor's slide mode + aituber
//! emotion-tag crosswalk against the shared design of record
//! (hatch `vtuber-avatar-grill-20261227/ITEM10-DESIGN.md`,
//! VTuber grill item 10): in-order deck traversal through the
//! bounded prioritised speak queue with a completion event,
//! named deck refusals, and the aituber ↔ `[EMOTION:…]`
//! crosswalk with its named refusals.
//!
//! Half validation (a planted deck narrates in exact slide
//! order; the crosswalk round-trips both directions), half
//! adversarial (malformed decks and unknown/unpaired tags
//! refused by name, never a panic).

use ardor::store::Store;
use ardor::tools::dispatch;
use serde_json::{Value, json};
use std::path::PathBuf;

fn ok(r: Result<Value, ardor::tools::ToolFailure>) -> Value {
    r.unwrap_or_else(|e| panic!("expected Ok, got {}: {}", e.code, e.message))
}

fn code(r: &Result<Value, ardor::tools::ToolFailure>) -> String {
    match r {
        Ok(_) => panic!("expected a refusal, got Ok"),
        Err(e) => e.code.clone(),
    }
}

struct Fixture {
    root: PathBuf,
    store: Store,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let root =
            std::env::temp_dir().join(format!("ardor-slidemode-{tag}-{}", std::process::id()));
        assert!(!root.exists(), "unique fixture must not overwrite");
        let store = Store::open(&root).unwrap();
        Fixture { root, store }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn deck() -> Value {
    json!({"slides": [
        {"title": "Intro", "body": "Welcome body", "notes": ""},
        {"title": "Middle", "body": "Middle body", "notes": "Say the notes instead"},
        {"title": "", "body": "Body only", "notes": ""},
    ]})
}

// --- validation half -----------------------------------------

#[test]
fn deck_run_narrates_in_exact_slide_order_and_completes() {
    let mut fx = Fixture::new("run");
    let out = ok(dispatch(&mut fx.store, "slide_deck_run", &deck()));
    assert_eq!(out["format"], "slide-run/1");
    assert_eq!(out["slides"], 3);
    assert_eq!(out["finished"], true);
    assert_eq!(out["dropped"], 0);
    assert_eq!(out["events"], json!(["completed"]));
    let texts: Vec<&str> = out["utterances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        texts,
        ["Intro\nWelcome body", "Say the notes instead", "Body only"]
    );
    for u in out["utterances"].as_array().unwrap() {
        assert_eq!(u["priority"], "normal");
        assert_eq!(u["emotion"], Value::Null);
    }
}

#[test]
fn deck_validate_reports_narrations_without_running() {
    let mut fx = Fixture::new("validate");
    let out = ok(dispatch(&mut fx.store, "slide_deck_validate", &deck()));
    assert_eq!(out["valid"], true);
    assert_eq!(out["slides"], 3);
    assert_eq!(
        out["narrations"],
        json!(["Intro\nWelcome body", "Say the notes instead", "Body only"])
    );
}

#[test]
fn crosswalk_round_trips_through_dispatch() {
    let mut fx = Fixture::new("crosswalk");
    let out = ok(dispatch(
        &mut fx.store,
        "emotion_translate",
        &json!({"text": "[neutral]Good morning![happy]Thank you", "from": "aituber"}),
    ));
    assert_eq!(out["clean_text"], "Good morning!Thank you");
    assert_eq!(out["translated_text"], "Good morning![EMOTION:😊]Thank you");
    assert_eq!(out["markers"][0]["aituber"], "neutral");
    assert_eq!(out["markers"][0]["emotion"], Value::Null);
    assert_eq!(out["markers"][0]["motion_group"], "Talking");
    assert_eq!(out["markers"][1]["offset"], 13);
    assert_eq!(out["markers"][1]["emotion"], "😊");

    let back = ok(dispatch(
        &mut fx.store,
        "emotion_translate",
        &json!({"text": out["translated_text"], "from": "emotion"}),
    ));
    assert_eq!(back["clean_text"], "Good morning!Thank you");
    assert_eq!(back["translated_text"], "Good morning![happy]Thank you");
    assert_eq!(back["markers"][0]["aituber"], "happy");
}

// --- adversarial half ----------------------------------------

#[test]
fn malformed_decks_refused_by_name_through_dispatch() {
    let mut fx = Fixture::new("baddeck");
    let r = dispatch(&mut fx.store, "slide_deck_run", &json!({"slides": []}));
    assert_eq!(code(&r), "empty_deck");
    let r = dispatch(
        &mut fx.store,
        "slide_deck_validate",
        &json!({"slides": [{"title": "Ok"}, {"title": "", "body": "", "notes": ""}]}),
    );
    assert_eq!(code(&r), "empty_slide");
    let r = dispatch(
        &mut fx.store,
        "slide_deck_run",
        &json!({"slides": [{"title": "Ok", "bogus": 1}]}),
    );
    assert_eq!(code(&r), "slide_deck_invalid");
}

#[test]
fn unknown_and_unpaired_tags_refused_by_name_through_dispatch() {
    let mut fx = Fixture::new("badtags");
    let r = dispatch(
        &mut fx.store,
        "emotion_translate",
        &json!({"text": "[bored]Hello", "from": "aituber"}),
    );
    assert_eq!(code(&r), "unknown_tag");
    let r = dispatch(
        &mut fx.store,
        "emotion_translate",
        &json!({"text": "[EMOTION:🫠]Hello", "from": "emotion"}),
    );
    assert_eq!(code(&r), "unknown_tag");
    let r = dispatch(
        &mut fx.store,
        "emotion_translate",
        &json!({"text": "Wow [EMOTION:🔥] hot", "from": "emotion"}),
    );
    assert_eq!(code(&r), "no_counterpart");
}
