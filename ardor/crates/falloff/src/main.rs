//! `falloff` CLI — the code surface of the accumulation field.
//!
//! Usage:
//!   falloff field --surface <surface.txt> --params <params.txt>
//!                 --out <field.accf> [--text <field.txt>]
//!
//! Exit codes: 0 ok · 2 usage · 3 input/data error · 4 I/O error.

use std::process::ExitCode;

use falloff::format::{parse_params, parse_surface, write_field_binary, write_field_text};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err((code, message)) => {
            eprintln!("falloff: {message}");
            ExitCode::from(code)
        }
    }
}

fn usage() -> (u8, String) {
    (
        2,
        "usage: falloff field --surface <surface.txt> --params <params.txt> \
         --out <field.accf> [--text <field.txt>]"
            .to_string(),
    )
}

fn run(args: &[String]) -> Result<String, (u8, String)> {
    if args.is_empty() || args[0] != "field" {
        return Err(usage());
    }
    let mut surface_path = None;
    let mut params_path = None;
    let mut out_path = None;
    let mut text_path = None;
    let mut i = 1;
    while i < args.len() {
        let value = args.get(i + 1).ok_or_else(usage)?;
        match args[i].as_str() {
            "--surface" => surface_path = Some(value.clone()),
            "--params" => params_path = Some(value.clone()),
            "--out" => out_path = Some(value.clone()),
            "--text" => text_path = Some(value.clone()),
            _ => return Err(usage()),
        }
        i += 2;
    }
    let surface_path = surface_path.ok_or_else(usage)?;
    let params_path = params_path.ok_or_else(usage)?;
    let out_path = out_path.ok_or_else(usage)?;

    let surface_text = read_file(&surface_path)?;
    let params_text = read_file(&params_path)?;
    let surface = parse_surface(&surface_text).map_err(|e| (3, e.to_string()))?;
    let params = parse_params(&params_text).map_err(|e| (3, e.to_string()))?;
    let field = falloff::compute_field(&surface, &params).map_err(|e| (3, e.to_string()))?;

    let binary = write_field_binary(&field);
    std::fs::write(&out_path, &binary).map_err(|e| (4, format!("cannot write {out_path}: {e}")))?;
    if let Some(text_path) = &text_path {
        std::fs::write(text_path, write_field_text(&field))
            .map_err(|e| (4, format!("cannot write {text_path}: {e}")))?;
    }
    Ok(format!(
        "points={} out={out_path} bytes={}",
        field.len(),
        binary.len()
    ))
}

fn read_file(path: &str) -> Result<String, (u8, String)> {
    std::fs::read_to_string(path).map_err(|e| (4, format!("cannot read {path}: {e}")))
}
