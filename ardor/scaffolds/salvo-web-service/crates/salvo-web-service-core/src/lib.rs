//! Framework-free domain core for the Salvo web-service template.
//!
//! A small validated, bounded in-memory item store: the domain
//! service the Salvo surface exposes. This crate names no web
//! framework and no async runtime — it is synchronous, deterministic,
//! and unit-testable in isolation. The surface crate translates its
//! typed errors into HTTP status errors; no rule lives twice.
//!
//! Bounds (named, unit-carrying): item names are at most
//! [`NAME_CHARS_MAX`] characters, quantities at most
//! [`QUANTITY_MAX`], and the store holds at most [`ITEMS_MAX`] items.
//! A rejected operation leaves the store unchanged.

#![forbid(unsafe_code)]

use std::fmt;

/// Maximum item-name length, in characters.
pub const NAME_CHARS_MAX: usize = 64;
/// Maximum quantity for one item, in units.
pub const QUANTITY_MAX: u32 = 1_000_000;
/// Maximum number of items the store holds.
pub const ITEMS_MAX: usize = 1024;

/// One stored item. Ids are issued sequentially from 1 and never
/// reused within a store's lifetime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Store-issued id (sequential from 1).
    pub id: u64,
    /// Validated item name (see [`ItemStore::create`]).
    pub name: String,
    /// Quantity on hand, in units, at most [`QUANTITY_MAX`].
    pub quantity: u32,
}

/// The store's typed failure set. Every variant is one rejected
/// operation; the store is unchanged when any of them is returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The name was empty, overlong, or carried a control character
    /// or a path separator.
    InvalidName,
    /// The quantity exceeded [`QUANTITY_MAX`].
    InvalidQuantity,
    /// An item with the same name already exists.
    DuplicateName,
    /// The store already holds [`ITEMS_MAX`] items (or the id space
    /// is exhausted).
    StoreFull,
    /// No item carries the requested id.
    NotFound,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            StoreError::InvalidName => "invalid item name",
            StoreError::InvalidQuantity => "invalid quantity",
            StoreError::DuplicateName => "an item with that name already exists",
            StoreError::StoreFull => "the item store is full",
            StoreError::NotFound => "no item with that id",
        };
        f.write_str(text)
    }
}

impl std::error::Error for StoreError {}

/// The in-memory item store. One owner (the surface wraps it in
/// `Arc<Mutex<ItemStore>>`); all mutation goes through the validated
/// methods below.
#[derive(Debug)]
pub struct ItemStore {
    items: Vec<Item>,
    next_id: u64,
}

impl Default for ItemStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ItemStore {
    /// An empty store; the first created item takes id 1.
    pub fn new() -> Self {
        ItemStore { items: Vec::new(), next_id: 1 }
    }

    /// Number of items currently held, at most [`ITEMS_MAX`].
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the store holds no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Create an item with a validated unique `name` and a bounded
    /// `quantity`, returning the stored item with its issued id.
    ///
    /// Validation order is name, then quantity, then capacity, then
    /// uniqueness; any rejection leaves the store unchanged.
    pub fn create(&mut self, name: &str, quantity: u32) -> Result<Item, StoreError> {
        validate_name(name)?;
        validate_quantity(quantity)?;
        if self.items.len() >= ITEMS_MAX {
            return Err(StoreError::StoreFull);
        }
        if self.items.iter().any(|item| item.name == name) {
            return Err(StoreError::DuplicateName);
        }
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).ok_or(StoreError::StoreFull)?;
        let item = Item { id, name: name.to_owned(), quantity };
        self.items.push(item.clone());
        Ok(item)
    }

    /// Look up the item with `id`, if one exists.
    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// Replace the quantity of the item with `id`, returning the
    /// updated item. The quantity is validated before the lookup, so
    /// an out-of-range quantity is [`StoreError::InvalidQuantity`]
    /// even for a missing id.
    pub fn set_quantity(&mut self, id: u64, quantity: u32) -> Result<Item, StoreError> {
        validate_quantity(quantity)?;
        let item = self
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or(StoreError::NotFound)?;
        item.quantity = quantity;
        Ok(item.clone())
    }
}

/// Name contract: 1..=[`NAME_CHARS_MAX`] characters, no control
/// characters, no `/` or `\` (names cross into URL path segments at
/// the surface, so separators are refused at the domain boundary).
fn validate_name(name: &str) -> Result<(), StoreError> {
    let char_count = name.chars().count();
    if char_count == 0 || char_count > NAME_CHARS_MAX {
        return Err(StoreError::InvalidName);
    }
    if name.chars().any(|c| c.is_control() || c == '/' || c == '\\') {
        return Err(StoreError::InvalidName);
    }
    Ok(())
}

/// Quantity contract: at most [`QUANTITY_MAX`] units.
fn validate_quantity(quantity: u32) -> Result<(), StoreError> {
    if quantity > QUANTITY_MAX {
        return Err(StoreError::InvalidQuantity);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_issues_sequential_ids_from_one() {
        let mut store = ItemStore::new();
        let first = store.create("widget", 3).expect("first create");
        let second = store.create("gadget", 0).expect("second create");
        assert_eq!(first.id, 1);
        assert_eq!(second.id, 2);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn get_returns_the_created_item() {
        let mut store = ItemStore::new();
        let created = store.create("widget", 3).expect("create");
        assert_eq!(store.get(created.id), Some(&created));
        assert_eq!(store.get(999), None);
    }

    #[test]
    fn set_quantity_updates_in_place() {
        let mut store = ItemStore::new();
        let created = store.create("widget", 3).expect("create");
        let updated = store.set_quantity(created.id, 7).expect("set");
        assert_eq!(updated.quantity, 7);
        assert_eq!(store.get(created.id).map(|item| item.quantity), Some(7));
    }

    #[test]
    fn duplicate_name_is_rejected_and_store_unchanged() {
        let mut store = ItemStore::new();
        store.create("widget", 3).expect("create");
        assert_eq!(store.create("widget", 1), Err(StoreError::DuplicateName));
        assert_eq!(store.len(), 1);
    }
}
