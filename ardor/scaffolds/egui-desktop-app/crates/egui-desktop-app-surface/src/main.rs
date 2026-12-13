//! Native entry point: run the desktop app under eframe.
//!
//! The documented native bootstrap (docs.rs/eframe, crate root):
//! build `NativeOptions`, call `eframe::run_native` with a
//! `CreationContext` closure returning the app. Startup is the
//! fallible boundary — `run_native` returns `eframe::Result`,
//! propagated as the process result.
#![forbid(unsafe_code)]

use egui_desktop_app_surface::DesktopApp;

fn main() -> eframe::Result {
    let native_options = eframe::NativeOptions::default();
    eframe::run_native(
        "egui desktop app",
        native_options,
        Box::new(|_cc| Ok(Box::new(DesktopApp::new()))),
    )
}
