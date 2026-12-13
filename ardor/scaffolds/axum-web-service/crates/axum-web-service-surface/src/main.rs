//! Binary entry point: build the core store, build the router, and
//! serve it. All HTTP behaviour lives in the surface library
//! (`axum_web_service_surface`); this file is wiring only.
//!
//! Binds `127.0.0.1:3000` — loopback only; a deployment that needs a
//! wider bind changes this one line deliberately.

#![forbid(unsafe_code)]

use axum_web_service_core::ItemStore;
use axum_web_service_surface::{router, shared};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = router(shared(ItemStore::new()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    axum::serve(listener, app).await
}
