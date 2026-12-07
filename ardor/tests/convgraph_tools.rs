//! Lane D (graph family): dispatch-level tests for the four
//! group-3 tools over the bundled conversation-graph/1.0 spec —
//! `upsert_conversation_graph`, `validate_conversation_graph`,
//! `register_scene_command`, `declare_conditional_dialogue`.
//!
//! Half validation: fixture graphs round-trip byte-identically
//! through the face, the Rust walker's traces are byte-identical
//! to the spec reference walker's traces over the same fixtures
//! (the expected traces under fixtures/convgraph/expected/ were
//! produced by the spec's `cg.py`), and the registry/dialogue
//! declarations store and no-op as specified. Half adversarial:
//! the spec's four planted controls are refused through the face
//! with exactly the spec codes, refused writes leave every file
//! byte-identical, and the lane's own planted refusals (channel
//! mismatch, scene-command shape conflict, undeclared state
//! kind) trip with their named codes.
//!
//! Fixture content is the spec's own synthetic fixture set — the
//! one sanctioned fixture source for this spec. All other values
//! (characters, commands, state kinds) are invented generics.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ardor::convgraph;
use ardor::store::Store;
use ardor::tools::{self, ToolFailure};
use serde_json::{Value, json};

const PROJECT: &str = "graph-fixture";

struct Fixture {
    root: PathBuf,
    store: Store,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("ardor-cg-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let mut store = Store::open(&root).unwrap();
        call(
            &mut store,
            "create_project",
            json!({"name": "Graph Fixture", "slug": PROJECT, "rating": "all_ages"}),
        );
        Self { root, store }
    }

    fn refused(&mut self, tool: &str, args: Value, code: &str) {
        let before = tree(&self.root);
        let error = tools::dispatch(&mut self.store, tool, &args)
            .expect_err("the call must be refused");
        assert_eq!(error.code, code, "{}", error.message);
        assert_eq!(
            before,
            tree(&self.root),
            "a refused write leaves every file byte-identical"
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            out.extend(tree(&p));
        } else {
            out.insert(p.clone(), fs::read(p).unwrap());
        }
    }
    out
}

fn call(store: &mut Store, name: &str, args: Value) -> Value {
    tools::dispatch(store, name, &args)
        .unwrap_or_else(|e: ToolFailure| panic!("{name}: {} {}", e.code, e.message))
}

