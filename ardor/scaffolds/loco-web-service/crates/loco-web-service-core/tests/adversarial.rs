//! Adversarial tests for the core store: every refusal path, both
//! sides of every bound, and the capacity ceiling. A rejection must
//! never mutate the store or consume an id.

use loco_web_service_core::{CoreError, ItemStore, ITEMS_MAX, NAME_LEN_MAX_CHARS, NOTE_LEN_MAX_CHARS};

#[test]
fn whitespace_only_name_is_empty() {
    let mut store = ItemStore::new();
    assert_eq!(store.create("   \t\n ", ""), Err(CoreError::EmptyName));
    assert!(store.is_empty());
}

#[test]
fn name_length_bound_counts_chars_not_bytes() {
    let mut store = ItemStore::new();
    // 'é' is two bytes in UTF-8: a byte-counting check would refuse
    // this name; the contract counts chars, so it is accepted.
    let at_bound = "é".repeat(NAME_LEN_MAX_CHARS);
    assert!(store.create(&at_bound, "").is_ok());
    let over_bound = "é".repeat(NAME_LEN_MAX_CHARS + 1);
    assert_eq!(
        store.create(&over_bound, ""),
        Err(CoreError::NameTooLong {
            len_chars: NAME_LEN_MAX_CHARS + 1
        })
    );
}

#[test]
fn note_length_bound_is_enforced() {
    let mut store = ItemStore::new();
    let at_bound = "n".repeat(NOTE_LEN_MAX_CHARS);
    assert!(store.create("ok", &at_bound).is_ok());
    let over_bound = "n".repeat(NOTE_LEN_MAX_CHARS + 1);
    assert_eq!(
        store.create("ok", &over_bound),
        Err(CoreError::NoteTooLong {
            len_chars: NOTE_LEN_MAX_CHARS + 1
        })
    );
}

#[test]
fn missing_id_is_a_typed_not_found() {
    let store = ItemStore::new();
    assert_eq!(store.get(0), Err(CoreError::NotFound { id: 0 }));
    assert_eq!(store.get(u64::MAX), Err(CoreError::NotFound { id: u64::MAX }));
}

#[test]
fn store_full_at_capacity_and_still_readable() {
    let mut store = ItemStore::new();
    for n in 0..ITEMS_MAX {
        store
            .create(&format!("item-{n}"), "")
            .expect("create below capacity");
    }
    assert_eq!(store.len(), ITEMS_MAX);
    assert_eq!(store.create("one too many", ""), Err(CoreError::StoreFull));
    // The refusal changed nothing: the last admitted item is intact.
    let last = store.get(ITEMS_MAX as u64).expect("last item exists");
    assert_eq!(last.name(), format!("item-{}", ITEMS_MAX - 1));
}
