//! Build script: Tauri's build integration. `tauri_build::build()`
//! reads `tauri.conf.json` (and the capabilities beside it) at
//! compile time and generates the app context the surface's
//! `generate_context!` consumes — a missing config, icon, or
//! frontend asset is therefore a build error, not a runtime one.

fn main() {
    tauri_build::build();
}
