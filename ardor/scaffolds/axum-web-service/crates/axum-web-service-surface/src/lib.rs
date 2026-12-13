//! Axum surface for the web-service template.
//!
//! This is the only crate in the workspace that depends on the
//! framework (axum 0.8.9, pinned `=0.8.9`; census of record:
//! `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 2,
//! licence MIT). It binds the framework-free core store
//! (`axum-web-service-core`) to HTTP:
//!
//! - `GET /health` — liveness, answers `{"status":"ok"}`.
//! - `GET /items` — list all items, in insertion order.
//! - `POST /items` — create an item from a JSON `{"name": "..."}`
//!   body; answers `201` with the stored item.
//! - `GET /items/{id}` — fetch one item; `404` when unknown.
//!
//! Core errors are mapped to responses in exactly one place: the
//! [`ApiError`] `IntoResponse` implementation. Handlers share the
//! store through the `State` extractor as `Arc<Mutex<ItemStore>>`;
//! the mutex is never held across an `.await` — each handler does
//! its core work in one synchronous lock scope.

#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use axum_web_service_core::{Item, ItemStore, StoreError};
use serde::{Deserialize, Serialize};

/// Shared handler state: the core store behind a mutex.
///
/// `State` clones this per request; the `Arc` makes the clone cheap
/// (the documented pattern — docs.rs/axum, "Sharing state with
/// handlers").
pub type SharedStore = Arc<Mutex<ItemStore>>;

/// Wrap a core store as shared handler state.
pub fn shared(store: ItemStore) -> SharedStore {
    Arc::new(Mutex::new(store))
}

/// The application's router, with state applied.
///
/// This is the whole HTTP surface; `main` serves the returned
/// router, and the tests drive it headlessly through
/// `tower::ServiceExt::oneshot` — the documented test route, no
/// listener and no port.
pub fn router(store: SharedStore) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/items", get(list_items).post(create_item))
        .route("/items/{id}", get(get_item))
        .with_state(store)
}

/// JSON view of a core [`Item`] — a surface DTO; the core type
/// itself carries no serialization.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ItemDto {
    /// Store-issued id.
    pub id: u64,
    /// Validated item name.
    pub name: String,
}

impl From<&Item> for ItemDto {
    fn from(item: &Item) -> Self {
        ItemDto { id: item.id, name: item.name.clone() }
    }
}

/// Request body for `POST /items`.
#[derive(Debug, Deserialize)]
pub struct CreateItem {
    /// The item name; validated by the core (trimmed, non-empty,
    /// bounded).
    pub name: String,
}

/// The one error-to-response mapping for the surface.
///
/// Status assignment of record: validation failures are `400`,
/// a missing item is `404`, a full store is `409`. The body is a
/// bounded JSON object: `{"error": "<core error display>"}`.
pub struct ApiError(StoreError);

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        ApiError(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            StoreError::EmptyName | StoreError::NameTooLong { .. } => StatusCode::BAD_REQUEST,
            StoreError::NotFound { .. } => StatusCode::NOT_FOUND,
            StoreError::Full => StatusCode::CONFLICT,
        };
        let body = Json(serde_json::json!({ "error": self.0.to_string() }));
        (status, body).into_response()
    }
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn list_items(State(store): State<SharedStore>) -> Json<Vec<ItemDto>> {
    let items = {
        let store = store.lock().expect("store mutex poisoned");
        store.list().iter().map(ItemDto::from).collect::<Vec<_>>()
    };
    Json(items)
}

async fn create_item(
    State(store): State<SharedStore>,
    Json(payload): Json<CreateItem>,
) -> Result<(StatusCode, Json<ItemDto>), ApiError> {
    let item = {
        let mut store = store.lock().expect("store mutex poisoned");
        store.create(&payload.name)?
    };
    Ok((StatusCode::CREATED, Json(ItemDto::from(&item))))
}

async fn get_item(
    State(store): State<SharedStore>,
    Path(id): Path<u64>,
) -> Result<Json<ItemDto>, ApiError> {
    let item = {
        let store = store.lock().expect("store mutex poisoned");
        store.get(id).cloned().ok_or(StoreError::NotFound { id })?
    };
    Ok(Json(ItemDto::from(&item)))
}
