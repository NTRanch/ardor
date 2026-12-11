//! dab-scatter CLI: the code surface of the primitive.
//!
//! - `dab-scatter fixture --out fixture.obj` writes the shared
//!   deterministic fixture surface.
//! - `dab-scatter scatter --mesh in.obj --out placements.json
//!   [--seed N] [--density D] [--scale-min A] [--scale-max B]
//!   [--base-color R,G,B] [--variation V] [--facing F]
//!   [--camera-pos X,Y,Z] [--camera-dir X,Y,Z]` runs the scatter and
//!   writes canonical JSON placements.
//!
//! Exit codes: 0 success, 2 usage error, 3 scatter refusal (the
//! named rule is printed to stderr).

use dab_scatter::{Camera, Params, scatter, surface_from_obj, surface_to_obj, to_json};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, msg)) => {
            eprintln!("dab-scatter: {msg}");
            ExitCode::from(code)
        }
    }
}

fn run(args: &[String]) -> Result<(), (u8, String)> {
    let usage = |m: &str| (2u8, format!("{m} (see --help)"));
    match args.first().map(String::as_str) {
        Some("fixture") => {
            let out = flag(args, "--out").ok_or_else(|| usage("--out is required"))?;
            let obj = surface_to_obj(&dab_scatter::fixture_surface());
            std::fs::write(&out, obj).map_err(|e| (2, format!("write {out}: {e}")))?;
            Ok(())
        }
        Some("scatter") => {
            let mesh_path = flag(args, "--mesh").ok_or_else(|| usage("--mesh is required"))?;
            let out = flag(args, "--out").ok_or_else(|| usage("--out is required"))?;
            let text = std::fs::read_to_string(&mesh_path)
                .map_err(|e| (2, format!("read {mesh_path}: {e}")))?;
            let surface = surface_from_obj(&text).map_err(|e| (2, e))?;
            let params = Params {
                seed: parse_or(args, "--seed", 47)?,
                density: parse_or(args, "--density", 6.0)?,
                scale_min: parse_or(args, "--scale-min", 0.6)?,
                scale_max: parse_or(args, "--scale-max", 1.4)?,
                base_color: parse3_or(args, "--base-color", [0.9, 0.35, 0.2])?,
                variation: parse_or(args, "--variation", 0.6)?,
                facing: parse_or(args, "--facing", 1.0)?,
            };
            let camera = Camera {
                position: parse3_or(args, "--camera-pos", [2.5, -3.0, 2.2])?,
                direction: parse3_or(args, "--camera-dir", [-0.45, 0.55, -0.4])?,
            };
            let dabs =
                scatter(&surface, &camera, &params).map_err(|e| (3, format!("refused: {e}")))?;
            std::fs::write(&out, to_json(&dabs)).map_err(|e| (2, format!("write {out}: {e}")))?;
            println!("{} dabs", dabs.len());
            Ok(())
        }
        Some("--help") | Some("-h") | Some("help") => {
            println!(
                "usage:\n  dab-scatter fixture --out fixture.obj\n  \
                 dab-scatter scatter --mesh in.obj --out placements.json [options]\n\
                 options: --seed --density --scale-min --scale-max --base-color R,G,B\n\
                 \x20        --variation --facing --camera-pos X,Y,Z --camera-dir X,Y,Z"
            );
            Ok(())
        }
        _ => Err(usage("expected subcommand: fixture | scatter")),
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn parse_or<T: std::str::FromStr>(
    args: &[String],
    name: &str,
    default: T,
) -> Result<T, (u8, String)> {
    match flag(args, name) {
        Some(v) => v
            .parse::<T>()
            .map_err(|_| (2, format!("bad value for {name}: {v}"))),
        None => Ok(default),
    }
}

fn parse3_or(args: &[String], name: &str, default: [f64; 3]) -> Result<[f64; 3], (u8, String)> {
    match flag(args, name) {
        Some(v) => {
            let parts: Vec<&str> = v.split(',').collect();
            if parts.len() != 3 {
                return Err((2, format!("{name} expects X,Y,Z: {v}")));
            }
            let mut out = [0.0; 3];
            for (i, p) in parts.iter().enumerate() {
                out[i] = p
                    .parse::<f64>()
                    .map_err(|_| (2, format!("bad number in {name}: {p}")))?;
            }
            Ok(out)
        }
        None => Ok(default),
    }
}
