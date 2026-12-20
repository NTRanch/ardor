//! Framework-free domain core for the Actix web-service template.
//!
//! The core is a validated, bounded, in-memory item store: the domain
//! service the Actix surface adapts to HTTP. It names no framework
//! type and depends on no framework crate (a mechanical gate greps
//! this crate's `Cargo.toml` dependency list for one), so it can be
//! tested — and reused — with no web framework present.
//!
//! Contract:
//! - Names are trimmed, must be non-empty, and at most
//!   [`NAME_BYTES_MAX`] bytes; notes at most [`NOTE_BYTES_MAX`] bytes.
//! - The store holds at most [`ITEMS_MAX`] items; ids are issued
//!   monotonically from 1 and never reused.
//! - Every rejection is a typed [`StoreError`]; validation happens
//!   before any mutation, so a rejected call leaves the store
//!   unchanged.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Maximum number of items the store will hold.
pub const ITEMS_MAX: usize = 1024;
/// Maximum byte length of an item name (after trimming).
pub const NAME_BYTES_MAX: usize = 64;
/// Maximum byte length of an item note.
pub const NOTE_BYTES_MAX: usize = 512;

/// One stored item. `id` is store-issued and unique for the store's
/// lifetime.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Item {
    /// Store-issued identifier, monotonically increasing from 1.
    pub id: u64,
    /// Validated item name (trimmed, 1..=[`NAME_BYTES_MAX`] bytes).
    pub name: String,
    /// Item note (0..=[`NOTE_BYTES_MAX`] bytes).
    pub note: String,
}

/// Every way a store operation can be rejected. The surface crate
/// maps each variant to exactly one HTTP status; the mapping is
/// exhaustive by construction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StoreError {
    /// The name was empty after trimming, or over the byte bound.
    InvalidName,
    /// The note was over the byte bound.
    InvalidNote,
    /// No item exists under the requested id.
    NotFound {
        /// The id that was looked up.
        id: u64,
    },
    /// The store already holds [`ITEMS_MAX`] items.
    Full,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::InvalidName => write!(f, "invalid item name"),
            StoreError::InvalidNote => write!(f, "invalid item note"),
            StoreError::NotFound { id } => write!(f, "no item with id {id}"),
            StoreError::Full => write!(f, "item store is full"),
        }
    }
}

impl std::error::Error for StoreError {}

/// A bounded in-memory item store. Single-owner: share it across
/// threads only behind a lock (the surface uses `Mutex<ItemStore>`).
#[derive(Debug, Default)]
pub struct ItemStore {
    items: BTreeMap<u64, Item>,
    next_id: u64,
}

impl ItemStore {
    /// An empty store whose first issued id will be 1.
    pub fn new() -> Self {
        Self {
            items: BTreeMap::new(),
            next_id: 1,
        }
    }

    /// Validate and insert a new item, returning it with its issued
    /// id. Validation precedes mutation: on `Err` the store is
    /// unchanged.
    pub fn create(&mut self, name: &str, note: &str) -> Result<Item, StoreError> {
        let name = name.trim();
        if name.is_empty() || name.len() > NAME_BYTES_MAX {
            return Err(StoreError::InvalidName);
        }
        if note.len() > NOTE_BYTES_MAX {
            return Err(StoreError::InvalidNote);
        }
        if self.items.len() >= ITEMS_MAX {
            return Err(StoreError::Full);
        }
        let id = self.next_id;
        self.next_id = id.checked_add(1).expect("item id space exhausted");
        let item = Item {
            id,
            name: name.to_owned(),
            note: note.to_owned(),
        };
        let replaced = self.items.insert(id, item.clone());
        assert!(replaced.is_none(), "issued ids are unique");
        Ok(item)
    }

    /// Fetch one item by id.
    pub fn get(&self, id: u64) -> Result<Item, StoreError> {
        self.items
            .get(&id)
            .cloned()
            .ok_or(StoreError::NotFound { id })
    }

    /// All items, in ascending id order (the map's key order).
    pub fn list(&self) -> Vec<Item> {
        self.items.values().cloned().collect()
    }

    /// How many items the store currently holds (0..=[`ITEMS_MAX`]).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the store holds no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_then_get_roundtrips() {
        let mut store = ItemStore::new();
        let created = store.create("alpha", "first").expect("valid create");
        assert_eq!(created.id, 1);
        assert_eq!(created.name, "alpha");
        assert_eq!(store.get(1).expect("stored"), created);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn ids_increase_and_list_is_in_id_order() {
        let mut store = ItemStore::new();
        let a = store.create("a", "").expect("valid create");
        let b = store.create("b", "").expect("valid create");
        assert!(b.id > a.id);
        let ids: Vec<u64> = store.list().iter().map(|item| item.id).collect();
        assert_eq!(ids, vec![a.id, b.id]);
    }

    #[test]
    fn names_are_trimmed_on_create() {
        let mut store = ItemStore::new();
        let created = store.create("  padded  ", "").expect("valid create");
        assert_eq!(created.name, "padded");
    }
}
