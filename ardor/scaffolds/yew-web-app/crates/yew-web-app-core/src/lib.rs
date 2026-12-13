//! Framework-free core for the Yew web-app template.
//!
//! Owns the domain state the Yew surface renders: a bounded, validated
//! in-memory item store. This crate depends on no framework crate; the
//! surface crate (`yew-web-app-surface`) maps these items into `Html`.
//! All fallible operations return the typed [`StoreError`]; rejected
//! validation leaves the store unchanged (validate, then commit).
#![forbid(unsafe_code)]

use std::error::Error;
use std::fmt;

/// Maximum number of items the store holds.
pub const ITEMS_MAX: usize = 64;
/// Maximum byte length of an item title.
pub const TITLE_BYTES_MAX: usize = 80;

/// One stored item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Caller-chosen unique id.
    pub id: u32,
    /// Validated title (trimmed, non-empty, bounded).
    pub title: String,
    /// Whether the item is marked done.
    pub done: bool,
}

/// Why a store operation was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// Title was empty after trimming.
    EmptyTitle,
    /// Title exceeded [`TITLE_BYTES_MAX`] bytes.
    TitleTooLong {
        /// Byte length of the rejected title.
        len_bytes: usize,
    },
    /// An item with this id already exists.
    DuplicateId {
        /// The conflicting id.
        id: u32,
    },
    /// No item with this id exists.
    NotFound {
        /// The missing id.
        id: u32,
    },
    /// The store already holds [`ITEMS_MAX`] items.
    StoreFull {
        /// The capacity that was reached.
        capacity: usize,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::EmptyTitle => write!(f, "title is empty"),
            StoreError::TitleTooLong { len_bytes } => {
                write!(f, "title is {len_bytes} bytes, max is {TITLE_BYTES_MAX}")
            }
            StoreError::DuplicateId { id } => write!(f, "duplicate item id {id}"),
            StoreError::NotFound { id } => write!(f, "no item with id {id}"),
            StoreError::StoreFull { capacity } => {
                write!(f, "store is full at {capacity} items")
            }
        }
    }
}

impl Error for StoreError {}

/// A bounded, validated in-memory item store.
#[derive(Clone, Debug, Default)]
pub struct ItemStore {
    items: Vec<Item>,
}

impl ItemStore {
    /// An empty store.
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// The store seeded with the template's sample items.
    ///
    /// # Panics
    /// Never in practice: the sample items satisfy every validation
    /// rule by construction; the `expect` documents that invariant.
    pub fn sample() -> Self {
        let mut store = Self::new();
        store.add(1, "Write the docs digest").expect("sample item 1 is valid");
        store.add(2, "Render the first page").expect("sample item 2 is valid");
        store
            .add(3, "Ship the template set")
            .expect("sample item 3 is valid");
        store.toggle(1).expect("sample item 1 exists");
        store
    }

    /// Number of items held.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the store holds no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items, in insertion order.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Look up one item by id.
    pub fn get(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// Validate and add an item. On rejection the store is unchanged.
    ///
    /// # Errors
    /// [`StoreError`] when the title is empty or too long, the id is
    /// already taken, or the store is at capacity.
    pub fn add(&mut self, id: u32, title: &str) -> Result<(), StoreError> {
        let title = validate_title(title)?;
        if self.get(id).is_some() {
            return Err(StoreError::DuplicateId { id });
        }
        if self.items.len() >= ITEMS_MAX {
            return Err(StoreError::StoreFull { capacity: ITEMS_MAX });
        }
        self.items.push(Item { id, title, done: false });
        Ok(())
    }

    /// Flip one item's done flag.
    ///
    /// # Errors
    /// [`StoreError::NotFound`] when no item has this id.
    pub fn toggle(&mut self, id: u32) -> Result<(), StoreError> {
        let item = self
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or(StoreError::NotFound { id })?;
        item.done = !item.done;
        Ok(())
    }

    /// Remove one item.
    ///
    /// # Errors
    /// [`StoreError::NotFound`] when no item has this id.
    pub fn remove(&mut self, id: u32) -> Result<Item, StoreError> {
        let position = self
            .items
            .iter()
            .position(|item| item.id == id)
            .ok_or(StoreError::NotFound { id })?;
        Ok(self.items.remove(position))
    }
}

/// Trim and validate a title, returning the stored form.
fn validate_title(title: &str) -> Result<String, StoreError> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(StoreError::EmptyTitle);
    }
    if trimmed.len() > TITLE_BYTES_MAX {
        return Err(StoreError::TitleTooLong { len_bytes: trimmed.len() });
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_and_list_in_insertion_order() {
        let mut store = ItemStore::new();
        assert!(store.is_empty());
        store.add(2, "second").expect("valid add");
        store.add(1, "first added, listed second").expect("valid add");
        assert_eq!(store.len(), 2);
        let ids: Vec<u32> = store.items().iter().map(|item| item.id).collect();
        assert_eq!(ids, vec![2, 1]);
    }

    #[test]
    fn add_trims_the_title() {
        let mut store = ItemStore::new();
        store.add(1, "  padded  ").expect("valid add");
        assert_eq!(store.get(1).expect("present").title, "padded");
    }

    #[test]
    fn toggle_flips_done() {
        let mut store = ItemStore::sample();
        assert!(store.get(1).expect("present").done);
        store.toggle(1).expect("present");
        assert!(!store.get(1).expect("present").done);
    }

    #[test]
    fn remove_returns_the_item() {
        let mut store = ItemStore::sample();
        let removed = store.remove(2).expect("present");
        assert_eq!(removed.title, "Render the first page");
        assert_eq!(store.len(), 2);
        assert!(store.get(2).is_none());
    }

    #[test]
    fn sample_store_shape() {
        let store = ItemStore::sample();
        assert_eq!(store.len(), 3);
        let done_count = store.items().iter().filter(|item| item.done).count();
        assert_eq!(done_count, 1);
    }
}
