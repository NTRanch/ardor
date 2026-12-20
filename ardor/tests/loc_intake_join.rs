//! The fathom-cue JOIN battery: `loc_intake_scan` (group 21's
//! 18th tool, adopted from the staged intake module) and
//! `loc_intake_cue` (direct payload) produce the SAME durable
//! form — `ardor-translation-work/1` files in the shared
//! translation-work store — with idempotency keys that agree
//! across both entry shapes, and ingestion seeds one
//! census-pending Task per work item in the persisted Tasks
//! store. Half validation, half adversarial.

use std::fs;
use std::path::PathBuf;

use ardor::localization_intake;
use ardor::store::Store;
use ardor::tools::dispatch;
use serde_json::{Value, json};

const FIXTURE: &str = include_str!("fixtures/cue-0019-domestic-rhapsody.json");
const CUE_FILE: &str = "cue-0019-domestic-rhapsody.json";
const SLUG: &str = "domestic-rhapsody";
const MANIFEST_PATH: &str = "/home/phaedrus/.local/share/ntranch-game-re/manifest.jsonl";

struct Fixture {
    root: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!(
            "ardor-loc-intake-join-{tag}-{}",
            std::process::id()
        ));
        assert!(!root.exists(), "unique fixture must not overwrite");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        Fixture { root, home }
    }

    fn store(&self) -> Store {
        Store::open(&self.home).unwrap()
    }

    fn spool(&self) -> PathBuf {
        self.home.join("translation-cues")
    }

    fn work_dir(&self) -> PathBuf {
        self.home.join("translation-work")
    }

    fn work_file(&self, slug: &str) -> PathBuf {
        self.work_dir().join(format!("{slug}.json"))
    }

    fn place_fixture_cue(&self) {
        fs::create_dir_all(self.spool()).unwrap();
        fs::write(self.spool().join(CUE_FILE), FIXTURE).unwrap();
    }

    fn open_workspace(&self, store: &mut Store) {
        let build = self.root.join("build");
        fs::create_dir_all(&build).unwrap();
        ok(dispatch(
            store,
            "loc_open",
            &json!({"workspace": "demo", "build_root": build.to_str().unwrap()}),
        ));
    }

    fn direct_cue(&self, store: &mut Store, line: u64, slug: &str) -> Value {
        ok(dispatch(
            store,
            "loc_intake_cue",
            &json!({
                "workspace": "demo",
                "programme": MANIFEST_PATH,
                "line": line,
                "slug": slug,
                "placed_path": "/placed/tree",
                "census": {"files": 4, "bytes": 15},
                "engine": "unity",
                "s3_status": "CLEARED",
            }),
        ))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn ok(result: Result<Value, ardor::tools::ToolFailure>) -> Value {
    match result {
        Ok(v) => v,
        Err(f) => panic!("dispatch failed: {}: {}", f.code, f.message),
    }
}

fn task_count(store: &Store) -> usize {
    store.load_task_store().unwrap().all().len()
}

// ---------- validation ----------

#[test]
fn cross_shape_scan_then_direct_returns_existing_item() {
    let fx = Fixture::new("scan-direct");
    let mut store = fx.store();
    fx.place_fixture_cue();
    let report = ok(dispatch(&mut store, "loc_intake_scan", &json!({})));
    assert_eq!(report["ingested"], json!([SLUG]), "report: {report}");
    let before = fs::read(fx.work_file(SLUG)).unwrap();
    let item: Value = serde_json::from_slice(&before).unwrap();
    let task_id = item["task_id"].as_str().unwrap().to_string();

    fx.open_workspace(&mut store);
    let out = fx.direct_cue(&mut store, 19, SLUG);
    assert_eq!(out["created"], false, "re-delivery creates nothing: {out}");
    assert_eq!(out["cue"]["id"], task_id, "same backing task id");
    assert_eq!(out["cue"]["stage"], "census-pending");
    assert_eq!(out["cue"]["engine"], "unity");
    assert_eq!(
        out["cue"]["placed_path"],
        "/home/phaedrus/.local/share/ntranch-game-re/domestic-rhapsody"
    );
    assert_eq!(
        fs::read(fx.work_file(SLUG)).unwrap(),
        before,
        "cross-shape re-delivery leaves the work item byte-identical"
    );
}

#[test]
fn cross_shape_direct_then_scan_returns_existing_item() {
    let fx = Fixture::new("direct-scan");
    let mut store = fx.store();
    fx.open_workspace(&mut store);
    let first = fx.direct_cue(&mut store, 19, SLUG);
    assert_eq!(first["created"], true);
    let before = fs::read(fx.work_file(SLUG)).unwrap();

    fx.place_fixture_cue();
    let report = ok(dispatch(&mut store, "loc_intake_scan", &json!({})));
    assert_eq!(report["ingested"], json!([]), "report: {report}");
    assert_eq!(report["already_present"], json!([SLUG]));
    assert_eq!(report["conflicts"], json!([]));
    assert_eq!(report["refused"], json!([]));
    assert_eq!(
        fs::read(fx.work_file(SLUG)).unwrap(),
        before,
        "scan over a direct-seeded item leaves it byte-identical"
    );
}

#[test]
fn direct_cue_writes_shared_work_item_form() {
    let fx = Fixture::new("direct-form");
    let mut store = fx.store();
    fx.open_workspace(&mut store);
    let out = fx.direct_cue(&mut store, 7, "game-x");
    assert_eq!(out["created"], true);
    let item: Value =
        serde_json::from_str(&fs::read_to_string(fx.work_file("game-x")).unwrap()).unwrap();
    assert_eq!(item["format"], "ardor-translation-work/1");
    assert_eq!(item["slug"], "game-x");
    assert_eq!(item["manifest_line"], 7);
    assert_eq!(item["state"], "intake/census-pending");
    assert_eq!(item["origin"], "direct");
    assert_eq!(item["task_id"], out["cue"]["id"]);
    assert_eq!(item["seeded"]["manifest"]["line"], 7);
    assert_eq!(item["seeded"]["manifest"]["path"], MANIFEST_PATH);
    assert_eq!(item["seeded"]["census"], json!({"files": 4, "bytes": 15}));
    assert_eq!(item["history"][0]["event"], "cued");
}

#[test]
fn scan_seeds_census_pending_task_findable_via_loc_job_status() {
    let fx = Fixture::new("seed");
    let mut store = fx.store();
    fx.place_fixture_cue();
    ok(dispatch(&mut store, "loc_intake_scan", &json!({})));
    let item: Value =
        serde_json::from_str(&fs::read_to_string(fx.work_file(SLUG)).unwrap()).unwrap();
    let task_id = item["task_id"].as_str().expect("task id stamped");
    let status = ok(dispatch(
        &mut store,
        "loc_job_status",
        &json!({"job_id": task_id}),
    ));
    assert_eq!(status["stage"], "census-pending", "status: {status}");
    assert_eq!(task_count(&store), 1);
}

// ---------- adversarial ----------

#[test]
fn rescan_never_duplicates_the_seeded_task() {
    let fx = Fixture::new("seed-idem");
    let mut store = fx.store();
    fx.place_fixture_cue();
    for _ in 0..3 {
        ok(dispatch(&mut store, "loc_intake_scan", &json!({})));
    }
    assert_eq!(task_count(&store), 1, "one work item, one task");
    let item: Value =
        serde_json::from_str(&fs::read_to_string(fx.work_file(SLUG)).unwrap()).unwrap();
    let status = ok(dispatch(
        &mut store,
        "loc_job_status",
        &json!({"job_id": item["task_id"]}),
    ));
    assert_eq!(status["stage"], "census-pending");
}

#[test]
fn spool_cue_for_new_line_same_slug_conflicts_with_direct_item() {
    let fx = Fixture::new("line-conflict");
    let mut store = fx.store();
    fx.open_workspace(&mut store);
    fx.direct_cue(&mut store, 7, "game-x");
    let before = fs::read(fx.work_file("game-x")).unwrap();

    // A spool cue claiming the same slug at a DIFFERENT manifest
    // line is a different work item wearing the same name:
    // conflict, and the existing item is never overwritten.
    let mut cue: Value = serde_json::from_str(FIXTURE).unwrap();
    cue["slug"] = json!("game-x");
    cue["manifest"]["line"] = json!(9);
    let id = localization_intake::recompute_cue_id(&cue).unwrap();
    cue["cue_id"] = json!(id);
    fs::create_dir_all(fx.spool()).unwrap();
    fs::write(fx.spool().join("cue-0009-game-x.json"), cue.to_string()).unwrap();
    let report = ok(dispatch(&mut store, "loc_intake_scan", &json!({})));
    assert_eq!(report["ingested"], json!([]), "report: {report}");
    assert_eq!(report["conflicts"], json!(["game-x"]));
    assert_eq!(fs::read(fx.work_file("game-x")).unwrap(), before);
}

#[test]
fn spool_torn_and_foreign_files_never_ingest_or_block() {
    let fx = Fixture::new("torn");
    let mut store = fx.store();
    fs::create_dir_all(fx.spool()).unwrap();
    fs::write(fx.spool().join("cue-0001-torn.json"), "{ torn mid-write").unwrap();
    fs::write(fx.spool().join("notes.txt"), "operator notes, not a cue").unwrap();
    fs::write(fx.spool().join(".cue-0002-hidden.json.tmp"), "{}").unwrap();
    fx.place_fixture_cue();
    let report = ok(dispatch(&mut store, "loc_intake_scan", &json!({})));
    assert_eq!(report["ingested"], json!([SLUG]), "report: {report}");
    let refused = report["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 1, "only the torn cue is refused: {report}");
    assert_eq!(refused[0]["file"], "cue-0001-torn.json");
    assert_eq!(refused[0]["code"], "cue_malformed_json");
    assert!(!fx.work_file("torn").exists());
}

#[test]
fn direct_cue_with_mismatched_slug_does_not_steal_scan_item() {
    let fx = Fixture::new("slug-mismatch");
    let mut store = fx.store();
    fx.place_fixture_cue();
    ok(dispatch(&mut store, "loc_intake_scan", &json!({})));
    let before = fs::read(fx.work_file(SLUG)).unwrap();

    fx.open_workspace(&mut store);
    let out = fx.direct_cue(&mut store, 19, "other-game");
    assert_eq!(out["created"], true, "a different slug is its own item");
    assert_eq!(
        fs::read(fx.work_file(SLUG)).unwrap(),
        before,
        "the scan-ingested item is untouched by the mismatched delivery"
    );
    assert!(fx.work_file("other-game").is_file());
}
