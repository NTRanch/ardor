//! The service binary: Loco's documented CLI entry point. All
//! behaviour lives in the library (`app::App` + controllers); this
//! binary only hands the application to the Loco CLI, which is what
//! `cargo loco start`, `cargo loco routes`, and the other
//! `cargo loco …` commands drive.

#![forbid(unsafe_code)]

use loco_web_service_surface::App;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    loco_rs::cli::main::<App>().await
}
