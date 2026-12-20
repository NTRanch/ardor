//! Binary entry point: wiring only — all behaviour lives in the
//! surface library's `run()`.

fn main() {
    tauri_desktop_app_surface::run();
}
