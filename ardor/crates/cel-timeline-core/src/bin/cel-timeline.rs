//! `cel-timeline` — the by-hand surface over
//! `torogao-cel-timeline/1` documents, on the
//! `cel-timeline-core` lib (the code surface).
//!
//! Usage:
//!   cel-timeline check <file>
//!   cel-timeline keys <file> <track>
//!   cel-timeline covering <file> <track> <frame>
//!   cel-timeline insert-exposure <file> <track> <frame> <count>
//!   cel-timeline extend-key <file> <track> <pos> <count>
//!   cel-timeline shrink-key <file> <track> <pos> <count>
//!   cel-timeline camera-eval <file> <track> <frame>
//!   cel-timeline camera-insert <file> <track> <frame>
//!   cel-timeline camera-delete <file> <track> <pos>
//!   cel-timeline sound-span <file> <track> <clip-index> [fps]
//!
//! The mutating subcommands rewrite the file in canonical
//! form after the operation commits; a refused operation
//! leaves the file untouched and exits non-zero.

use std::process::ExitCode;

use cel_timeline_core::canonical::{canonical_hash, serialize_canonical};
use cel_timeline_core::{
    camera_eval, covering_payload, delete_camera_key, extend_key, insert_camera_key,
    insert_exposure, shrink_key, sound_span, validate,
};
use serde_json::{Value, json};

const USAGE: &str = "usage: cel-timeline <check|keys|covering|insert-exposure|extend-key|shrink-key|camera-eval|camera-insert|camera-delete|sound-span> <file> [args...]";

fn load(path: &str) -> Result<Value, ExitCode> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("ERR read {path}: {error}");
            return Err(ExitCode::FAILURE);
        }
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(doc) => Ok(doc),
        Err(error) => {
            eprintln!("ERR parse {path}: {error}");
            Err(ExitCode::FAILURE)
        }
    }
}

fn save(path: &str, doc: &Value) -> Result<(), ExitCode> {
    let mut text = serialize_canonical(doc);
    text.push('\n');
    match std::fs::write(path, text) {
        Ok(()) => Ok(()),
        Err(error) => {
            eprintln!("ERR write {path}: {error}");
            Err(ExitCode::FAILURE)
        }
    }
}

fn print_check(doc: &Value) {
    let hash = canonical_hash(doc);
    println!("OK torogao-cel-timeline/1 {}", &hash[..16]);
}

fn run_refusal(error: cel_timeline_core::CelError) -> ExitCode {
    eprintln!("ERR {error}");
    ExitCode::FAILURE
}

