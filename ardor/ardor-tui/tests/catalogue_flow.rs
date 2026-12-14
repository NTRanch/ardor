//! Headless flow test for the catalogue browser: browse →
//! filter → detail → select → emit configuration, driven
//! through line mode (the same execute path as the TUI), plus
//! a twin-run determinism check over the emitted config and a
//! state restore into a fresh app.

use ardor_tui::app::App;
use ardor_tui::facade::FakeFacade;
use ardor_tui::line::execute_line;
use ardor_tui::triggers::{TriggerEngine, parse_rules};

const MANIFEST: &str = r#"{
    "format": "boudoir-catalogue/1", "version": 1,
    "entries": [
        {"id": "bounded-calendar-life-sim-skeleton", "family": "game-pattern",
         "format": "game-pattern-template/1",
         "path": "templates/bounded-calendar-life-sim-skeleton.json",
         "sha256": "aaaa", "content_label": "nsfw", "status": "enrolled",
         "provenance": {"source_workflow": "x", "record": "y", "date": "2026-12-01"},
         "pending_source": null},
        {"id": "merge-physics-minigame", "family": "game-pattern",
         "format": "game-pattern-template/1",
         "path": "templates/merge-physics-minigame.json",
         "sha256": "bbbb", "content_label": "nsfw", "status": "enrolled",
         "provenance": {"source_workflow": "x", "record": "y", "date": "2026-12-01"},
         "pending_source": null}
    ]
}"#;

const FACETS: &str = r#"{
    "format": "ardor-catalogue-facets/1", "version": 1,
    "stack_profiles": [
        {"id": "lua-love", "languages": ["lua"], "frameworks": ["love2d"],
         "mode": "single", "purpose": "native desktop 2D games",
         "targets": ["windows", "linux", "macos"],
         "categories": ["2d", "pixel", "cel", "composite"]},
        {"id": "python-js-web", "languages": ["python", "javascript"],
         "frameworks": ["phaser", "flask"], "mode": "hybrid",
         "purpose": "web games", "targets": ["web"],
         "categories": ["2d", "pixel", "cel"]}
    ],
    "facets": [
        {"entry_id": "bounded-calendar-life-sim-skeleton", "genre": "life-sim",
         "animation": ["2d"], "stack_profile": null,
         "summary": "Life-sim skeleton.", "link_target": null},
        {"entry_id": "merge-physics-minigame", "genre": "puzzle",
         "animation": ["2d"], "stack_profile": "lua-love",
         "summary": "Merge-physics minigame.", "link_target": null}
    ]
}"#;

fn app_with_catalogue() -> (App<FakeFacade>, std::path::PathBuf) {
    // One directory per call, not per process: the tests in this
    // binary run in parallel threads of one process, and a shared
    // pid-keyed directory let one test's cleanup delete another's
    // catalogue mid-run (reproduced 2026-12-13: 2 of 3 parallel
    // runs failed, serial always passed).
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ardor-cat-test-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let manifest = dir.join("catalogue.json");
    let facets = dir.join("facets.json");
    std::fs::write(&manifest, MANIFEST).expect("manifest");
    std::fs::write(&facets, FACETS).expect("facets");
    let engine =
        TriggerEngine::new(parse_rules(ardor_tui::triggers::EMBEDDED_RULES).expect("rules"));
    let mut app = App::new(FakeFacade::new(), engine);
    let out = execute_line(
        &mut app,
        &format!("catalogue {} {}", manifest.display(), facets.display()),
    );
    assert!(out[0].contains("catalogue loaded: 2 entries"), "{out:?}");
    (app, dir)
}

fn walk(app: &mut App<FakeFacade>) -> Vec<String> {
    let mut transcript = Vec::new();
    for command in [
        "entries",
        "filter genre=life-sim",
        "entries",
        "filter clear",
        "detail merge-physics-minigame",
        "pick bounded-calendar-life-sim-skeleton stack=python-js-web anim=2d",
        "config",
    ] {
        transcript.push(format!("> {command}"));
        transcript.extend(execute_line(app, command));
    }
    transcript
}

#[test]
fn browse_filter_detail_select_emit_flow() {
    let (mut app, dir) = app_with_catalogue();
    let transcript = walk(&mut app);
    let joined = transcript.join("\n");
    assert!(joined.contains("genres: life-sim, puzzle"), "{joined}");
    assert!(joined.contains("stack modes: hybrid, single"), "{joined}");
    assert!(joined.contains("entries (1):"), "{joined}");
    assert!(joined.contains("genre: puzzle"), "{joined}");
    assert!(
        joined.contains("\"format\": \"ardor-build-config/1\""),
        "{joined}"
    );
    assert!(joined.contains("\"mode\": \"hybrid\""), "{joined}");
    assert!(
        joined.contains("\"profile\": \"python-js-web\""),
        "{joined}"
    );
    // The composed selection survives in the browser state and
    // restores into a fresh app over the same catalogue.
    let state = execute_line(&mut app, "catstate");
    let (mut app2, dir2) = app_with_catalogue();
    let out = execute_line(&mut app2, &format!("catrestore {}", state[0]));
    assert!(out[0].contains("restored"), "{out:?}");
    let config = execute_line(&mut app2, "config");
    assert!(config[0].contains("ardor-build-config/1"), "{config:?}");
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(dir2);
}

#[test]
fn twin_run_transcripts_are_byte_identical() {
    let (mut app, dir) = app_with_catalogue();
    let first = walk(&mut app).join("\n");
    let (mut app2, dir2) = app_with_catalogue();
    let second = walk(&mut app2).join("\n");
    assert_eq!(first, second);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(dir2);
}

#[test]
fn refused_selection_leaves_no_config() {
    let (mut app, dir) = app_with_catalogue();
    // The minigame is bound to lua-love; composing it against
    // the hybrid web profile must refuse, by name.
    let out = execute_line(
        &mut app,
        "pick merge-physics-minigame stack=python-js-web anim=2d",
    );
    assert!(out[0].contains("selection refused"), "{out:?}");
    assert!(out[0].contains("CAT-SELECT-STACK"), "{out:?}");
    let out = execute_line(&mut app, "config");
    assert_eq!(out[0], "no selection composed");
    let _ = std::fs::remove_dir_all(dir);
}
