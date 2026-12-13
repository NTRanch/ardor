//! Framework-free domain core for the Embassy embedded-task template.
//!
//! A validated, bounded in-memory item store with typed errors. This
//! crate depends on nothing — in particular no Embassy crate — so the
//! domain logic builds and tests on any target, and the surface
//! crate's tasks are the only Embassy contact. Contract:
//! - Labels are accepted only if non-empty after trimming, at most
//!   [`MAX_LABEL_BYTES`] bytes, and not already present.
//! - The store holds at most [`MAX_ITEMS`] items; ids are issued
//!   monotonically from 1 and never reused within a store's life.
//! - A rejected `add` leaves the store unchanged.

#![forbid(unsafe_code)]

use std::fmt;

/// Maximum number of items the store holds at once.
pub const MAX_ITEMS: usize = 64;

/// Maximum accepted label length, in bytes.
pub const MAX_LABEL_BYTES: usize = 64;

/// One stored item: a monotonically issued id and its validated label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    id: u64,
    label: String,
}

impl Item {
    /// The item's id (issued from 1, monotonically increasing).
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The item's validated label (trimmed, non-empty).
    pub fn label(&self) -> &str {
        &self.label
    }
}

/// Why an `add` was rejected. A rejection never mutates the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// The label was empty (or only whitespace) after trimming.
    EmptyLabel,
    /// The label exceeded [`MAX_LABEL_BYTES`] bytes.
    LabelTooLong {
        /// The offending label's byte length.
        len: usize,
        /// The bound it exceeded.
        max: usize,
    },
    /// An item with the same label is already stored.
    DuplicateLabel {
        /// The duplicated label.
        label: String,
    },
    /// The store already holds [`MAX_ITEMS`] items.
    StoreFull {
        /// The store's capacity.
        capacity: usize,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::EmptyLabel => write!(f, "label is empty"),
            StoreError::LabelTooLong { len, max } => {
                write!(f, "label is {len} bytes, over the {max}-byte bound")
            }
            StoreError::DuplicateLabel { label } => {
                write!(f, "label {label:?} is already stored")
            }
            StoreError::StoreFull { capacity } => {
                write!(f, "store is full at {capacity} items")
            }
        }
    }
}

impl std::error::Error for StoreError {}

/// The bounded in-memory item store the surface's tasks drive.
#[derive(Debug, Default)]
pub struct ItemStore {
    items: Vec<Item>,
    next_id: u64,
}

impl ItemStore {
    /// A new, empty store. Const, so the store can be constructed
    /// inside a `static` (the surface's shared-state mutex).
    pub const fn new() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
        }
    }

    /// Validate and store `label`, returning the new item's id.
    ///
    /// Validation order is fixed: trim, emptiness, byte bound,
    /// duplicate, capacity — so a label that fails several checks
    /// reports the first. On any error the store is unchanged.
    pub fn add(&mut self, label: &str) -> Result<u64, StoreError> {
        let label = label.trim();
        if label.is_empty() {
            return Err(StoreError::EmptyLabel);
        }
        if label.len() > MAX_LABEL_BYTES {
            return Err(StoreError::LabelTooLong {
                len: label.len(),
                max: MAX_LABEL_BYTES,
            });
        }
        if self.items.iter().any(|item| item.label == label) {
            return Err(StoreError::DuplicateLabel {
                label: label.to_owned(),
            });
        }
        if self.items.len() >= MAX_ITEMS {
            return Err(StoreError::StoreFull {
                capacity: MAX_ITEMS,
            });
        }
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).expect("id space exhausted");
        assert!(self.next_id > id, "ids must increase monotonically");
        self.items.push(Item {
            id,
            label: label.to_owned(),
        });
        Ok(id)
    }

    /// The item with `id`, if present.
    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// All items, in insertion order.
    pub fn list(&self) -> &[Item] {
        &self.items
    }

    /// How many items the store currently holds (at most [`MAX_ITEMS`]).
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
    fn add_assigns_monotonic_ids_from_one() {
        let mut store = ItemStore::new();
        assert_eq!(store.add("alpha"), Ok(1));
        assert_eq!(store.add("bravo"), Ok(2));
        assert_eq!(store.len(), 2);
        assert_eq!(store.get(1).map(Item::label), Some("alpha"));
        assert_eq!(store.get(2).map(Item::label), Some("bravo"));
    }

    #[test]
    fn add_trims_surrounding_whitespace() {
        let mut store = ItemStore::new();
        let id = store.add("  padded  ").expect("padded label is valid");
        assert_eq!(store.get(id).map(Item::label), Some("padded"));
    }

    #[test]
    fn list_preserves_insertion_order() {
        let mut store = ItemStore::new();
        store.add("charlie").expect("valid");
        store.add("alpha").expect("valid");
        store.add("bravo").expect("valid");
        let labels: Vec<&str> = store.list().iter().map(Item::label).collect();
        assert_eq!(labels, ["charlie", "alpha", "bravo"]);
        assert!(!store.is_empty());
    }
}
