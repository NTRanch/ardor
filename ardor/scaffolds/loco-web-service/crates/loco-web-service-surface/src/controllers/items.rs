//! The items controller: HTTP mapping over the framework-free core
//! store. Handlers are thin — extract, call the core, map the
//! result — and core errors are mapped onto Loco's client-facing
//! error variants exactly once, in [`map_core_error`].
//!
//! State: this DB-free template keeps one core store per process
//! behind a `Mutex` (the documented Loco application shape has no
//! DB-free shared-state mechanism of its own; a SeaORM-backed
//! service replaces this with models reached through `AppContext`).
//! Request tests are therefore `#[serial]`.

use std::sync::{Mutex, MutexGuard, OnceLock};

use loco_rs::{
    controller::{format, Routes},
    prelude::{get, post, Json, Path, Response},
    Error, Result,
};
use loco_web_service_core::{CoreError, Item, ItemStore};
use serde::{Deserialize, Serialize};

fn store() -> &'static Mutex<ItemStore> {
    static STORE: OnceLock<Mutex<ItemStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(ItemStore::new()))
}

fn lock_store() -> Result<MutexGuard<'static, ItemStore>> {
    store().lock().map_err(|_| Error::InternalServerError)
}

/// The wire shape of one item. A surface-owned DTO: no core type
/// appears in a response body directly.
#[derive(Debug, Serialize)]
struct ItemView {
    id: u64,
    name: String,
    note: String,
}

impl From<&Item> for ItemView {
    fn from(item: &Item) -> Self {
        Self {
            id: item.id(),
            name: item.name().to_owned(),
            note: item.note().to_owned(),
        }
    }
}

/// The create payload. Unknown fields are ignored by serde's
/// default; a missing or wrongly-typed `name` is a JSON rejection,
/// which Loco maps to a client error before the handler runs.
#[derive(Debug, Deserialize)]
struct CreateItem {
    name: String,
    #[serde(default)]
    note: String,
}

/// The one mapping from domain refusals to HTTP-facing errors:
/// a missing item is a 404; every validation refusal is a 400 with
/// the core's message. (Loco's `IntoResponse for Error` renders the
/// status; infrastructure variants would collapse to a generic 500.)
fn map_core_error(error: CoreError) -> Error {
    match error {
        CoreError::NotFound { .. } => Error::NotFound,
        other => Error::BadRequest(other.to_string()),
    }
}

async fn list() -> Result<Response> {
    let store = lock_store()?;
    let views: Vec<ItemView> = store.list().iter().map(ItemView::from).collect();
    format::json(views)
}

async fn create(Json(payload): Json<CreateItem>) -> Result<Response> {
    let mut store = lock_store()?;
    let item = store
        .create(&payload.name, &payload.note)
        .map_err(map_core_error)?;
    format::json(ItemView::from(&item))
}

async fn show(Path(id): Path<u64>) -> Result<Response> {
    let store = lock_store()?;
    let item = store.get(id).map_err(map_core_error)?;
    format::json(ItemView::from(item))
}

/// This controller's routes, mounted by `Hooks::routes`:
/// `GET /items`, `POST /items`, `GET /items/{id}`.
pub fn routes() -> Routes {
    Routes::new()
        .prefix("items")
        .add("/", get(list))
        .add("/", post(create))
        .add("/{id}", get(show))
}
