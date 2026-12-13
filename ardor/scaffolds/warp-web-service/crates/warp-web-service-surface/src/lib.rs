//! Warp surface for the web-service template.
//!
//! This crate is the only one that depends on warp (pinned
//! `warp = "=0.4.4"`, census of record CENSUS.md row 7, licence MIT).
//! It composes the HTTP routes as [`Filter`]s over the framework-free
//! core store, owns the JSON wire DTOs, and maps core errors to HTTP
//! statuses at this boundary — the core never sees an HTTP type.
//!
//! Routes:
//! - `GET /health` → `200 {"status":"ok"}`
//! - `GET /items/<id>` → `200` with the item, or `404`
//! - `POST /items` with `{"id": <u32>, "name": <string>}` → `201`
//!   with the stored item, `409` on a duplicate id, `422` on an
//!   invalid name or a full store
#![forbid(unsafe_code)]

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use warp::http::StatusCode;
use warp::{Filter, Rejection, Reply};
use warp_web_service_core::{Item, ItemStore, StoreError};

/// Shared handle to the core store: cloned into every route filter,
/// so all routes act on the one store the binary constructed.
pub type SharedStore = Arc<Mutex<ItemStore>>;

/// Construct the shared store handle around an empty core store.
#[must_use]
pub fn shared_store() -> SharedStore {
    Arc::new(Mutex::new(ItemStore::new()))
}

/// JSON wire form of a core [`Item`] (surface-only type).
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ItemDto {
    /// The item's id.
    pub id: u32,
    /// The item's name.
    pub name: String,
}

impl From<Item> for ItemDto {
    fn from(item: Item) -> Self {
        Self {
            id: item.id(),
            name: item.name().to_owned(),
        }
    }
}

/// JSON error body returned for every mapped core failure.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ErrorDto {
    /// Human-readable failure description (from the core error).
    pub error: String,
}

/// The `with_store` filter: extracts a clone of the shared store
/// handle into the route that composes it.
fn with_store(
    store: SharedStore,
) -> impl Filter<Extract = (SharedStore,), Error = Infallible> + Clone {
    warp::any().map(move || Arc::clone(&store))
}

/// Map a core error to its one HTTP status + JSON error body.
fn error_reply(error: &StoreError) -> (StatusCode, ErrorDto) {
    let status = match error {
        StoreError::NotFound { .. } => StatusCode::NOT_FOUND,
        StoreError::DuplicateId { .. } => StatusCode::CONFLICT,
        StoreError::InvalidName { .. } | StoreError::StoreFull { .. } => {
            StatusCode::UNPROCESSABLE_ENTITY
        }
    };
    (
        status,
        ErrorDto {
            error: error.to_string(),
        },
    )
}

/// `GET /health` — liveness of the service shape itself.
fn health_route() -> impl Filter<Extract = (impl Reply,), Error = Rejection> + Clone {
    warp::get()
        .and(warp::path("health"))
        .and(warp::path::end())
        .map(|| warp::reply::json(&serde_json::json!({"status": "ok"})))
}

/// `GET /items/<id>` — one item by id, or the mapped 404.
fn get_item_route(
    store: SharedStore,
) -> impl Filter<Extract = (impl Reply,), Error = Rejection> + Clone {
    warp::get()
        .and(warp::path("items"))
        .and(warp::path::param::<u32>())
        .and(warp::path::end())
        .and(with_store(store))
        .map(|id: u32, store: SharedStore| {
            let guard = store.lock().expect("store mutex poisoned");
            match guard.get(id) {
                Ok(item) => {
                    let dto = ItemDto::from(item);
                    warp::reply::with_status(warp::reply::json(&dto), StatusCode::OK)
                }
                Err(error) => {
                    let (status, body) = error_reply(&error);
                    warp::reply::with_status(warp::reply::json(&body), status)
                }
            }
        })
}

/// `POST /items` — insert one item from its JSON wire form.
fn create_item_route(
    store: SharedStore,
) -> impl Filter<Extract = (impl Reply,), Error = Rejection> + Clone {
    warp::post()
        .and(warp::path("items"))
        .and(warp::path::end())
        .and(warp::body::json::<ItemDto>())
        .and(with_store(store))
        .map(|dto: ItemDto, store: SharedStore| {
            let mut guard = store.lock().expect("store mutex poisoned");
            match guard.insert(dto.id, &dto.name) {
                Ok(item) => {
                    let stored = ItemDto::from(item);
                    warp::reply::with_status(warp::reply::json(&stored), StatusCode::CREATED)
                }
                Err(error) => {
                    let (status, body) = error_reply(&error);
                    warp::reply::with_status(warp::reply::json(&body), status)
                }
            }
        })
}

/// The full route tree: every route `or`-combined, finished with the
/// rejection handler so unmatched requests get warp's default
/// rejection statuses (404 for no route, 405 for a wrong method).
///
/// The store lock is taken inside the synchronous handler bodies and
/// dropped before any await point — no handler awaits while holding
/// it.
pub fn routes(
    store: SharedStore,
) -> impl Filter<Extract = (impl Reply,), Error = Infallible> + Clone {
    health_route()
        .or(get_item_route(Arc::clone(&store)))
        .or(create_item_route(store))
        .recover(handle_rejection)
}

/// Map rejections that escape the route handlers (no route matched,
/// wrong method, malformed body) to a JSON error body with the
/// rejection's status: 404 when nothing matched, 405 for a wrong
/// method, 400 for a body that does not deserialize.
async fn handle_rejection(rejection: Rejection) -> Result<impl Reply, Infallible> {
    let status = if rejection.is_not_found() {
        StatusCode::NOT_FOUND
    } else if rejection.find::<warp::reject::MethodNotAllowed>().is_some() {
        StatusCode::METHOD_NOT_ALLOWED
    } else if rejection.find::<warp::filters::body::BodyDeserializeError>().is_some() {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    let body = ErrorDto {
        error: format!("request rejected: {status}"),
    };
    Ok(warp::reply::with_status(warp::reply::json(&body), status))
}
