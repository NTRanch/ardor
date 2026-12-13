//! Loco surface of the web-service template.
//!
//! Census citation: Loco, crate `loco-rs`, version of record 1.4.0,
//! licence "Apache-2.0" — CENSUS.md row 8
//! (`~/workspace/rust-framework-templates-20261212/CENSUS.md`,
//! crates.io API).
//!
//! This is the only crate in the workspace that depends on Loco. It
//! carries Loco's documented application shape: [`app::App`] (the
//! `Hooks` impl), [`controllers`] (one module per endpoint group,
//! each exposing `routes() -> Routes`), the `config/<env>.yaml`
//! files at this crate's root, and the CLI binary
//! (`src/bin/loco-web-service.rs`). All domain logic lives in the
//! framework-free `loco-web-service-core` crate.

#![forbid(unsafe_code)]

pub mod app;
pub mod controllers;

pub use app::App;
