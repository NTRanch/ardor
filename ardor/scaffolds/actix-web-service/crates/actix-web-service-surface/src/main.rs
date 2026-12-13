//! Binary entry point: build the shared state once, then serve the
//! surface crate's `App` configuration on 127.0.0.1:8080.
//!
//! The state is constructed *outside* the `HttpServer::new` factory
//! closure and the `web::Data` handle is cloned in — the documented
//! discipline for state shared across worker threads.

#![forbid(unsafe_code)]

use std::sync::Mutex;

use actix_web::{App, HttpServer, web};
use actix_web_service_core::ItemStore;
use actix_web_service_surface::configure;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let state = web::Data::new(Mutex::new(ItemStore::new()));
    HttpServer::new(move || App::new().app_data(state.clone()).configure(configure))
        .bind(("127.0.0.1", 8080))?
        .run()
        .await
}
