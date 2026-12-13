//! Framework-free domain core for the Rocket web-service template.
//!
//! A validated, bounded in-memory item store. This crate depends on
//! no web framework: every failure is a typed [`StoreError`], and the
//! surface crate alone translates those errors into HTTP statuses.
//!
//! Bounds: at most [`ITEMS_MAX`] items, item names at most
//! [`NAME_CHARS_MAX`] characters, item bodies at most
//! [`BODY_BYTES_MAX`] bytes. Rejected operations leave the store
//! unchanged (validate, then commit).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Maximum number of items the store will hold.
pub const ITEMS_MAX: usize = 128;
/// Maximum item name length, in characters.
pub const NAME_CHARS_MAX: usize = 64;
/// Maximum item body length, in bytes.
pub const BODY_BYTES_MAX: usize = 4096;

/// One stored item. Ids are assigned by the store, starting at 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Store-assigned identifier (monotonic, never reused).
    pub id: u64,
    /// Validated item name (non-empty, unique within the store).
    pub name: String,
    /// Item body text (may be empty).
    pub body: String,
}

/// Every way a store operation can fail. Expected failures are typed
/// errors, never panics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// The name was empty or all whitespace.
    EmptyName,
    /// The name exceeded [`NAME_CHARS_MAX`] characters.
    NameTooLong {
        /// The length that was rejected, in characters.
        chars: usize,
    },
    /// The name contained a control character.
    ControlCharInName,
    /// The body exceeded [`BODY_BYTES_MAX`] bytes.
    BodyTooLong {
        /// The length that was rejected, in bytes.
        bytes: usize,
    },
    /// An item with this name already exists.
    DuplicateName {
        /// The duplicate name.
        name: String,
    },
    /// The store already holds [`ITEMS_MAX`] items.
    StoreFull,
    /// No item exists with this id.
    NotFound {
        /// The id that was looked up.
        id: u64,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::EmptyName => write!(f, "item name is empty"),
            StoreError::NameTooLong { chars } => {
                write!(f, "item name is {chars} chars; max is {NAME_CHARS_MAX}")
            }
            StoreError::ControlCharInName => {
                write!(f, "item name contains a control character")
            }
            StoreError::BodyTooLong { bytes } => {
                write!(f, "item body is {bytes} bytes; max is {BODY_BYTES_MAX}")
            }
            StoreError::DuplicateName { name } => {
                write!(f, "an item named {name:?} already exists")
            }
            StoreError::StoreFull => write!(f, "store is full ({ITEMS_MAX} items)"),
            StoreError::NotFound { id } => write!(f, "no item with id {id}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// A bounded in-memory item store with validated inserts.
#[derive(Debug, Default)]
pub struct ItemStore {
    items: BTreeMap<u64, Item>,
    next_id: u64,
}

impl ItemStore {
    /// Create an empty store.
    pub fn new() -> Self {
        ItemStore {
            items: BTreeMap::new(),
            next_id: 1,
        }
    }

    /// Validate `name` without touching the store.
    fn validate_name(name: &str) -> Result<(), StoreError> {
        if name.trim().is_empty() {
            return Err(StoreError::EmptyName);
        }
        let chars = name.chars().count();
        if chars > NAME_CHARS_MAX {
            return Err(StoreError::NameTooLong { chars });
        }
        if name.chars().any(char::is_control) {
            return Err(StoreError::ControlCharInName);
        }
        Ok(())
    }

    /// Insert a new item and return it (with its assigned id).
    ///
    /// Fails with a typed [`StoreError`] and leaves the store
    /// unchanged when the name or body is invalid, the name is a
    /// duplicate, or the store is full.
    pub fn insert(&mut self, name: &str, body: &str) -> Result<Item, StoreError> {
        Self::validate_name(name)?;
        if body.len() > BODY_BYTES_MAX {
            return Err(StoreError::BodyTooLong { bytes: body.len() });
        }
        if self.items.values().any(|item| item.name == name) {
            return Err(StoreError::DuplicateName {
                name: name.to_owned(),
            });
        }
        if self.items.len() >= ITEMS_MAX {
            return Err(StoreError::StoreFull);
        }
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).expect("id space exhausted");
        let item = Item {
            id,
            name: name.to_owned(),
            body: body.to_owned(),
        };
        let prior = self.items.insert(id, item.clone());
        assert!(prior.is_none(), "fresh id must not collide");
        Ok(item)
    }

    /// Look up one item by id.
    pub fn get(&self, id: u64) -> Result<&Item, StoreError> {
        self.items.get(&id).ok_or(StoreError::NotFound { id })
    }

    /// All items, in ascending id order.
    pub fn list(&self) -> Vec<&Item> {
        self.items.values().collect()
    }

    /// Number of items currently stored.
    pub fn count(&self) -> usize {
        self.items.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_assigns_monotonic_ids() {
        let mut store = ItemStore::new();
        let first = store.insert("alpha", "one").expect("first insert");
        let second = store.insert("beta", "two").expect("second insert");
        assert_eq!(first.id, 1);
        assert_eq!(second.id, 2);
        assert_eq!(store.count(), 2);
    }

    #[test]
    fn get_round_trips_and_list_is_ordered() {
        let mut store = ItemStore::new();
        store.insert("beta", "two").expect("insert");
        store.insert("alpha", "one").expect("insert");
        assert_eq!(store.get(2).expect("get").name, "alpha");
        let names: Vec<&str> = store.list().iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, vec!["beta", "alpha"]);
    }

    #[test]
    fn duplicate_name_is_rejected_without_mutation() {
        let mut store = ItemStore::new();
        store.insert("alpha", "one").expect("insert");
        let err = store.insert("alpha", "again").expect_err("duplicate");
        assert_eq!(
            err,
            StoreError::DuplicateName {
                name: "alpha".to_owned()
            }
        );
        assert_eq!(store.count(), 1);
    }
}
