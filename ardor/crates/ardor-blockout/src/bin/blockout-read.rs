//! blockout-read — the standalone blockout reader.
//!
//! Loads an `ardor-blockout/1` file through the ardor-blockout public
//! API only (the same surface torogao and lumen consume), validates the
//! scene, and reports it: per block, the name, collision settings,
//! vertex/face counts, volume, surface area, and bounds; then scene
//! totals. A file that fails to parse or validate is refused with the
//! named error on stderr and exit code 2.

use ardor_blockout::format;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        eprintln!("usage: blockout-read <file>");
        return ExitCode::from(2);
    }
    let text = match std::fs::read_to_string(&args[1]) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", args[1]);
            return ExitCode::from(2);
        }
    };
    let scene = match format::parse(&text) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    println!("format: {}", format::FORMAT_HEADER);
    println!("blocks: {}", scene.blocks.len());
    let mut total_vertices = 0usize;
    let mut total_faces = 0usize;
    let mut total_volume = 0.0f64;
    for b in &scene.blocks {
        let v = &b.volume;
        let (min, max) = v.aabb();
        println!(
            "block {} collision={} layer={} mask={} vertices={} faces={} edges={} volume={:.6} area={:.6} aabb=({:.6},{:.6},{:.6})..({:.6},{:.6},{:.6})",
            b.name,
            b.collision.kind.as_str(),
            b.collision.layer,
            b.collision.mask,
            v.vertices.len(),
            v.faces.len(),
            v.edges().len(),
            v.volume(),
            v.surface_area(),
            min.x,
            min.y,
            min.z,
            max.x,
            max.y,
            max.z,
        );
        total_vertices += v.vertices.len();
        total_faces += v.faces.len();
        total_volume += v.volume();
    }
    println!("totals: vertices={total_vertices} faces={total_faces} volume={total_volume:.6}");
    ExitCode::SUCCESS
}
