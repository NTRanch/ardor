//! Schisma embedding (tranche 2): ardor proves its own scene
//! build job in situ, through the estate's `schisma` crate.
//!
//! After a `scene_build_job` assembles its result — on the
//! success path and on the failure path alike — this module
//! registers checks over the job's live state (the scene
//! document, the step results, the job status, and the export
//! bytes actually written, if any), evaluates them, writes the
//! verdict record plus a `scene-build-proved` probe event via a
//! schisma [`Store`] rooted under the ardor store's `proving/`
//! subdirectory, and returns the verdict as a JSON block for the
//! job result's `proving` field.
//!
//! DESIGN §6 maker checks registered here:
//! - `last-build-verdict`: the job completed with no failed step.
//! - `template-conformance`: the scene document validates clean.
//! - `export-census-agree` (only when an export file was actually
//!   written this run): two enumerations of the export agree —
//!   the bytes re-read from disk match the in-memory export text
//!   that was written, by length and SHA-256.
//!
//! `undo-stack-bounded` is editor-internal and not observable at
//! build/export time, so it is deliberately not registered here.
//! When no export was written because the render step degraded
//! (no renderer configured), `export-census-agree` is not
//! registered either; a probe-log event names the skip instead.

use std::path::{Path, PathBuf};
use std::time::Instant;

use schisma::{Check, Expect, JsonValue, Registry, Retention, Store};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Host slug for every schisma record ardor writes.
pub const HOST: &str = "ardor";

/// The finished job's live state, as observed by the prover.
pub struct SceneBuildProveInput<'a> {
    /// The scene document the job ran over.
    pub doc: &'a Value,
    /// The per-step result objects, in run order.
    pub steps: &'a [Value],
    /// The job status string (`completed` / `failed`).
    pub status: &'a str,
    /// The job's failure message, when it failed.
    pub failure: Option<&'a str>,
    /// The job's task-store id.
    pub job_id: &'a str,
    /// The export path, when an export file was written this run.
    pub export_path: Option<PathBuf>,
    /// The exact export text written this run, when any.
    pub export_text: Option<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn to_serde(value: &JsonValue) -> Value {
    serde_json::from_str(&value.to_json()).unwrap_or(Value::Null)
}