fn parse_i64(text: &str, what: &str) -> Result<i64, ExitCode> {
    match text.parse::<i64>() {
        Ok(value) => Ok(value),
        Err(_) => {
            eprintln!("ERR {what} {text:?} is not an integer");
            Err(ExitCode::from(2))
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.len() < 2 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let command = args[0].as_str();
    let path = &args[1];
    let rest = &args[2..];
    let mut doc = match load(path) {
        Ok(doc) => doc,
        Err(code) => return code,
    };

    match command {
        "check" => {
            if !rest.is_empty() {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            match validate(&doc) {
                Ok(_) => {
                    print_check(&doc);
                    ExitCode::SUCCESS
                }
                Err(error) => run_refusal(error),
            }
        }
        "keys" => {
            if rest.len() != 1 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            if let Err(error) = validate(&doc) {
                return run_refusal(error);
            }
            let tracks = doc["tracks"].as_array().cloned().unwrap_or_default();
            let mut matched = false;
            for track in &tracks {
                if track["name"].as_str() != Some(rest[0].as_str()) {
                    continue;
                }
                matched = true;
                match track["kind"].as_str() {
                    Some("hold") => {
                        for key in track["keys"].as_array().cloned().unwrap_or_default() {
                            println!(
                                "{} len={} {}",
                                key["pos"],
                                key["len"],
                                key["payload"].as_str().unwrap_or("")
                            );
                        }
                    }
                    Some("camera") => {
                        for key in track["keys"].as_array().cloned().unwrap_or_default() {
                            println!(
                                "{} translate={} rotate={} scale={} easing={}",
                                key["pos"],
                                key["translate"],
                                key["rotate"],
                                key["scale"],
                                key["easing"].as_str().unwrap_or("")
                            );
                        }
                    }
                    Some("sound") => {
                        for (index, clip) in track["clips"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                            .iter()
                            .enumerate()
                        {
                            println!(
                                "{index} start={} duration_seconds={}",
                                clip["start_frame"], clip["duration_seconds"]
                            );
                        }
                    }
                    _ => {}
                }
            }
            if matched {
                ExitCode::SUCCESS
            } else {
                eprintln!("ERR TG-CEL-OP: no track named {:?}", rest[0]);
                ExitCode::FAILURE
            }
        }
        "covering" => {
            if rest.len() != 2 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let frame = match parse_i64(&rest[1], "frame") {
                Ok(frame) => frame,
                Err(code) => return code,
            };
            match covering_payload(&doc, &rest[0], frame) {
                Ok(Some(payload)) => {
                    println!("{payload}");
                    ExitCode::SUCCESS
                }
                Ok(None) => {
                    println!("null");
                    ExitCode::SUCCESS
                }
                Err(error) => run_refusal(error),
            }
        }
        "insert-exposure" | "extend-key" | "shrink-key" => {
            if rest.len() != 3 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let at = match parse_i64(&rest[1], "frame") {
                Ok(value) => value,
                Err(code) => return code,
            };
            let count = match parse_i64(&rest[2], "count") {
                Ok(value) => value,
                Err(code) => return code,
            };
            let result = match command {
                "insert-exposure" => insert_exposure(&mut doc, &rest[0], at, count),
                "extend-key" => extend_key(&mut doc, &rest[0], at, count),
                _ => shrink_key(&mut doc, &rest[0], at, count),
            };
            match result {
                Ok(()) => match save(path, &doc) {
                    Ok(()) => {
                        print_check(&doc);
                        ExitCode::SUCCESS
                    }
                    Err(code) => code,
                },
                Err(error) => run_refusal(error),
            }
        }
        "camera-eval" => {
            if rest.len() != 2 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let frame = match parse_i64(&rest[1], "frame") {
                Ok(frame) => frame,
                Err(code) => return code,
            };
            match camera_eval(&doc, &rest[0], frame) {
                Ok(state) => {
                    println!(
                        "{}",
                        json!({
                            "rotate": state.rotate,
                            "scale": state.scale,
                            "translate": [state.translate[0], state.translate[1]],
                        })
                    );
                    ExitCode::SUCCESS
                }
                Err(error) => run_refusal(error),
            }
        }
        "camera-insert" | "camera-delete" => {
            if rest.len() != 2 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let at = match parse_i64(&rest[1], "frame") {
                Ok(value) => value,
                Err(code) => return code,
            };
            let result = if command == "camera-insert" {
                insert_camera_key(&mut doc, &rest[0], at)
            } else {
                delete_camera_key(&mut doc, &rest[0], at)
            };
            match result {
                Ok(()) => match save(path, &doc) {
                    Ok(()) => {
                        print_check(&doc);
                        ExitCode::SUCCESS
                    }
                    Err(code) => code,
                },
                Err(error) => run_refusal(error),
            }
        }
        "sound-span" => {
            if rest.len() < 2 || rest.len() > 3 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let index: usize = match rest[1].parse() {
                Ok(index) => index,
                Err(_) => {
                    eprintln!("ERR clip index {:?} is not an integer", rest[1]);
                    return ExitCode::from(2);
                }
            };
            let fps = if rest.len() == 3 {
                match parse_i64(&rest[2], "fps") {
                    Ok(fps) => Some(fps),
                    Err(code) => return code,
                }
            } else {
                None
            };
            match sound_span(&doc, &rest[0], index, fps) {
                Ok((start, len, end)) => {
                    println!("{}", json!({"end": end, "len": len, "start": start}));
                    ExitCode::SUCCESS
                }
                Err(error) => run_refusal(error),
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
