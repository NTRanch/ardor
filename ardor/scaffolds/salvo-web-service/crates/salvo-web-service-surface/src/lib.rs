//! Salvo surface for the web-service template: the only crate that
//! depends on Salvo. Census of record: CENSUS.md row 6
//! (~/workspace/rust-framework-templates-20261212/CENSUS.md) — Salvo
//! 1.3.0, crates.io max_stable_version "1.3.0", licence "Apache-2.0".
//!
//! The surface owns the Router tree and the handlers. Handlers only
//! translate: path parameters in, one core call, then the outcome
//! rendered — success as plain text, each core error mapped to
//! exactly one `StatusError` (invalid → 400, duplicate → 409,
//! missing → 404, full → 507). Domain rules live in
//! `salvo-web-service-core`, never here.
//!
//! Routes:
//! - `GET /health` — liveness, plain text `ok`.
//! - `POST /items/{name}` — create an item with quantity 1.
//! - `GET /items/{id:num}` — read one item.
//! - `PUT /items/{id:num}/{quantity:num}` — replace its quantity.

#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex};

use salvo::async_trait;
use salvo::http::{StatusCode, StatusError};
use salvo::prelude::*;
use salvo_web_service_core::{Item, ItemStore, StoreError};

/// The shared store handle the handlers own. One store per service;
/// the handlers are its only access path, and no handler holds the
/// lock across an `.await` (core calls are synchronous).
pub type SharedStore = Arc<Mutex<ItemStore>>;

/// A fresh shared store (empty; the first item created takes id 1).
pub fn shared_store() -> SharedStore {
    Arc::new(Mutex::new(ItemStore::new()))
}

/// Build the service's Router over `store`.
pub fn router(store: SharedStore) -> Router {
    Router::new()
        .push(Router::with_path("health").get(health))
        .push(Router::with_path("items/{name}").post(CreateItem { store: store.clone() }))
        .push(
            Router::with_path("items/{id:num}")
                .get(GetItem { store: store.clone() })
                .push(Router::with_path("{quantity:num}").put(SetQuantity { store })),
        )
}

/// Liveness endpoint: no state, always `ok`.
#[handler]
async fn health() -> &'static str {
    "ok"
}

/// Render one item as bounded plain text (`id`, `name`, `quantity`,
/// one per line).
fn format_item(item: &Item) -> String {
    format!("id={}\nname={}\nquantity={}\n", item.id, item.name, item.quantity)
}

/// The one place core errors become HTTP errors.
fn map_error(error: StoreError) -> StatusError {
    let brief = error.to_string();
    match error {
        StoreError::InvalidName | StoreError::InvalidQuantity => {
            StatusError::bad_request().brief(brief)
        }
        StoreError::DuplicateName => StatusError::conflict().brief(brief),
        StoreError::StoreFull => StatusError::insufficient_storage().brief(brief),
        StoreError::NotFound => StatusError::not_found().brief(brief),
    }
}

/// Lock the store, recovering the guard from a poisoned lock instead
/// of panicking: a panicked handler must not wedge the service.
fn lock_store(store: &SharedStore) -> std::sync::MutexGuard<'_, ItemStore> {
    store.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `POST /items/{name}` — create an item with quantity 1.
struct CreateItem {
    store: SharedStore,
}

#[async_trait]
impl Handler for CreateItem {
    async fn handle(
        &self,
        req: &mut Request,
        _depot: &mut Depot,
        res: &mut Response,
        _ctrl: &mut FlowCtrl,
    ) {
        let Some(name) = req.param::<String>("name") else {
            res.render(StatusError::bad_request().brief("missing item name"));
            return;
        };
        let outcome = lock_store(&self.store).create(&name, 1);
        match outcome {
            Ok(item) => {
                res.status_code(StatusCode::CREATED);
                res.render(Text::Plain(format_item(&item)));
            }
            Err(error) => res.render(map_error(error)),
        }
    }
}

/// `GET /items/{id:num}` — read one item.
struct GetItem {
    store: SharedStore,
}

#[async_trait]
impl Handler for GetItem {
    async fn handle(
        &self,
        req: &mut Request,
        _depot: &mut Depot,
        res: &mut Response,
        _ctrl: &mut FlowCtrl,
    ) {
        let Some(id) = req.param::<u64>("id") else {
            res.render(StatusError::bad_request().brief("missing item id"));
            return;
        };
        let found = lock_store(&self.store).get(id).cloned();
        match found {
            Some(item) => res.render(Text::Plain(format_item(&item))),
            None => res.render(map_error(StoreError::NotFound)),
        }
    }
}

/// `PUT /items/{id:num}/{quantity:num}` — replace an item's quantity.
struct SetQuantity {
    store: SharedStore,
}

#[async_trait]
impl Handler for SetQuantity {
    async fn handle(
        &self,
        req: &mut Request,
        _depot: &mut Depot,
        res: &mut Response,
        _ctrl: &mut FlowCtrl,
    ) {
        let (Some(id), Some(quantity_raw)) =
            (req.param::<u64>("id"), req.param::<u64>("quantity"))
        else {
            res.render(StatusError::bad_request().brief("missing item id or quantity"));
            return;
        };
        let Ok(quantity) = u32::try_from(quantity_raw) else {
            res.render(map_error(StoreError::InvalidQuantity));
            return;
        };
        let outcome = lock_store(&self.store).set_quantity(id, quantity);
        match outcome {
            Ok(item) => res.render(Text::Plain(format_item(&item))),
            Err(error) => res.render(map_error(error)),
        }
    }
}
