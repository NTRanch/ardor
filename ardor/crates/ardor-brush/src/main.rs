//! The ardor-brush CLI (Grill Build 5): ardor's
//! inspection/editing surface for torogao-paint stroke
//! specs, over plain JSON — no torogao code. Verbs:
//!
//!   ardor-brush check <spec.json>
//!       Validate a spec; print the summary or the named
//!       refusal.
//!   ardor-brush dump <spec.json>
//!       Print the spec in canonical form (keys sorted,
//!       compact) — the byte form torogao-paint emits.
//!   ardor-brush brushes
//!       Print the 11 standard brush records as a
//!       canonical JSON array.
//!   ardor-brush set-brush-param <spec.json> <key> <value>
//!       Edit one brush parameter, re-validate, print
//!       the canonical edited spec.
//!   ardor-brush spec [--brush NAME] [--seed N]
//!                    [--color R,G,B,A] [--line X1,Y1,X2,Y2]
//!       Build a one-line stroke spec (the hand surface
//!       for the dual-usability gate: its output is
//!       byte-identical to torogao-paint's brush-spec).
//!
//! Exit codes: 0 ok, 2 usage, 3 failure.

use std::process::ExitCode;

use ardor_brush::{canonical_json, line_spec, set_brush_param, standard_brush, validate_spec};
use serde_json::Value;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err((code, message)) => {
            eprintln!("ardor-brush: {message}");
            ExitCode::from(code)
        }
    }
}

type CliResult = Result<String, (u8, String)>;

fn failure(message: String) -> (u8, String) {
    (3, message)
}

fn load_spec(path: &str) -> Result<Value, (u8, String)> {
    let bytes = std::fs::read(path).map_err(|err| failure(format!("read {path}: {err}")))?;
    serde_json::from_slice(&bytes).map_err(|err| failure(format!("parse {path}: {err}")))
}

fn run(args: &[String]) -> CliResult {
    let Some(verb) = args.first() else {
        return Err((
            2,
            "usage: ardor-brush <check|dump|brushes|set-brush-param|spec> ...".to_string(),
        ));
    };
    match verb.as_str() {
        "check" => {
            let path = args
                .get(1)
                .ok_or((2, "check wants a spec file".to_string()))?;
            let spec = load_spec(path)?;
            let summary = validate_spec(&spec).map_err(failure)?;
            Ok(format!(
                "valid: pieces={} steps={} total_length={:.2} seed={} brush_type={}",
                summary.pieces,
                summary.steps,
                summary.total_length,
                summary.seed,
                summary.brush_type
            ))
        }
        "dump" => {
            let path = args
                .get(1)
                .ok_or((2, "dump wants a spec file".to_string()))?;
            let spec = load_spec(path)?;
            validate_spec(&spec).map_err(failure)?;
            Ok(canonical_json(&spec))
        }
        "brushes" => {
            let rows: Vec<Value> = ardor_brush::STANDARD_BRUSH_NAMES
                .iter()
                .map(|name| {
                    let mut row = standard_brush(name).expect("named brush exists");
                    row["name"] = Value::String((*name).to_string());
                    row
                })
                .collect();
            Ok(canonical_json(&Value::Array(rows)))
        }
        "set-brush-param" => {
            let path = args
                .get(1)
                .ok_or((2, "set-brush-param wants a spec file".to_string()))?;
            let key = args
                .get(2)
                .ok_or((2, "set-brush-param wants a key".to_string()))?;
            let value: f64 = args
                .get(3)
                .ok_or((2, "set-brush-param wants a value".to_string()))?
                .parse()
                .map_err(|_| (2, "value is not a number".to_string()))?;
            let spec = load_spec(path)?;
            let edited = set_brush_param(&spec, key, value).map_err(failure)?;
            Ok(canonical_json(&edited))
        }
        "spec" => {
            let mut brush_name = "pen".to_string();
            let mut seed: u64 = 7;
            let mut color: [u8; 4] = [0, 0, 0, 255];
            let mut line: [f64; 4] = [10.0, 10.0, 90.0, 10.0];
            let mut i = 1;
            while i < args.len() {
                let take = |i: &mut usize| -> Result<String, (u8, String)> {
                    *i += 1;
                    args.get(*i)
                        .cloned()
                        .ok_or_else(|| (2u8, "missing value".to_string()))
                };
                match args[i].as_str() {
                    "--brush" => brush_name = take(&mut i)?,
                    "--seed" => {
                        seed = take(&mut i)?
                            .parse()
                            .map_err(|_| (2u8, "seed is not a u64".to_string()))?
                    }
                    "--color" => {
                        let text = take(&mut i)?;
                        let parts: Vec<&str> = text.split(',').collect();
                        if parts.len() != 4 {
                            return Err((2, "color wants R,G,B,A".to_string()));
                        }
                        for (slot, part) in color.iter_mut().zip(parts) {
                            *slot = part
                                .parse()
                                .map_err(|_| (2u8, "color channel is not a u8".to_string()))?;
                        }
                    }
                    "--line" => {
                        let text = take(&mut i)?;
                        let parts: Vec<&str> = text.split(',').collect();
                        if parts.len() != 4 {
                            return Err((2, "line wants X1,Y1,X2,Y2".to_string()));
                        }
                        for (slot, part) in line.iter_mut().zip(parts) {
                            *slot = part.parse().map_err(|_| {
                                (2u8, "line coordinate is not a number".to_string())
                            })?;
                        }
                    }
                    other => return Err((2, format!("unknown argument {other}"))),
                }
                i += 1;
            }
            let spec = line_spec(&brush_name, seed, color, line).map_err(failure)?;
            Ok(canonical_json(&spec))
        }
        other => Err((2, format!("unknown verb {other}"))),
    }
}
