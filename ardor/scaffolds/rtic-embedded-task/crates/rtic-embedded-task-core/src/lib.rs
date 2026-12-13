//! Framework-free domain core for the RTIC embedded-task template.
//!
//! A validated, bounded, fixed-capacity in-memory item store with
//! typed errors. `#![no_std]` and allocation-free: labels live in
//! fixed byte arrays, items in a fixed slot array, so the store can
//! be owned by an RTIC `#[shared]` resource on a Cortex-M target
//! and unit-tested on any host. No framework (or any) dependency —
//! enforced by the template grep gate on this crate's manifest.
//!
//! Contract: [`ItemStore::add`] validates before it mutates — a
//! rejected add leaves the store unchanged. Capacities are the
//! named constants [`CAPACITY_ITEMS`] and [`LABEL_LEN_MAX`].

#![no_std]
#![forbid(unsafe_code)]

use core::fmt;

/// Maximum number of items the store can hold at once.
pub const CAPACITY_ITEMS: usize = 16;

/// Maximum label length, in bytes. Labels are ASCII/UTF-8 text.
pub const LABEL_LEN_MAX: usize = 32;

/// An item identifier, issued sequentially from 1 by the store.
pub type ItemId = u32;

/// One stored item: an id, a validated label, and a reading value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    id: ItemId,
    label_len: u8,
    label: [u8; LABEL_LEN_MAX],
    value: i32,
}

impl Item {
    /// The store-issued identifier of this item.
    pub fn id(&self) -> ItemId {
        self.id
    }

    /// The item's label, as validated UTF-8 text.
    pub fn label(&self) -> &str {
        let len = usize::from(self.label_len);
        // Invariant: `add` only stores labels that passed
        // `str::from_utf8`-equivalent validation (the input was a
        // `&str`), so this slice is always valid UTF-8.
        core::str::from_utf8(&self.label[..len]).unwrap_or("")
    }

    /// The item's reading value.
    pub fn value(&self) -> i32 {
        self.value
    }
}

/// Why a store operation was rejected. Rejection never mutates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// The label was empty (or all whitespace after trimming).
    EmptyLabel,
    /// The label exceeded [`LABEL_LEN_MAX`] bytes.
    LabelTooLong {
        /// The byte length that was rejected.
        len: usize,
        /// The maximum accepted byte length.
        max: usize,
    },
    /// The store already holds [`CAPACITY_ITEMS`] items.
    StoreFull {
        /// The capacity that was reached.
        capacity: usize,
    },
    /// No item with this id exists in the store.
    NotFound {
        /// The id that was looked up.
        id: ItemId,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::EmptyLabel => write!(f, "label is empty"),
            StoreError::LabelTooLong { len, max } => {
                write!(f, "label is {len} bytes, maximum is {max}")
            }
            StoreError::StoreFull { capacity } => {
                write!(f, "store is full at {capacity} items")
            }
            StoreError::NotFound { id } => write!(f, "no item with id {id}"),
        }
    }
}

impl core::error::Error for StoreError {}

/// A bounded in-memory item store with validated adds.
///
/// Slots are a fixed array; removal frees a slot for reuse while
/// ids keep increasing, so a stale id can never alias a new item.
#[derive(Debug)]
pub struct ItemStore {
    slots: [Option<Item>; CAPACITY_ITEMS],
    next_id: ItemId,
    len: usize,
}

impl Default for ItemStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ItemStore {
    /// An empty store; the first issued id is 1.
    pub const fn new() -> Self {
        ItemStore {
            slots: [const { None }; CAPACITY_ITEMS],
            next_id: 1,
            len: 0,
        }
    }

    /// Number of items currently stored. Bounded by [`CAPACITY_ITEMS`].
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the store currently holds no items.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Validate `label` and append an item with `value`.
    ///
    /// The label is trimmed; the trimmed form is what is stored.
    /// On rejection the store is unchanged (validate → prepare →
    /// commit).
    pub fn add(&mut self, label: &str, value: i32) -> Result<ItemId, StoreError> {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            return Err(StoreError::EmptyLabel);
        }
        if trimmed.len() > LABEL_LEN_MAX {
            return Err(StoreError::LabelTooLong {
                len: trimmed.len(),
                max: LABEL_LEN_MAX,
            });
        }
        if self.len >= CAPACITY_ITEMS {
            return Err(StoreError::StoreFull {
                capacity: CAPACITY_ITEMS,
            });
        }
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.is_none())
            .expect("a free slot exists when len < CAPACITY_ITEMS");
        let id = self.next_id;
        let mut bytes = [0u8; LABEL_LEN_MAX];
        bytes[..trimmed.len()].copy_from_slice(trimmed.as_bytes());
        *slot = Some(Item {
            id,
            label_len: u8::try_from(trimmed.len()).expect("label length fits in u8"),
            label: bytes,
            value,
        });
        self.next_id = self.next_id.checked_add(1).expect("item id space exhausted");
        self.len += 1;
        Ok(id)
    }

    /// Look up an item by id.
    pub fn get(&self, id: ItemId) -> Option<&Item> {
        self.slots
            .iter()
            .filter_map(|slot| slot.as_ref())
            .find(|item| item.id == id)
    }

    /// Remove and return the item with `id`, freeing its slot.
    pub fn remove(&mut self, id: ItemId) -> Result<Item, StoreError> {
        let position = self
            .slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|item| item.id == id))
            .ok_or(StoreError::NotFound { id })?;
        let item = self.slots[position].take().expect("position holds an item");
        self.len -= 1;
        Ok(item)
    }

    /// Remove and return the oldest item (lowest live id), if any.
    ///
    /// This is the consumer side of the template's producer/consumer
    /// pair: producers `add`, the consumer drains oldest-first.
    pub fn take_oldest(&mut self) -> Option<Item> {
        let oldest_id = self
            .slots
            .iter()
            .filter_map(|slot| slot.as_ref())
            .map(|item| item.id)
            .min()?;
        self.remove(oldest_id).ok()
    }

    /// Iterate the live items in slot order (not id order).
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.slots.iter().filter_map(|slot| slot.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_get_round_trip() {
        let mut store = ItemStore::new();
        let id = store.add("temp", 21).expect("valid add");
        assert_eq!(id, 1);
        let item = store.get(id).expect("stored item");
        assert_eq!(item.label(), "temp");
        assert_eq!(item.value(), 21);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn add_trims_the_label() {
        let mut store = ItemStore::new();
        let id = store.add("  humidity  ", 55).expect("valid add");
        assert_eq!(store.get(id).expect("stored").label(), "humidity");
    }

    #[test]
    fn remove_frees_the_slot_and_ids_keep_rising() {
        let mut store = ItemStore::new();
        let first = store.add("a", 1).expect("add");
        store.remove(first).expect("remove");
        assert!(store.is_empty());
        let second = store.add("b", 2).expect("add after remove");
        assert_eq!(second, 2);
        assert_eq!(store.get(first), None);
    }

    #[test]
    fn take_oldest_drains_in_id_order() {
        let mut store = ItemStore::new();
        store.add("first", 1).expect("add");
        store.add("second", 2).expect("add");
        assert_eq!(store.take_oldest().expect("one").label(), "first");
        assert_eq!(store.take_oldest().expect("two").label(), "second");
        assert_eq!(store.take_oldest(), None);
    }
}
