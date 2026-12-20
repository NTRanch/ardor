//! Controllers: one module per endpoint group. Each module exposes
//! `pub fn routes() -> Routes` and is mounted in
//! [`crate::app::App`]'s `Hooks::routes` — the documented
//! hand-written controller route (loco.rs/docs/how-to/add-controller).

pub mod items;
