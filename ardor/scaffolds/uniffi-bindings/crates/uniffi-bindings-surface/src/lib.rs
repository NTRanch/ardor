//! UniFFI surface for the bindings template.
//!
//! The only crate in the workspace that depends on UniFFI. It
//! exposes the framework-free core store
//! (`uniffi_bindings_core::ItemStore`) across the FFI boundary using
//! the documented proc-macro route: `uniffi::setup_scaffolding!()`
//! at the top, `#[uniffi::export]` on the object impl, and the
//! `Record` / `Error` / `Object` derives for the boundary types.
//! The core types never cross the boundary directly — the surface
//! mirrors them (`ItemRecord`, `SurfaceError`) and translates with
//! exhaustive `From` impls, so a core variant added without a mirror
//! fails to compile here.
//!
//! This crate carries no crate-level `forbid(unsafe_code)`: the
//! scaffolding UniFFI generates in-crate contains the FFI boundary's
//! unsafe code, which is UniFFI's own, audited surface. Estate-
//! authored code in this crate writes no `unsafe` blocks of its own;
//! the core crate keeps `#![forbid(unsafe_code)]`.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use uniffi_bindings_core::{Item, ItemStore, StoreError};

uniffi::setup_scaffolding!();

/// The core item, mirrored for the FFI boundary.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ItemRecord {
    /// The item's id.
    pub id: u32,
    /// The item's validated name.
    pub name: String,
    /// The item's quantity.
    pub quantity: u32,
}

impl From<Item> for ItemRecord {
    fn from(item: Item) -> Self {
        Self {
            id: item.id(),
            name: item.name().to_owned(),
            quantity: item.quantity(),
        }
    }
}

/// The core store error, mirrored variant-for-variant for the FFI
/// boundary (the `Error` derive's default form: variant fields are
/// exposed to foreign code).
#[derive(Debug, PartialEq, Eq, uniffi::Error)]
pub enum SurfaceError {
    /// No item exists under the requested id.
    NotFound {
        /// The id that was looked up.
        id: u32,
    },
    /// An item already exists under the id used for an insert.
    DuplicateId {
        /// The conflicting id.
        id: u32,
    },
    /// The name failed validation.
    InvalidName {
        /// Human-readable reason, safe to show a client.
        reason: String,
    },
    /// The store is at capacity; the insert was refused unchanged.
    StoreFull {
        /// The capacity that was reached, in items.
        capacity_items: u64,
    },
}

impl fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SurfaceError::NotFound { id } => write!(f, "no item with id {id}"),
            SurfaceError::DuplicateId { id } => {
                write!(f, "an item with id {id} already exists")
            }
            SurfaceError::InvalidName { reason } => {
                write!(f, "invalid item name: {reason}")
            }
            SurfaceError::StoreFull { capacity_items } => {
                write!(f, "store is full at {capacity_items} items")
            }
        }
    }
}

impl std::error::Error for SurfaceError {}

impl From<StoreError> for SurfaceError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::NotFound { id } => SurfaceError::NotFound { id },
            StoreError::DuplicateId { id } => SurfaceError::DuplicateId { id },
            StoreError::InvalidName { reason } => SurfaceError::InvalidName {
                reason: reason.to_owned(),
            },
            StoreError::StoreFull { capacity_items } => SurfaceError::StoreFull {
                capacity_items: u64::try_from(capacity_items)
                    .expect("capacity is a small bounded constant"),
            },
        }
    }
}

/// The exported object: a handle on the core store, shared with
/// foreign code as an `Arc` (the UniFFI object model).
#[derive(uniffi::Object)]
pub struct ItemStoreHandle {
    inner: Mutex<ItemStore>,
}

impl ItemStoreHandle {
    /// Lock the store, recovering the guard from a poisoned mutex:
    /// a panicked caller must not wedge every later call (the store's
    /// own operations never panic on validated state, so the inner
    /// value is still consistent).
    fn lock_store(&self) -> MutexGuard<'_, ItemStore> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[uniffi::export]
impl ItemStoreHandle {
    /// Create an empty store handle.
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(ItemStore::new()),
        })
    }

    /// Insert a new item; mirrors `ItemStore::insert` and surfaces
    /// every rejection as a [`SurfaceError`].
    pub fn add_item(
        &self,
        id: u32,
        name: String,
        quantity: u32,
    ) -> Result<ItemRecord, SurfaceError> {
        let mut store = self.lock_store();
        Ok(store.insert(id, &name, quantity)?.into())
    }

    /// Look up the item under `id`.
    pub fn get_item(&self, id: u32) -> Result<ItemRecord, SurfaceError> {
        let store = self.lock_store();
        Ok(store.get(id)?.into())
    }

    /// All items, in ascending id order.
    pub fn list_items(&self) -> Vec<ItemRecord> {
        let store = self.lock_store();
        store.list().into_iter().map(ItemRecord::from).collect()
    }

    /// Number of items currently stored.
    pub fn item_count(&self) -> u32 {
        let store = self.lock_store();
        u32::try_from(store.len_items()).expect("count is bounded by the capacity constant")
    }
}

/// The store's capacity, in items — a plain exported function, so
/// the generated binding carries both an object and a free function.
#[uniffi::export]
pub fn store_capacity_items() -> u32 {
    u32::try_from(uniffi_bindings_core::STORE_CAPACITY_ITEMS)
        .expect("capacity is a small bounded constant")
}

/// A demo handle seeded with two items, for smoke checks of the
/// exported API from Rust (the foreign-language smoke check is the
/// generated binding itself; see the scaffold README's gate).
#[must_use]
pub fn demo_handle() -> Arc<ItemStoreHandle> {
    let handle = ItemStoreHandle::new();
    handle
        .add_item(1, "anvil".to_owned(), 3)
        .expect("demo seed is valid");
    handle
        .add_item(2, "bellows".to_owned(), 1)
        .expect("demo seed is valid");
    handle
}
