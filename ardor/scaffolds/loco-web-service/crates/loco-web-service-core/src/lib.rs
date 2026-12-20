//! Framework-free core of the Loco web-service template.
//!
//! The domain service: a validated, bounded, in-memory item store.
//! This crate names no web framework — no Loco, no Axum, no HTTP
//! types — so the domain can be unit-tested in isolation and the
//! surface crate (the only Loco-owned crate) stays a thin mapping
//! layer over it. Contract:
//!
//! - Accepted input: an item name (trimmed; 1..=80 chars) and a note
//!   (0..=500 chars). Lengths are counted in `char`s, never bytes.
//! - Rejected input is a typed [`CoreError`]; nothing panics on
//!   external data, and a rejected `create` changes no state.
//! - Bounds: at most [`ITEMS_MAX`] items; ids are issued from 1
//!   upward with checked arithmetic and are never reused.
//! - The store owns its items; reads borrow, `create` returns the
//!   stored item by value (a clone is the explicit cost of crossing
//!   the surface boundary).

#![forbid(unsafe_code)]

use std::fmt;

/// Maximum length of an item name, in characters.
pub const NAME_LEN_MAX_CHARS: usize = 80;
/// Maximum length of an item note, in characters.
pub const NOTE_LEN_MAX_CHARS: usize = 500;
/// Maximum number of items the store will hold.
pub const ITEMS_MAX: usize = 1024;

/// One stored item. Fields are private; construction is only through
/// [`ItemStore::create`], so every `Item` in existence has passed
/// validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    id: u64,
    name: String,
    note: String,
}

impl Item {
    /// The store-issued id (from 1 upward, never reused).
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The validated, trimmed name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The note as supplied (may be empty).
    #[must_use]
    pub fn note(&self) -> &str {
        &self.note
    }
}

/// Everything the domain can refuse, as a typed error. The surface
/// crate maps these onto HTTP-facing errors exactly once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// The name was empty after trimming.
    EmptyName,
    /// The name exceeded [`NAME_LEN_MAX_CHARS`] characters.
    NameTooLong {
        /// The offending length, in characters.
        len_chars: usize,
    },
    /// The note exceeded [`NOTE_LEN_MAX_CHARS`] characters.
    NoteTooLong {
        /// The offending length, in characters.
        len_chars: usize,
    },
    /// The store already holds [`ITEMS_MAX`] items.
    StoreFull,
    /// No item exists with the requested id.
    NotFound {
        /// The id that was looked up.
        id: u64,
    },
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "item name must not be empty"),
            Self::NameTooLong { len_chars } => write!(
                f,
                "item name is {len_chars} chars; the limit is {NAME_LEN_MAX_CHARS}"
            ),
            Self::NoteTooLong { len_chars } => write!(
                f,
                "item note is {len_chars} chars; the limit is {NOTE_LEN_MAX_CHARS}"
            ),
            Self::StoreFull => write!(f, "item store is full ({ITEMS_MAX} items)"),
            Self::NotFound { id } => write!(f, "no item with id {id}"),
        }
    }
}

impl std::error::Error for CoreError {}

/// The item store / domain service. Single-threaded by design; the
/// surface crate serialises access when it shares one store between
/// request handlers.
#[derive(Debug, Default)]
pub struct ItemStore {
    items: Vec<Item>,
    next_id: u64,
}

impl ItemStore {
    /// An empty store; the first issued id will be 1.
    #[must_use]
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
        }
    }

    /// Validate and store a new item, returning the stored item.
    ///
    /// # Errors
    /// [`CoreError::EmptyName`], [`CoreError::NameTooLong`],
    /// [`CoreError::NoteTooLong`], or [`CoreError::StoreFull`]; on
    /// any error the store is unchanged.
    pub fn create(&mut self, name: &str, note: &str) -> Result<Item, CoreError> {
        let name_trimmed = name.trim();
        if name_trimmed.is_empty() {
            return Err(CoreError::EmptyName);
        }
        let name_len_chars = name_trimmed.chars().count();
        if name_len_chars > NAME_LEN_MAX_CHARS {
            return Err(CoreError::NameTooLong {
                len_chars: name_len_chars,
            });
        }
        let note_len_chars = note.chars().count();
        if note_len_chars > NOTE_LEN_MAX_CHARS {
            return Err(CoreError::NoteTooLong {
                len_chars: note_len_chars,
            });
        }
        if self.items.len() >= ITEMS_MAX {
            return Err(CoreError::StoreFull);
        }
        let id = self.next_id;
        self.next_id = id.checked_add(1).expect("id space exhausted");
        let item = Item {
            id,
            name: name_trimmed.to_owned(),
            note: note.to_owned(),
        };
        self.items.push(item.clone());
        Ok(item)
    }

    /// Look up one item by id.
    ///
    /// # Errors
    /// [`CoreError::NotFound`] when no item carries `id`.
    pub fn get(&self, id: u64) -> Result<&Item, CoreError> {
        self.items
            .iter()
            .find(|item| item.id == id)
            .ok_or(CoreError::NotFound { id })
    }

    /// All items, in creation order.
    #[must_use]
    pub fn list(&self) -> &[Item] {
        &self.items
    }

    /// How many items the store currently holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the store holds no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_get_roundtrip() {
        let mut store = ItemStore::new();
        let created = store.create("  first  ", "note one").expect("valid create");
        assert_eq!(created.id(), 1);
        assert_eq!(created.name(), "first");
        assert_eq!(created.note(), "note one");
        let fetched = store.get(1).expect("id 1 exists");
        assert_eq!(fetched, &created);
    }

    #[test]
    fn ids_are_sequential_and_list_is_in_creation_order() {
        let mut store = ItemStore::new();
        let a = store.create("a", "").expect("valid create");
        let b = store.create("b", "").expect("valid create");
        assert_eq!((a.id(), b.id()), (1, 2));
        let names: Vec<&str> = store.list().iter().map(Item::name).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(store.len(), 2);
        assert!(!store.is_empty());
    }

    #[test]
    fn rejected_create_changes_no_state() {
        let mut store = ItemStore::new();
        assert_eq!(store.create("", ""), Err(CoreError::EmptyName));
        assert!(store.is_empty());
        let ok = store.create("ok", "").expect("valid create");
        assert_eq!(ok.id(), 1, "a rejected create must not consume an id");
    }
}
