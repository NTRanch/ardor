//! Framework-free core of the Poem web-service template.
//!
//! The domain: a small in-memory store of named items. All rules —
//! name and note validation, id allocation, the capacity bound —
//! live here, behind a typed error enum, so the store can be tested
//! without any HTTP or framework machinery. The surface crate owns
//! every Poem type and maps [`StoreError`] to HTTP statuses at the
//! handler boundary.
//!
//! Bounds (named, per Tiger Style): at most [`ITEMS_MAX`] items, item
//! names of 1..=[`NAME_BYTES_MAX`] bytes, notes of at most
//! [`NOTE_BYTES_MAX`] bytes. Ids are allocated monotonically from 1
//! and are never reused within a store's life.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Maximum number of items the store holds at once.
pub const ITEMS_MAX: usize = 256;
/// Maximum byte length of an item name (names must also be non-empty).
pub const NAME_BYTES_MAX: usize = 64;
/// Maximum byte length of an item note.
pub const NOTE_BYTES_MAX: usize = 512;

/// One stored item. The wire DTO and the stored record are the same
/// shape by design at template scale; the surface serializes this
/// type directly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Store-allocated id (monotonic from 1, never reused).
    pub id: u64,
    /// Validated name: 1..=[`NAME_BYTES_MAX`] bytes, no control chars.
    pub name: String,
    /// Free-form note: at most [`NOTE_BYTES_MAX`] bytes.
    pub note: String,
}

/// The create payload, before the store allocates an id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewItem {
    /// Candidate name; validated by [`ItemStore::create`].
    pub name: String,
    /// Candidate note; validated by [`ItemStore::create`].
    pub note: String,
}

/// Every way a store operation can fail. The surface maps each
/// variant to exactly one HTTP status; the mapping is surface law,
/// not core law — the core knows no status codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// No item with this id exists.
    NotFound {
        /// The id that was looked up.
        id: u64,
    },
    /// A name or note failed validation; `field` names the input.
    Validation {
        /// Which input failed: `"name"` or `"note"`.
        field: &'static str,
        /// Why it failed, in one bounded line.
        reason: &'static str,
    },
    /// The store already holds [`ITEMS_MAX`] items.
    AtCapacity {
        /// The capacity that was reached.
        capacity: usize,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::NotFound { id } => write!(f, "no item with id {id}"),
            StoreError::Validation { field, reason } => {
                write!(f, "invalid {field}: {reason}")
            }
            StoreError::AtCapacity { capacity } => {
                write!(f, "store is at capacity ({capacity} items)")
            }
        }
    }
}

impl std::error::Error for StoreError {}

/// The in-memory item store. Single-threaded by itself; the surface
/// shares it behind a mutex. Iteration order is id order (the map is
/// a `BTreeMap`), so listings are deterministic.
#[derive(Debug)]
pub struct ItemStore {
    items: BTreeMap<u64, Item>,
    next_id: u64,
}

impl Default for ItemStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ItemStore {
    /// An empty store; the first allocated id is 1.
    pub fn new() -> Self {
        ItemStore {
            items: BTreeMap::new(),
            next_id: 1,
        }
    }

    /// Number of items currently stored (0..=[`ITEMS_MAX`]).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the store holds no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Validate and insert a new item, returning it with its
    /// allocated id. Validation runs before any mutation: a rejected
    /// create leaves the store unchanged and consumes no id.
    pub fn create(&mut self, new: NewItem) -> Result<Item, StoreError> {
        validate_name(&new.name)?;
        validate_note(&new.note)?;
        if self.items.len() >= ITEMS_MAX {
            return Err(StoreError::AtCapacity {
                capacity: ITEMS_MAX,
            });
        }
        let id = self.next_id;
        self.next_id = id.checked_add(1).expect("id space exhausted");
        let item = Item {
            id,
            name: new.name,
            note: new.note,
        };
        let prior = self.items.insert(id, item.clone());
        assert!(prior.is_none(), "freshly allocated id must be vacant");
        Ok(item)
    }

    /// Fetch one item by id.
    pub fn get(&self, id: u64) -> Result<Item, StoreError> {
        self.items
            .get(&id)
            .cloned()
            .ok_or(StoreError::NotFound { id })
    }

    /// All items, in ascending id order. The vector is bounded by
    /// [`ITEMS_MAX`] by construction.
    pub fn list(&self) -> Vec<Item> {
        self.items.values().cloned().collect()
    }
}

fn validate_name(name: &str) -> Result<(), StoreError> {
    if name.is_empty() {
        return Err(StoreError::Validation {
            field: "name",
            reason: "must not be empty",
        });
    }
    if name.len() > NAME_BYTES_MAX {
        return Err(StoreError::Validation {
            field: "name",
            reason: "name exceeds the byte bound",
        });
    }
    if name.chars().any(char::is_control) {
        return Err(StoreError::Validation {
            field: "name",
            reason: "must not contain control characters",
        });
    }
    Ok(())
}

fn validate_note(note: &str) -> Result<(), StoreError> {
    if note.len() > NOTE_BYTES_MAX {
        return Err(StoreError::Validation {
            field: "note",
            reason: "note exceeds the byte bound",
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_item(name: &str) -> NewItem {
        NewItem {
            name: name.to_string(),
            note: String::new(),
        }
    }

    #[test]
    fn create_allocates_monotonic_ids_from_one() {
        let mut store = ItemStore::new();
        let first = store.create(new_item("alpha")).expect("first create");
        let second = store.create(new_item("beta")).expect("second create");
        assert_eq!(first.id, 1);
        assert_eq!(second.id, 2);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn get_returns_the_stored_item() {
        let mut store = ItemStore::new();
        let created = store.create(new_item("alpha")).expect("create");
        assert_eq!(store.get(created.id).expect("get"), created);
    }

    #[test]
    fn list_is_in_id_order() {
        let mut store = ItemStore::new();
        store.create(new_item("gamma")).expect("create");
        store.create(new_item("alpha")).expect("create");
        let items = store.list();
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["gamma", "alpha"]);
    }
}