fn fixture_text(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/convgraph")
        .join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn fixture_json(rel: &str) -> Value {
    serde_json::from_str(&fixture_text(rel)).expect("fixture parses")
}

fn stored_document(store: &Store, graph_id: &str) -> Value {
    let state = store.load(PROJECT).unwrap();
    let graphs = state.doc("graph")["conversation_graphs"]
        .as_array()
        .expect("conversation_graphs array")
        .clone();
    graphs
        .iter()
        .find(|e| e["id"] == graph_id)
        .and_then(|e| e.get("document").cloned())
        .expect("stored document")
}

fn upsert_fixture(fx: &mut Fixture) -> Value {
    call(
        &mut fx.store,
        "upsert_conversation_graph",
        json!({
            "project": PROJECT,
            "graph_id": "synthetic-fixture-main",
            "channel": "face_to_face",
            "graph": fixture_json("fixture-graph.json"),
        }),
    )
}

fn add_character(fx: &mut Fixture, id: &str) {
    call(
        &mut fx.store,
        "upsert_character",
        json!({"project": PROJECT, "character": {"id": id, "name": "Generic Character"}}),
    );
}

// ------------------------------------------------------------ validation

#[test]
fn upsert_fixture_graph_round_trips_byte_identical() {
    let mut fx = Fixture::new("roundtrip");
    let out = upsert_fixture(&mut fx);
    assert_eq!(out["stored"], true);
    assert_eq!(out["noop"], false);
    // Read back: the stored document's canonical serialisation is
    // byte-identical to the spec fixture's canonical bytes.
    let stored = stored_document(&fx.store, "synthetic-fixture-main");
    assert_eq!(
        convgraph::canonical_dumps(&stored),
        fixture_text("fixture-graph.json"),
        "stored bytes are the spec's canonical bytes"
    );
    // Re-upsert of the byte-identical document: no-op success.
    let again = upsert_fixture(&mut fx);
    assert_eq!(again["stored"], true);
    assert_eq!(again["noop"], true);
    // A changed document replaces wholesale.
    let mut changed = fixture_json("fixture-graph.json");
    changed["nodes"][0]["text"]["en"] = json!("Synthetic greeting line one, revised.");
    let out = call(
        &mut fx.store,
        "upsert_conversation_graph",
        json!({
            "project": PROJECT,
            "graph_id": "synthetic-fixture-main",
            "channel": "face_to_face",
            "graph": changed,
        }),
    );
    assert_eq!(out["noop"], false);
    let stored = stored_document(&fx.store, "synthetic-fixture-main");
    assert_eq!(convgraph::canonical_dumps(&stored), convgraph::canonical_dumps(&changed));
}

#[test]
fn canonical_serialisation_is_parse_stable_for_both_fixtures() {
    for name in ["fixture-graph.json", "fixture-texting.json"] {
        let text = fixture_text(name);
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(convgraph::canonical_dumps(&parsed), text, "{name}");
        // serialise -> parse -> serialise identity
        let once = convgraph::canonical_dumps(&parsed);
        let twice = convgraph::canonical_dumps(&serde_json::from_str(&once).unwrap());
        assert_eq!(once, twice);
    }
}

#[test]
fn validate_tool_accepts_candidate_and_stored_graph() {
    let mut fx = Fixture::new("validate-ok");
    let candidate = call(
        &mut fx.store,
        "validate_conversation_graph",
        json!({"project": PROJECT, "graph": fixture_json("fixture-texting.json")}),
    );
    assert_eq!(candidate["valid"], true);
    assert_eq!(candidate["refusals"], json!([]));
    upsert_fixture(&mut fx);
    let stored = call(
        &mut fx.store,
        "validate_conversation_graph",
        json!({"project": PROJECT, "graph_id": "synthetic-fixture-main"}),
    );
    assert_eq!(stored["valid"], true);
    assert_eq!(stored["refusals"], json!([]));
}

#[test]
fn walker_traces_match_the_reference_walker_byte_for_byte() {
    for (graph, script, expected) in [
        ("fixture-graph.json", "walk-main.json", "expected/walk-main.trace.json"),
        ("fixture-graph.json", "walk-event.json", "expected/walk-event.trace.json"),
        (
            "fixture-texting.json",
            "walk-texting.json",
            "expected/walk-texting.trace.json",
        ),
    ] {
        let g = fixture_json(graph);
        let s = fixture_json(script);
        let steps = s["steps"].as_array().unwrap();
        let language = s["language"].as_str().unwrap_or("en");
        let trace = convgraph::walk(&g, steps, language, convgraph::DEFAULT_MAX_STEPS)
            .expect("fixture graph walks");
        let bytes = convgraph::canonical_dumps(&Value::Array(trace));
        assert_eq!(bytes, fixture_text(expected), "{script} trace");
        // Twin-run determinism of the Rust walker.
        let trace2 = convgraph::walk(&g, steps, language, convgraph::DEFAULT_MAX_STEPS)
            .expect("fixture graph walks");
        assert_eq!(bytes, convgraph::canonical_dumps(&Value::Array(trace2)));
    }
}

#[test]
fn register_scene_command_stores_and_identical_reregister_is_noop() {
    let mut fx = Fixture::new("cmd-ok");
    let command = json!({
        "id": "cmd_generic_pulse",
        "description": "Generic pulse command (synthetic).",
        "args_shape": {"type": "object", "properties": {"level": {"type": "integer"}}},
    });
    let out = call(
        &mut fx.store,
        "register_scene_command",
        json!({"project": PROJECT, "command": command}),
    );
    assert_eq!(out["noop"], false);
    assert_eq!(out["command"], command);
    let again = call(
        &mut fx.store,
        "register_scene_command",
        json!({"project": PROJECT, "command": command}),
    );
    assert_eq!(again["noop"], true);
}

#[test]
fn declare_conditional_dialogue_stores_the_record_with_its_declared_set() {
    let mut fx = Fixture::new("dlg-ok");
    add_character(&mut fx, "char-one");
    let dialogue = json!({
        "id": "dlg-generic",
        "character": "char-one",
        "state_kinds": ["kind-calm", "kind-alert"],
        "entries": [
            {"state_kind": "kind-calm", "repeat_count": -1, "probability": 0.5},
            {"state_kind": "kind-alert", "life_band": "band-high", "skill": "skill-generic",
             "repeat_count": 2, "probability": 1},
        ],
    });
    let out = call(
        &mut fx.store,
        "declare_conditional_dialogue",
        json!({"project": PROJECT, "dialogue": dialogue}),
    );
    assert_eq!(out["dialogue"], dialogue);
}

// ------------------------------------------------------------ adversarial

#[test]
fn planted_controls_a_b_c_are_refused_through_the_face_with_spec_codes() {
    let mut fx = Fixture::new("controls-abc");
    for (file, channel, code) in [
        ("controls/control-a-dangling.json", "face_to_face", "CG-DANGLING-TARGET"),
        (
            "controls/control-b-predicate.json",
            "face_to_face",
            "CG-PREDICATE-UNDECLARED",
        ),
        (
            "controls/control-c-payload-type.json",
            "face_to_face",
            "CG-PAYLOAD-TYPE-UNDECLARED",
        ),
    ] {
        let doc = fixture_json(file);
        // Through validate: reported as data, first refusal is the spec code.
        let report = call(
            &mut fx.store,
            "validate_conversation_graph",
            json!({"project": PROJECT, "graph": doc}),
        );
        assert_eq!(report["valid"], false, "{file}");
        assert_eq!(report["refusals"][0]["code"], code, "{file}");
        // Through upsert: refused at the gate, state byte-identical.
        fx.refused(
            "upsert_conversation_graph",
            json!({
                "project": PROJECT,
                "graph_id": "synthetic-control",
                "channel": channel,
                "graph": doc,
            }),
            code,
        );
    }
}

#[test]
fn planted_control_d_second_firing_of_one_shot_event_is_refused() {
    let g = fixture_json("fixture-graph.json");
    let s = fixture_json("controls/control-d-event-twice.json");
    let steps = s["steps"].as_array().unwrap();
    let trace = convgraph::walk(&g, steps, "en", convgraph::DEFAULT_MAX_STEPS)
        .expect("the walk runs; the refusal is a trace record");
    let fired = trace.iter().filter(|r| r["type"] == "event_fired").count();
    assert_eq!(fired, 1, "the one-shot event fires exactly once");
    let last = trace.last().unwrap();
    assert_eq!(last["type"], "refusal");
    assert_eq!(last["code"], "CG-EVENT-CONSUMED");
    assert_eq!(
        convgraph::canonical_dumps(&Value::Array(trace)),
        fixture_text("expected/control-d.trace.json"),
        "the refused walk's trace matches the reference walker's"
    );
}

#[test]
fn channel_mismatch_on_upsert_is_refused_and_writes_nothing() {
    let mut fx = Fixture::new("channel-mismatch");
    fx.refused(
        "upsert_conversation_graph",
        json!({
            "project": PROJECT,
            "graph_id": "synthetic-fixture-main",
            "channel": "texting",
            "graph": fixture_json("fixture-graph.json"),
        }),
        "channel_mismatch",
    );
}

#[test]
fn scene_command_shape_conflict_is_refused_and_writes_nothing() {
    let mut fx = Fixture::new("cmd-conflict");
    let command = json!({
        "id": "cmd_generic_pulse",
        "description": "Generic pulse command (synthetic).",
        "args_shape": {"type": "object", "properties": {"level": {"type": "integer"}}},
    });
    call(
        &mut fx.store,
        "register_scene_command",
        json!({"project": PROJECT, "command": command}),
    );
    let mut changed = command.clone();
    changed["args_shape"] = json!({"type": "object", "properties": {"span": {"type": "integer"}}});
    fx.refused(
        "register_scene_command",
        json!({"project": PROJECT, "command": changed}),
        "scene_command_conflict",
    );
}

#[test]
fn conditional_dialogue_refusals_are_typed_and_write_nothing() {
    let mut fx = Fixture::new("dlg-refusals");
    add_character(&mut fx, "char-one");
    let base = json!({
        "id": "dlg-generic",
        "character": "char-one",
        "state_kinds": ["kind-calm"],
        "entries": [{"state_kind": "kind-calm", "repeat_count": 0, "probability": 0.5}],
    });
    // An entry naming a kind outside the declared set.
    let mut undeclared = base.clone();
    undeclared["entries"] = json!([{"state_kind": "kind-undeclared", "repeat_count": 0, "probability": 0.5}]);
    fx.refused(
        "declare_conditional_dialogue",
        json!({"project": PROJECT, "dialogue": undeclared}),
        "undeclared_state_kind",
    );
    // A character that does not resolve to cast.
    let mut ghost = base.clone();
    ghost["character"] = json!("char-ghost");
    fx.refused(
        "declare_conditional_dialogue",
        json!({"project": PROJECT, "dialogue": ghost}),
        "unknown_character",
    );
    // repeat_count below -1 and probabilities outside (0, 1].
    let mut bad_repeat = base.clone();
    bad_repeat["entries"] = json!([{"state_kind": "kind-calm", "repeat_count": -2, "probability": 0.5}]);
    fx.refused(
        "declare_conditional_dialogue",
        json!({"project": PROJECT, "dialogue": bad_repeat}),
        "repeat_count_out_of_range",
    );
    let mut bad_prob = base.clone();
    bad_prob["entries"] = json!([{"state_kind": "kind-calm", "repeat_count": 0, "probability": 0}]);
    fx.refused(
        "declare_conditional_dialogue",
        json!({"project": PROJECT, "dialogue": bad_prob}),
        "probability_out_of_range",
    );
    let mut bad_prob2 = base.clone();
    bad_prob2["entries"] = json!([{"state_kind": "kind-calm", "repeat_count": 0, "probability": 1.5}]);
    fx.refused(
        "declare_conditional_dialogue",
        json!({"project": PROJECT, "dialogue": bad_prob2}),
        "probability_out_of_range",
    );
}

#[test]
fn validate_with_unknown_graph_id_and_with_both_args_is_refused() {
    let mut fx = Fixture::new("validate-refusals");
    let error = tools::dispatch(
        &mut fx.store,
        "validate_conversation_graph",
        &json!({"project": PROJECT, "graph_id": "synthetic-absent"}),
    )
    .expect_err("unknown stored graph must refuse");
    assert_eq!(error.code, "unknown_conversation_graph");
    let error = tools::dispatch(
        &mut fx.store,
        "validate_conversation_graph",
        &json!({
            "project": PROJECT,
            "graph_id": "synthetic-fixture-main",
            "graph": fixture_json("fixture-graph.json"),
        }),
    )
    .expect_err("both selectors at once must refuse");
    assert!(error.is_params, "both-selectors is a params refusal");
}
