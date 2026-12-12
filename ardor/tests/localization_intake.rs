//! Localization intake (group 21) battery: the ardor side of
//! `fathom-translation-cue/1`. Half validation (happy-path
//! ingest of a domestic-rhapsody-shaped fixture cue, work-item
//! content, idempotent re-scan, dispatch wiring), half
//! adversarial (conflict on cue_id change, refusal on cue_id
//! tamper, wrong format, s3_status not CLEARED, malformed JSON
//! refused not panicked).

use std::fs;
use std::path::PathBuf;

use ardor::localization_intake;
use ardor::model::{canonical, sha256_hex};
use ardor::store::Store;
use ardor::tools::dispatch;
use serde_json::{Value, json};

const FIXTURE: &str = include_str!("fixtures/cue-0019-domestic-rhapsody.json");
const CUE_FILE: &str = "cue-0019-domestic-rhapsody.json";
const SLUG: &str = "domestic-rhapsody";

struct Fixture {
    root: PathBuf,
    spool: PathBuf,
    work: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!(
            "ardor-localization-intake-{tag}-{}",
            std::process::id()
        ));
        assert!(!root.exists(), "unique fixture must not overwrite");
        let spool = root.join("spool");
        let work = root.join("work");
        fs::create_dir_all(&spool).unwrap();
        Fixture { root, spool, work }
    }

    fn place(&self, name: &str, text: &str) {
        fs::write(self.spool.join(name), text).unwrap();
    }

    fn place_fixture(&self) {
        self.place(CUE_FILE, FIXTURE);
    }

    fn scan(&self) -> Value {
        localization_intake::scan(&self.spool, &self.work)
    }

    fn work_file(&self) -> PathBuf {
        self.work.join(format!("{SLUG}.json"))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fixture_cue() -> Value {
    serde_json::from_str(FIXTURE).expect("fixture parses")
}

/// Recompute a mutated cue's cue_id the way the emitter would,
/// so a test isolates the one check it means to exercise.
fn resign(cue: &mut Value) {
    let id = localization_intake::recompute_cue_id(cue).expect("object");
    cue["cue_id"] = json!(id);
    // Cross-check the module's canonical form against the crate's.
    let mut payload = cue.as_object().unwrap().clone();
    payload.remove("cue_id");
    payload.remove("emitted_unix");
    assert_eq!(id, sha256_hex(&canonical(&Value::Object(payload))));
}

fn dispatch_ok(store: &mut Store, name: &str, args: &Value) -> Value {
    match dispatch(store, name, args) {
        Ok(v) => v,
        Err(f) => panic!("dispatch {name} failed: {}: {}", f.code, f.message),
    }
}

fn refused_codes(report: &Value) -> Vec<String> {
    report["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap().to_string())
        .collect()
}

// ---------- validation ----------

#[test]
fn happy_path_ingests_fixture_cue() {
    let fx = Fixture::new("happy");
    fx.place_fixture();
    let report = fx.scan();
    assert_eq!(report["ingested"], json!([SLUG]), "report: {report}");
    assert_eq!(report["already_present"], json!([]));
    assert_eq!(report["conflicts"], json!([]));
    assert_eq!(report["refused"], json!([]));

    let text = fs::read_to_string(fx.work_file()).unwrap();
    let item: Value = serde_json::from_str(&text).unwrap();
    let cue = fixture_cue();
    assert_eq!(item["format"], "ardor-translation-work/1");
    assert_eq!(item["slug"], SLUG);
    assert_eq!(item["manifest_line"], 19);
    assert_eq!(item["cue_id"], cue["cue_id"]);
    assert_eq!(item["state"], "intake/census-pending");
    assert_eq!(item["seeded"], cue, "seeded payload is the cue verbatim");
    assert_eq!(item["history"][0]["event"], "cued");
    assert_eq!(item["history"][0]["cue_id"], cue["cue_id"]);
    assert_eq!(item["history"][0]["unix"], cue["emitted_unix"]);
}

#[test]
fn rescan_is_idempotent_and_leaves_file_untouched() {
    let fx = Fixture::new("idem");
    fx.place_fixture();
    let first = fx.scan();
    assert_eq!(first["ingested"], json!([SLUG]));
    let before = fs::read(fx.work_file()).unwrap();
    let second = fx.scan();
    assert_eq!(second["ingested"], json!([]), "report: {second}");
    assert_eq!(second["already_present"], json!([SLUG]));
    assert_eq!(second["conflicts"], json!([]));
    assert_eq!(second["refused"], json!([]));
    assert_eq!(
        fs::read(fx.work_file()).unwrap(),
        before,
        "already-present work item is byte-identical, untouched"
    );
}

#[test]
fn dispatch_routes_scan_with_default_dirs_under_store_home() {
    let fx = Fixture::new("dispatch");
    let store_root = fx.root.join("home");
    let mut store = Store::open(&store_root).unwrap();
    let spool = store_root.join("translation-cues");
    fs::create_dir_all(&spool).unwrap();
    fs::write(spool.join(CUE_FILE), FIXTURE).unwrap();
    let report = dispatch_ok(&mut store, "localization_intake_scan", &json!({}));
    assert_eq!(report["ingested"], json!([SLUG]), "report: {report}");
    let item_path = store_root
        .join("translation-work")
        .join(format!("{SLUG}.json"));
    assert!(
        item_path.is_file(),
        "work item materialized under store home"
    );
    // Explicit dirs route to the same scan.
    fx.place_fixture();
    let report = dispatch_ok(
        &mut store,
        "localization_intake_scan",
        &json!({
            "spool_dir": fx.spool.to_str().unwrap(),
            "work_dir": fx.work.to_str().unwrap(),
        }),
    );
    assert_eq!(report["ingested"], json!([SLUG]));
}

// ---------- adversarial ----------

#[test]
fn different_cue_id_for_same_slug_conflicts_and_leaves_file_untouched() {
    let fx = Fixture::new("conflict");
    fx.place_fixture();
    assert_eq!(fx.scan()["ingested"], json!([SLUG]));
    let before = fs::read(fx.work_file()).unwrap();

    let mut changed = fixture_cue();
    changed["archive_bytes"] = json!(734003201);
    resign(&mut changed);
    fx.place(CUE_FILE, &changed.to_string());
    let report = fx.scan();
    assert_eq!(report["ingested"], json!([]), "report: {report}");
    assert_eq!(report["conflicts"], json!([SLUG]));
    assert_eq!(report["refused"], json!([]));
    assert_eq!(
        fs::read(fx.work_file()).unwrap(),
        before,
        "conflicting cue never overwrites the work item"
    );
}

#[test]
fn tampered_payload_without_resigning_is_refused_by_name() {
    let fx = Fixture::new("tamper");
    let mut tampered = fixture_cue();
    tampered["archive_bytes"] = json!(1);
    fx.place(CUE_FILE, &tampered.to_string());
    let report = fx.scan();
    assert_eq!(report["ingested"], json!([]));
    assert_eq!(refused_codes(&report), ["cue_id_mismatch"]);
    assert_eq!(report["refused"][0]["file"], CUE_FILE);
    assert!(
        report["refused"][0]["message"]
            .as_str()
            .unwrap()
            .contains("cue_id does not match"),
        "refusal names the integrity failure: {report}"
    );
    assert!(!fx.work_file().exists(), "tampered cue is never ingested");
}

#[test]
fn wrong_format_string_is_refused() {
    let fx = Fixture::new("format");
    let mut wrong = fixture_cue();
    wrong["format"] = json!("fathom-translation-cue/2");
    resign(&mut wrong);
    fx.place(CUE_FILE, &wrong.to_string());
    let report = fx.scan();
    assert_eq!(report["ingested"], json!([]));
    assert_eq!(refused_codes(&report), ["cue_wrong_format"]);
    assert!(!fx.work_file().exists());
}

#[test]
fn s3_status_not_cleared_is_refused() {
    let fx = Fixture::new("s3");
    let mut excluded = fixture_cue();
    excluded["s3_status"] = json!("EXCLUDED");
    resign(&mut excluded);
    fx.place(CUE_FILE, &excluded.to_string());
    let report = fx.scan();
    assert_eq!(report["ingested"], json!([]));
    assert_eq!(refused_codes(&report), ["cue_s3_not_cleared"]);
    assert!(!fx.work_file().exists());
}

#[test]
fn malformed_json_is_refused_not_panicked() {
    let fx = Fixture::new("malformed");
    fx.place(CUE_FILE, "{ this is not json");
    fx.place("cue-0020-array.json", "[1, 2, 3]");
    let report = fx.scan();
    assert_eq!(report["ingested"], json!([]));
    assert_eq!(
        refused_codes(&report),
        ["cue_malformed_json", "cue_not_object"]
    );
    assert!(!fx.work_file().exists());
}
