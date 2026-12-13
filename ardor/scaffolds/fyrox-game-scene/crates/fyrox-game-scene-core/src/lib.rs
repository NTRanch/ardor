//! Framework-free domain core for the Fyrox game-scene template.
//!
//! A validated, bounded in-memory item store with typed errors.
//! The surface crate mirrors this store into a Fyrox `Scene`: one
//! named scene node per item. This crate names no Fyrox type — the
//! template grep gate enforces that on the `[dependencies]` section
//! of this crate's manifest.
//!
//! Contract: ids are caller-chosen `u32`s; names are trimmed,
//! non-empty, and at most [`NAME_LEN_MAX`] bytes; the store holds
//! at most [`ITEM_COUNT_MAX`] items. Every rejected operation
//! leaves the store unchanged (validate → prepare → commit).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Maximum number of items the store will hold.
pub const ITEM_COUNT_MAX: usize = 64;
/// Maximum byte length of an item name (after trimming).
pub const NAME_LEN_MAX: usize = 64;

/// One stored item: a caller-chosen id and a validated name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    id: u32,
    name: String,
}

impl Item {
    /// The item's id.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The item's validated name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Typed failures of the store. Every variant is a validation or
/// lookup failure on caller input — never an internal invariant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The name was empty after trimming.
    EmptyName,
    /// The name exceeded [`NAME_LEN_MAX`] bytes after trimming.
    NameTooLong {
        /// Byte length of the rejected name.
        len_bytes: usize,
    },
    /// An item with this id already exists.
    Duplicate {
        /// The conflicting id.
        id: u32,
    },
    /// No item with this id exists.
    NotFound {
        /// The missing id.
        id: u32,
    },
    /// The store already holds [`ITEM_COUNT_MAX`] items.
    Full,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::EmptyName => write!(f, "item name is empty"),
            StoreError::NameTooLong { len_bytes } => {
                write!(f, "item name is {len_bytes} bytes (max {NAME_LEN_MAX})")
            }
            StoreError::Duplicate { id } => write!(f, "item id {id} already exists"),
            StoreError::NotFound { id } => write!(f, "item id {id} not found"),
            StoreError::Full => write!(f, "item store is full (max {ITEM_COUNT_MAX})"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Validate a caller-supplied name; returns the trimmed name to store.
fn validate_name(raw: &str) -> Result<String, StoreError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(StoreError::EmptyName);
    }
    if name.len() > NAME_LEN_MAX {
        return Err(StoreError::NameTooLong {
            len_bytes: name.len(),
        });
    }
    Ok(name.to_owned())
}

/// A bounded in-memory store of validated items, keyed by id.
/// Iteration (`list`) is in ascending id order — deterministic by
/// construction (a `BTreeMap`, never hash-map order).
#[derive(Clone, Debug, Default)]
pub struct ItemStore {
    items: BTreeMap<u32, Item>,
}

impl ItemStore {
    /// Create an empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of items currently stored.
    pub fn len_items(&self) -> usize {
        self.items.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Insert a new item. Fails (leaving the store unchanged) on an
    /// invalid name, a duplicate id, or a full store.
    pub fn insert(&mut self, id: u32, name: &str) -> Result<&Item, StoreError> {
        let name = validate_name(name)?;
        if self.items.contains_key(&id) {
            return Err(StoreError::Duplicate { id });
        }
        if self.items.len() >= ITEM_COUNT_MAX {
            return Err(StoreError::Full);
        }
        let item = Item { id, name };
        let inserted = self.items.entry(id).or_insert(item);
        Ok(inserted)
    }

    /// Look up an item by id.
    pub fn get(&self, id: u32) -> Result<&Item, StoreError> {
        self.items.get(&id).ok_or(StoreError::NotFound { id })
    }

    /// Remove an item by id, returning it. Fails on a missing id.
    pub fn remove(&mut self, id: u32) -> Result<Item, StoreError> {
        self.items.remove(&id).ok_or(StoreError::NotFound { id })
    }

    /// All items, in ascending id order.
    pub fn list(&self) -> Vec<&Item> {
        self.items.values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_get_round_trip() {
        let mut store = ItemStore::new();
        store.insert(7, "  spawn point  ").expect("valid insert");
        let item = store.get(7).expect("present");
        assert_eq!(item.id(), 7);
        assert_eq!(item.name(), "spawn point");
        assert_eq!(store.len_items(), 1);
    }

    #[test]
    fn list_is_in_ascending_id_order() {
        let mut store = ItemStore::new();
        store.insert(9, "nine").expect("valid insert");
        store.insert(3, "three").expect("valid insert");
        store.insert(5, "five").expect("valid insert");
        let ids: Vec<u32> = store.list().iter().map(|item| item.id()).collect();
        assert_eq!(ids, vec![3, 5, 9]);
    }

    #[test]
    fn get_missing_id_is_not_found() {
        let store = ItemStore::new();
        assert_eq!(store.get(42), Err(StoreError::NotFound { id: 42 }));
    }

    #[test]
    fn remove_returns_the_item() {
        let mut store = ItemStore::new();
        store.insert(1, "one").expect("valid insert");
        let removed = store.remove(1).expect("present");
        assert_eq!(removed.name(), "one");
        assert!(store.is_empty());
    }
}
