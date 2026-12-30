//! CLI surface (dual usability, by hand):
//!   ardor-autorig inspect <report.json>           slots, anchors, strands, fallbacks
//!   ardor-autorig validate-spec <spec.json>       structural validation
//!   ardor-autorig drop-strand <report.json> <part> <index>   prints the edited report
//!   ardor-autorig set-depth <report.json> <layer> <depth>    prints the edited report

use std::process::ExitCode;

use ardor_autorig::{
    Edit, apply_edit, fallbacks, get_anchor, list_slots, list_strands, validate_spec,
};
use serde_json::Value;

fn load(path: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("READ_FAILED: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("PARSE: {e}"))
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("inspect") => {
            let report = load(args.get(2).ok_or("usage: inspect <report.json>")?)?;
            for s in list_slots(&report)? {
                println!(
                    "{:<24} slot={:<14} group={:<6} depth={} split={} unknown={}",
                    s.source_name,
                    s.slot.as_deref().unwrap_or("-"),
                    s.group.as_deref().unwrap_or("-"),
                    s.depth.map(|d| d.to_string()).unwrap_or_else(|| "-".into()),
                    s.split,
                    s.unknown
                );
            }
            for name in [
                "face_box",
                "face_centroid",
                "neck_pivot",
                "body_pivot",
                "mouth_centroid",
            ] {
                println!(
                    "anchor {name}: {}",
                    get_anchor(&report, name).cloned().unwrap_or(Value::Null)
                );
            }
            let strands = list_strands(&report)?;
            println!("strands: {}", strands.len());
            for s in &strands {
                println!(
                    "  {} root={} tip={} points={}",
                    s["part"],
                    s["root"],
                    s["tip"],
                    s["path"].as_array().map(|a| a.len()).unwrap_or(0)
                );
            }
            println!("fallbacks: {}", fallbacks(&report).join(", "));
            for w in report["warnings"].as_array().cloned().unwrap_or_default() {
                println!("warning: {}", w.as_str().unwrap_or(""));
            }
            Ok(())
        }
        Some("validate-spec") => {
            let spec = load(args.get(2).ok_or("usage: validate-spec <spec.json>")?)?;
            validate_spec(&spec)?;
            println!("spec valid (structural mirror of the torogao-live2d invariants)");
            Ok(())
        }
        Some("drop-strand") => {
            let report = load(
                args.get(2)
                    .ok_or("usage: drop-strand <report> <part> <index>")?,
            )?;
            let part = args.get(3).ok_or("missing part")?.clone();
            let index: usize = args
                .get(4)
                .ok_or("missing index")?
                .parse()
                .map_err(|_| "index is not a number".to_string())?;
            let (edited, note) = apply_edit(&report, &Edit::DropStrand { part, index })?;
            eprintln!("{note}");
            println!("{}", serde_json::to_string_pretty(&edited).unwrap());
            Ok(())
        }
        Some("set-depth") => {
            let report = load(
                args.get(2)
                    .ok_or("usage: set-depth <report> <layer> <depth>")?,
            )?;
            let source_name = args.get(3).ok_or("missing layer")?.clone();
            let depth: f64 = args
                .get(4)
                .ok_or("missing depth")?
                .parse()
                .map_err(|_| "depth is not a number".to_string())?;
            let (edited, note) = apply_edit(&report, &Edit::SetDepth { source_name, depth })?;
            eprintln!("{note}");
            println!("{}", serde_json::to_string_pretty(&edited).unwrap());
            Ok(())
        }
        _ => Err("usage: ardor-autorig <inspect|validate-spec|drop-strand|set-depth> ...".into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ardor-autorig: {e}");
            ExitCode::FAILURE
        }
    }
}
