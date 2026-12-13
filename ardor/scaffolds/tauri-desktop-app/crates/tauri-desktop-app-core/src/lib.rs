//! Framework-free domain core for the Tauri desktop-app template.
//!
//! This crate owns the domain logic of the template app: a
//! validated, bounded, in-memory item store with typed errors. It
//! depends on no UI framework, no runtime, and no serialization
//! library — the surface crate adapts these operations to Tauri
//! commands. Keeping the core framework-free is the template's
//! central rule (see the scaffold README): the domain is testable
//! without a WebView or a running app, and a framework upgrade
//! never touches this crate.
//!
//! Bounds (Tiger Style): item names are at most
//! [`NAME_LEN_MAX`] bytes after trimming, the store holds at most
//! [`ITEMS_MAX`] items, and ids are issued monotonically from 1
//! and never reused.

#![forbid(unsafe_code)]

use std::fmt;

/// Maximum byte length of an item name, after trimming whitespace.
pub const NAME_LEN_MAX: usize = 64;

/// Maximum number of items the store may hold at once.
pub const ITEMS_MAX: usize = 1024;

/// One stored item. Ids are issued by the store and never reused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Store-issued id (monotonic from 1).
    pub id: u64,
    /// Validated name (trimmed, non-empty, at most [`NAME_LEN_MAX`]
    /// bytes).
    pub name: String,
}

/// Errors the store can return. Every variant is a validation or
/// capacity outcome of caller input — never an internal fault; the
/// surface crate maps each variant onto its command error type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// The name was empty after trimming.
    EmptyName,
    /// The name exceeded [`NAME_LEN_MAX`] bytes after trimming.
    NameTooLong {
        /// The offending length in bytes.
        len_bytes: usize,
    },
    /// The store already holds [`ITEMS_MAX`] items.
    Full,
    /// No item exists with the requested id.
    NotFound {
        /// The id that was looked up.
        id: u64,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::EmptyName => write!(f, "item name is empty"),
            StoreError::NameTooLong { len_bytes } => {
                write!(f, "item name is {len_bytes} bytes; max is {NAME_LEN_MAX}")
            }
            StoreError::Full => write!(f, "item store is full (max {ITEMS_MAX} items)"),
            StoreError::NotFound { id } => write!(f, "no item with id {id}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// A bounded in-memory item store.
///
/// State transitions follow validate → prepare → commit: a
/// rejected `create` leaves the store unchanged, including the id
/// counter.
#[derive(Debug, Default)]
pub struct ItemStore {
    items: Vec<Item>,
    next_id: u64,
}

impl ItemStore {
    /// An empty store; the first issued id is 1.
    pub fn new() -> Self {
        ItemStore { items: Vec::new(), next_id: 1 }
    }

    /// Number of items currently stored (at most [`ITEMS_MAX`]).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the store holds no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// All items, in insertion order.
    pub fn list(&self) -> &[Item] {
        &self.items
    }

    /// The item with `id`, if one exists.
    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// Validate `name` and store a new item, returning it.
    ///
    /// The name is trimmed; the trimmed form is what is stored.
    /// Fails with [`StoreError::EmptyName`],
    /// [`StoreError::NameTooLong`], or [`StoreError::Full`] and
    /// leaves the store unchanged.
    pub fn create(&mut self, name: &str) -> Result<Item, StoreError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StoreError::EmptyName);
        }
        if trimmed.len() > NAME_LEN_MAX {
            return Err(StoreError::NameTooLong { len_bytes: trimmed.len() });
        }
        if self.items.len() >= ITEMS_MAX {
            return Err(StoreError::Full);
        }
        let item = Item { id: self.next_id, name: trimmed.to_string() };
        self.next_id = self.next_id.checked_add(1).expect("id space exhausted");
        self.items.push(item.clone());
        Ok(item)
    }

    /// Remove and return the item with `id`.
    ///
    /// Fails with [`StoreError::NotFound`] and leaves the store
    /// unchanged when no such item exists.
    pub fn remove(&mut self, id: u64) -> Result<Item, StoreError> {
        let position = self
            .items
            .iter()
            .position(|item| item.id == id)
            .ok_or(StoreError::NotFound { id })?;
        Ok(self.items.remove(position))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_get_list_round_trip() {
        let mut store = ItemStore::new();
        assert!(store.is_empty());
        let first = store.create("alpha").expect("create alpha");
        let second = store.create("beta").expect("create beta");
        assert_eq!(first.id, 1);
        assert_eq!(second.id, 2);
        assert_eq!(store.len(), 2);
        assert_eq!(store.get(1), Some(&first));
        assert_eq!(store.get(99), None);
        let names: Vec<&str> = store.list().iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["alpha", "beta"]);
    }

    #[test]
    fn create_trims_and_stores_the_trimmed_name() {
        let mut store = ItemStore::new();
        let item = store.create("  padded  ").expect("create padded");
        assert_eq!(item.name, "padded");
    }

    #[test]
    fn remove_returns_item_and_ids_are_not_reused() {
        let mut store = ItemStore::new();
        let first = store.create("alpha").expect("create alpha");
        let removed = store.remove(first.id).expect("remove alpha");
        assert_eq!(removed, first);
        assert!(store.is_empty());
        let next = store.create("beta").expect("create beta");
        assert_eq!(next.id, 2, "ids must not be reused after removal");
    }
}
