//! Framework-free domain core for the gpui dual-app template.
//!
//! A validated, bounded, in-memory item store. The core owns the
//! domain rules — name validation, capacity, duplicate detection —
//! and reports every expected failure as a typed [`StoreError`].
//! It depends on no UI framework and no async runtime: the surface
//! crates (GPUI desktop, ratatui TUI) own all framework contact and
//! decide how a rejected input is presented at the boundary. The
//! behaviour set defined here — insert, get, list, remove, count —
//! is the parity contract both surfaces are gated against.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Maximum number of items the store will hold.
pub const STORE_CAPACITY_ITEMS: usize = 128;

/// Maximum length of an item name, in bytes.
pub const ITEM_NAME_MAX_BYTES: usize = 64;

/// One stored item: a caller-chosen id and a validated name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    id: u32,
    name: String,
}

impl Item {
    /// The item's id.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The item's validated name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Every expected failure of a store operation.
///
/// Invalid input is reported here, never by panic; the surface
/// crates decide how each variant is presented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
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
    /// The name failed validation (empty, or over the byte cap).
    InvalidName {
        /// Human-readable reason, bounded and safe to show a client.
        reason: &'static str,
    },
    /// The store is at capacity; the insert was refused unchanged.
    StoreFull {
        /// The capacity that was reached, in items.
        capacity_items: usize,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::NotFound { id } => write!(f, "no item with id {id}"),
            StoreError::DuplicateId { id } => {
                write!(f, "an item with id {id} already exists")
            }
            StoreError::InvalidName { reason } => write!(f, "invalid item name: {reason}"),
            StoreError::StoreFull { capacity_items } => {
                write!(f, "store is full at {capacity_items} items")
            }
        }
    }
}

impl std::error::Error for StoreError {}

/// Validate a candidate item name against the domain rules.
///
/// Rejected: empty names and names over [`ITEM_NAME_MAX_BYTES`]
/// bytes. Accepted names are returned unchanged (no trimming — what
/// the caller sent is what is stored).
fn validate_name(name: &str) -> Result<(), StoreError> {
    if name.is_empty() {
        return Err(StoreError::InvalidName {
            reason: "name must not be empty",
        });
    }
    if name.len() > ITEM_NAME_MAX_BYTES {
        return Err(StoreError::InvalidName {
            reason: "name exceeds the maximum length",
        });
    }
    Ok(())
}

/// The bounded in-memory item store.
///
/// State transitions follow validate → prepare → commit: a rejected
/// operation leaves the store byte-for-byte unchanged.
#[derive(Debug, Default)]
pub struct ItemStore {
    items: BTreeMap<u32, Item>,
}

impl ItemStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self {
            items: BTreeMap::new(),
        }
    }

    /// Number of items currently stored (never exceeds the capacity).
    #[must_use]
    pub fn len_items(&self) -> usize {
        self.items.len()
    }

    /// Whether the store holds no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Insert a new item under `id` with `name`.
    ///
    /// Fails with [`StoreError::InvalidName`] before any state is
    /// touched, then [`StoreError::DuplicateId`], then
    /// [`StoreError::StoreFull`]; on any failure the store is
    /// unchanged. On success returns the stored item.
    pub fn insert(&mut self, id: u32, name: &str) -> Result<Item, StoreError> {
        validate_name(name)?;
        if self.items.contains_key(&id) {
            return Err(StoreError::DuplicateId { id });
        }
        if self.items.len() >= STORE_CAPACITY_ITEMS {
            return Err(StoreError::StoreFull {
                capacity_items: STORE_CAPACITY_ITEMS,
            });
        }
        let item = Item {
            id,
            name: name.to_owned(),
        };
        let previous = self.items.insert(id, item.clone());
        assert!(previous.is_none(), "duplicate checked above");
        Ok(item)
    }

    /// Look up the item under `id`.
    ///
    /// Fails with [`StoreError::NotFound`] when no item is stored
    /// under that id.
    pub fn get(&self, id: u32) -> Result<Item, StoreError> {
        self.items
            .get(&id)
            .cloned()
            .ok_or(StoreError::NotFound { id })
    }

    /// All items, in ascending id order (deterministic: the backing
    /// map is ordered, never hash-iteration order).
    #[must_use]
    pub fn list(&self) -> Vec<Item> {
        self.items.values().cloned().collect()
    }

    /// Remove the item under `id` and return it.
    ///
    /// Fails with [`StoreError::NotFound`] when no item is stored
    /// under that id; on failure the store is unchanged.
    pub fn remove(&mut self, id: u32) -> Result<Item, StoreError> {
        self.items.remove(&id).ok_or(StoreError::NotFound { id })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_then_get_round_trips() {
        let mut store = ItemStore::new();
        let inserted = store.insert(7, "anvil").expect("valid insert");
        assert_eq!(inserted.id(), 7);
        assert_eq!(inserted.name(), "anvil");
        assert_eq!(store.get(7).expect("present"), inserted);
        assert_eq!(store.len_items(), 1);
    }

    #[test]
    fn list_is_in_ascending_id_order() {
        let mut store = ItemStore::new();
        store.insert(9, "nine").expect("valid insert");
        store.insert(3, "three").expect("valid insert");
        store.insert(5, "five").expect("valid insert");
        let ids: Vec<u32> = store.list().iter().map(Item::id).collect();
        assert_eq!(ids, vec![3, 5, 9]);
    }

    #[test]
    fn get_missing_id_is_not_found() {
        let store = ItemStore::new();
        assert_eq!(store.get(42), Err(StoreError::NotFound { id: 42 }));
    }

    #[test]
    fn remove_returns_the_item_and_forgets_it() {
        let mut store = ItemStore::new();
        store.insert(4, "four").expect("valid insert");
        let removed = store.remove(4).expect("present");
        assert_eq!(removed.name(), "four");
        assert_eq!(store.len_items(), 0);
        assert_eq!(store.get(4), Err(StoreError::NotFound { id: 4 }));
        assert_eq!(store.remove(4), Err(StoreError::NotFound { id: 4 }));
    }
}
