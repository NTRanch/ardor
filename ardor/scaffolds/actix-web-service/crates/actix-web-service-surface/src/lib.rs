//! Actix Web surface for the web-service template.
//!
//! This is the only crate in the workspace that depends on
//! `actix-web` (pinned `=4.23.0`; census citation in this crate's
//! `Cargo.toml`). It owns the `App` configuration, the handlers and
//! their extractors, the shared-state registration, and the single
//! mapping from core errors to HTTP statuses. Everything below the
//! handler layer is the framework-free core crate.
//!
//! Routes:
//! - `GET /health` — liveness, `{"status":"ok"}`.
//! - `GET /items` — every item, in id order.
//! - `POST /items` — create from a JSON body `{"name","note"}`;
//!   `201` with the created item.
//! - `GET /items/{id}` — one item by id.
//!
//! Error mapping (the one `ResponseError` impl below): core
//! validation failures are `400`, a missing item is `404`, a full
//! store is `409`. Response bodies carry only the curated error
//! text, never internal detail.

#![forbid(unsafe_code)]

use std::sync::Mutex;

use actix_web::error::ResponseError;
use actix_web::http::StatusCode;
use actix_web::{HttpResponse, web};
use actix_web_service_core::{Item, ItemStore, StoreError};
use serde::{Deserialize, Serialize};

/// The shared domain state as registered with the `App`: the core
/// store behind a mutex. Construct the `web::Data` once, outside the
/// server factory closure, and clone the handle in — state built
/// inside the closure is per-worker and de-synchronizes.
pub type SharedStore = Mutex<ItemStore>;

/// The wire shape of one item.
#[derive(Serialize)]
struct ItemView {
    id: u64,
    name: String,
    note: String,
}

impl From<Item> for ItemView {
    fn from(item: Item) -> Self {
        Self {
            id: item.id,
            name: item.name,
            note: item.note,
        }
    }
}

/// The JSON body accepted by `POST /items`.
#[derive(Deserialize)]
struct CreateItem {
    name: String,
    #[serde(default)]
    note: String,
}

/// The liveness response body.
#[derive(Serialize)]
struct HealthView {
    status: &'static str,
}

/// The error response body: curated text only.
#[derive(Serialize)]
struct ErrorView {
    error: String,
}

/// The surface's own error type: a newtype around the core's
/// [`StoreError`]. The orphan rule forbids implementing actix's
/// `ResponseError` for the core crate's type from this crate (both
/// trait and type are foreign here — error E0117, proven at this
/// template's first build gate, 2026-12-12), so the mapping lives on
/// this local wrapper and handlers convert with `?` via `From`.
#[derive(Debug)]
pub struct ApiError(StoreError);

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        Self(error)
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for ApiError {}

impl ResponseError for ApiError {
    fn status_code(&self) -> StatusCode {
        match self.0 {
            StoreError::InvalidName | StoreError::InvalidNote => StatusCode::BAD_REQUEST,
            StoreError::NotFound { .. } => StatusCode::NOT_FOUND,
            StoreError::Full => StatusCode::CONFLICT,
        }
    }

    fn error_response(&self) -> HttpResponse {
        HttpResponse::build(self.status_code()).json(ErrorView {
            error: self.0.to_string(),
        })
    }
}

/// Lock the shared store, recovering the guard from a poisoned lock
/// (a panicked handler must not wedge the service; the store's own
/// invariants are per-call and survive).
fn lock_store(state: &web::Data<SharedStore>) -> std::sync::MutexGuard<'_, ItemStore> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

async fn health() -> HttpResponse {
    HttpResponse::Ok().json(HealthView { status: "ok" })
}

async fn list_items(state: web::Data<SharedStore>) -> HttpResponse {
    let views: Vec<ItemView> = lock_store(&state)
        .list()
        .into_iter()
        .map(ItemView::from)
        .collect();
    HttpResponse::Ok().json(views)
}

async fn create_item(
    state: web::Data<SharedStore>,
    body: web::Json<CreateItem>,
) -> Result<HttpResponse, ApiError> {
    // The guard is dropped at the end of this statement: never hold
    // the lock across an await point.
    let item = lock_store(&state).create(&body.name, &body.note)?;
    Ok(HttpResponse::Created().json(ItemView::from(item)))
}

async fn get_item(
    state: web::Data<SharedStore>,
    path: web::Path<u64>,
) -> Result<HttpResponse, ApiError> {
    let item = lock_store(&state).get(path.into_inner())?;
    Ok(HttpResponse::Ok().json(ItemView::from(item)))
}

/// Register every route on an `App` (or a scope). `main` calls this
/// through `App::configure`; the headless tests call it the same way,
/// so the tested surface is the served surface.
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(web::resource("/health").route(web::get().to(health)))
        .service(
            web::resource("/items")
                .route(web::get().to(list_items))
                .route(web::post().to(create_item)),
        )
        .service(web::resource("/items/{id}").route(web::get().to(get_item)));
}