/// Prove one finished scene build job. Returns the verdict block
/// for `result["proving"]`.
///
/// # Errors
/// A string naming the schisma failure (store open, registry
/// build, verdict write). The caller must not let an error here
/// mask the job's own outcome: it attaches
/// `{"proving": {"error": ...}}` and proceeds.
pub fn prove_scene_build(
    input: &SceneBuildProveInput<'_>,
    proving_dir: &Path,
) -> Result<Value, String> {
    let started = Instant::now();
    let mut store = Store::open(proving_dir, Retention::default()).map_err(|e| e.to_string())?;

    let any_failed_step = input
        .steps
        .iter()
        .any(|s| s.get("status").and_then(Value::as_str) == Some("failed"));
    let observed_verdict = if input.status == "completed" && !any_failed_step {
        "PASS".to_string()
    } else {
        input
            .failure
            .map(str::to_string)
            .unwrap_or_else(|| input.status.to_string())
    };

    let mut registry = Registry::new(HOST).map_err(|e| e.to_string())?;
    let verdict_probe_value = observed_verdict.clone();
    registry
        .register(
            Check::new(
                "last-build-verdict",
                "the last scene build job completed with no failed step",
                Expect::Equals(JsonValue::Str("PASS".to_string())),
                move || Ok(JsonValue::Str(verdict_probe_value.clone())),
            )
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;

    let doc_for_conformance = input.doc.clone();
    registry
        .register(
            Check::new(
                "template-conformance",
                "the scene document validates clean (scenebuild::validate is empty)",
                Expect::IsTrue,
                move || {
                    Ok(JsonValue::Bool(
                        crate::scenebuild::validate(&doc_for_conformance).is_empty(),
                    ))
                },
            )
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;

    match (&input.export_path, &input.export_text) {
        (Some(path), Some(text)) => {
            let path = path.clone();
            let text = text.clone();
            registry
                .register(
                    Check::new(
                        "export-census-agree",
                        "the export bytes on disk agree with the in-memory export text written (length + sha256)",
                        Expect::IsTrue,
                        move || {
                            let on_disk = std::fs::read(&path).map_err(schisma::Error::from)?;
                            let agree = on_disk.len() == text.len()
                                && sha256_hex(&on_disk) == sha256_hex(text.as_bytes());
                            Ok(JsonValue::Bool(agree))
                        },
                    )
                    .map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
        }
        _ => {
            store
                .record(
                    HOST,
                    "export-census-skipped",
                    JsonValue::object(vec![
                        ("job_id", JsonValue::Str(input.job_id.to_string())),
                        (
                            "reason",
                            JsonValue::Str(
                                "no export file was written this run (render step degraded or not run); export-census-agree not registered"
                                    .to_string(),
                            ),
                        ),
                    ]),
                )
                .map_err(|e| e.to_string())?;
        }
    }

    let evaluation = registry.evaluate();
    let (pass, fail, error) = evaluation.counts();
    store
        .record(
            HOST,
            "scene-build-proved",
            JsonValue::object(vec![
                ("job_id", JsonValue::Str(input.job_id.to_string())),
                ("verdict", JsonValue::Str(evaluation.verdict().to_string())),
                ("pass", JsonValue::from(pass as u64)),
                ("fail", JsonValue::from(fail as u64)),
                ("error", JsonValue::from(error as u64)),
            ]),
        )
        .map_err(|e| e.to_string())?;
    store
        .write_verdict(&evaluation)
        .map_err(|e| e.to_string())?;

    let checks: Vec<Value> = evaluation
        .results
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "description": r.description,
                "outcome": r.outcome.as_str(),
                "expected": r.expected,
                "observed": r.observed.as_ref().map(to_serde).unwrap_or(Value::Null),
                "note": r.note,
            })
        })
        .collect();
    Ok(json!({
        "host": HOST,
        "verdict": evaluation.verdict(),
        "counts": {"pass": pass, "fail": fail, "error": error},
        "checks": checks,
        "duration_ms": started.elapsed().as_millis() as u64,
        "text": schisma::report::render_text(&evaluation),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ardor-prove-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn valid_doc() -> Value {
        crate::scenebuild::blank_scene("demo", "Demo")
    }

    #[test]
    fn untampered_export_passes_all_checks() {
        let dir = scratch("pass");
        let export_path = dir.join("demo.scene.json");
        let export_text = "{\"scene\": \"demo\"}\n".to_string();
        std::fs::write(&export_path, &export_text).unwrap();
        let doc = valid_doc();
        let steps = vec![json!({"step": "validate", "status": "completed"})];
        let input = SceneBuildProveInput {
            doc: &doc,
            steps: &steps,
            status: "completed",
            failure: None,
            job_id: "task-1",
            export_path: Some(export_path),
            export_text: Some(export_text),
        };
        let block = prove_scene_build(&input, &dir.join("proving")).unwrap();
        assert_eq!(block["verdict"], "PASS");
        assert_eq!(block["counts"]["pass"], 3);
        let ids: Vec<&str> = block["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            vec![
                "last-build-verdict",
                "template-conformance",
                "export-census-agree"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tampered_export_fails_export_census_agree_by_name() {
        let dir = scratch("tamper");
        let export_path = dir.join("demo.scene.json");
        let export_text = "{\"scene\": \"demo\"}\n".to_string();
        // The file on disk was tampered with after writing: its
        // bytes differ from the in-memory export text.
        std::fs::write(&export_path, "{\"scene\": \"tampered\"}\n").unwrap();
        let doc = valid_doc();
        let steps = vec![json!({"step": "validate", "status": "completed"})];
        let input = SceneBuildProveInput {
            doc: &doc,
            steps: &steps,
            status: "completed",
            failure: None,
            job_id: "task-2",
            export_path: Some(export_path),
            export_text: Some(export_text),
        };
        let block = prove_scene_build(&input, &dir.join("proving")).unwrap();
        assert_eq!(block["verdict"], "FAIL");
        let census = block["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "export-census-agree")
            .expect("census check registered");
        assert_eq!(census["outcome"], "FAIL");
        assert_eq!(census["observed"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn degraded_run_skips_census_and_still_passes() {
        let dir = scratch("degraded");
        let doc = valid_doc();
        let steps = vec![
            json!({"step": "validate", "status": "completed"}),
            json!({"step": "render_still", "status": "degraded", "reason": "renderer_unconfigured"}),
        ];
        let input = SceneBuildProveInput {
            doc: &doc,
            steps: &steps,
            status: "completed",
            failure: None,
            job_id: "task-3",
            export_path: None,
            export_text: None,
        };
        let proving_dir = dir.join("proving");
        let block = prove_scene_build(&input, &proving_dir).unwrap();
        assert_eq!(block["verdict"], "PASS");
        assert_eq!(block["counts"]["pass"], 2);
        // The skip is named in the probe log.
        let events = std::fs::read_to_string(proving_dir.join("events.jsonl")).unwrap();
        assert!(
            events.contains("export-census-skipped"),
            "probe log names the skip: {events}"
        );
        assert!(
            events.contains("scene-build-proved"),
            "proved event: {events}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
