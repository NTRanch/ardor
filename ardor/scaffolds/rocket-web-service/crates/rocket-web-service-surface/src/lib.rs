//! Rocket surface for the web-service template.
//!
//! This crate is the only one that depends on Rocket (pinned
//! `rocket = "=0.5.4"`, CENSUS.md row 4). It owns the Rocket builder,
//! the managed state wrapping the framework-free core store, and the
//! route handlers. Handlers are thin: extract guards, call one core
//! operation, map the typed core outcome to a responder.
//!
//! Instance creation ([`build_rocket`]) is separated from launch so
//! tests dispatch against the identical instance headlessly through
//! Rocket's documented local client (`rocket::local::blocking`).

#![forbid(unsafe_code)]

use std::sync::Mutex;

use rocket::http::Status;
use rocket::{Build, Rocket, State};

use rocket_web_service_core::ItemStore;

/// The managed service state: the core store behind a mutex, so the
/// managed value is `Send + Sync` as Rocket requires.
pub struct ServiceState {
    store: Mutex<ItemStore>,
}

impl ServiceState {
    /// Create the service state, seeded with one example item so the
    /// resource route has a deterministic first record (id 1).
    pub fn seeded() -> Self {
        let mut store = ItemStore::new();
        store
            .insert("example-item", "seeded by the surface builder")
            .expect("seed item is valid by construction");
        ServiceState {
            store: Mutex::new(store),
        }
    }
}

/// Health route: reports that the service is up and how many items
/// the store currently holds.
#[rocket::get("/health")]
fn health(state: &State<ServiceState>) -> (Status, String) {
    match state.store.lock() {
        Ok(store) => (Status::Ok, format!("ok items={}", store.count())),
        Err(_) => (
            Status::InternalServerError,
            "error: service state lock poisoned".to_owned(),
        ),
    }
}

/// Resource route: one item by id, rendered as `id name body`.
/// A missing id maps to 404 through the `Option` responder; a
/// poisoned lock maps to an explicit 500.
#[rocket::get("/items/<id>")]
fn get_item(state: &State<ServiceState>, id: u64) -> (Status, String) {
    match state.store.lock() {
        Ok(store) => match store.get(id) {
            Ok(item) => (
                Status::Ok,
                format!("{} {} {}", item.id, item.name, item.body),
            ),
            Err(_) => (Status::NotFound, format!("error: no item with id {id}")),
        },
        Err(_) => (
            Status::InternalServerError,
            "error: service state lock poisoned".to_owned(),
        ),
    }
}

/// Build the Rocket instance with managed state and all routes
/// mounted. `main.rs` launches exactly this instance; tests dispatch
/// against it through the local client.
pub fn build_rocket() -> Rocket<Build> {
    rocket::build()
        .manage(ServiceState::seeded())
        .mount("/", rocket::routes![health, get_item])
}
