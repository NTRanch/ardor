//! Poem surface of the web-service template.
//!
//! This crate owns every Poem type in the template: the `#[handler]`
//! functions, the extractors, the single [`Route`] assembly in
//! [`build_app`], and the mapping from the core's typed errors to
//! HTTP statuses. Handlers are thin by law: extract, call one core
//! operation, map the result. The shared store crosses as
//! `Data<&SharedStore>`, attached once by `.data(...)` in
//! [`build_app`]; the mutex is never held across an `.await`.
//!
//! Census of record: CENSUS.md row 5 — Poem 3.1.12, licence
//! MIT OR Apache-2.0.

#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex};

use poem::middleware::AddDataEndpoint;

use poem::{
    EndpointExt, IntoResponse, Response, Route, get, handler,
    http::StatusCode,
    web::{Data, Json, Path},
};
use poem_web_service_core::{Item, ItemStore, NewItem, StoreError};
use serde::Serialize;

/// The shared store: one core store behind a mutex, shared by every
/// handler through Poem's `Data` extractor.
pub type SharedStore = Arc<Mutex<ItemStore>>;

/// A fresh shared store, empty.
pub fn new_shared_store() -> SharedStore {
    Arc::new(Mutex::new(ItemStore::new()))
}

/// The JSON body of an error response: one bounded `error` line.
#[derive(Debug, Serialize)]
struct ErrorBody {
    error: String,
}

fn error_response(err: &StoreError) -> Response {
    let status = match err {
        StoreError::NotFound { .. } => StatusCode::NOT_FOUND,
        StoreError::Validation { .. } => StatusCode::BAD_REQUEST,
        StoreError::AtCapacity { .. } => StatusCode::CONFLICT,
    };
    let body = ErrorBody {
        error: err.to_string(),
    };
    (status, Json(body)).into_response()
}

fn lock_store(store: &SharedStore) -> std::sync::MutexGuard<'_, ItemStore> {
    store.lock().expect("store mutex poisoned")
}

#[handler]
fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

#[handler]
fn list_items(store: Data<&SharedStore>) -> impl IntoResponse {
    let items: Vec<Item> = lock_store(store.0).list();
    Json(items)
}

#[handler]
fn get_item(store: Data<&SharedStore>, Path(id): Path<u64>) -> Response {
    let found = lock_store(store.0).get(id);
    match found {
        Ok(item) => Json(item).into_response(),
        Err(err) => error_response(&err),
    }
}

#[handler]
fn create_item(store: Data<&SharedStore>, Json(new): Json<NewItem>) -> Response {
    let created = lock_store(store.0).create(new);
    match created {
        Ok(item) => (StatusCode::CREATED, Json(item)).into_response(),
        Err(err) => error_response(&err),
    }
}

/// Assemble the service's one route table around `store`.
///
/// Routes: `GET /health`, `GET /items`, `GET /items/:id`,
/// `POST /items`. All registrations live here and nowhere else —
/// Poem's `Route` panics on a duplicate path, and a single assembly
/// site is what keeps that check meaningful.
pub fn build_app(store: SharedStore) -> AddDataEndpoint<Route, SharedStore> {
    Route::new()
        .at("/health", get(health))
        .at("/items", get(list_items).post(create_item))
        .at("/items/:id", get(get_item))
        .data(store)
}
