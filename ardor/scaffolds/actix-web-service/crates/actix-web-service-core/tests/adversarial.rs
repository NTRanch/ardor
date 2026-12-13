//! Adversarial tests for the item store: hostile and boundary inputs
//! must be rejected with the typed error, and a rejected call must
//! leave the store unchanged.

use actix_web_service_core::{ITEMS_MAX, ItemStore, NAME_BYTES_MAX, NOTE_BYTES_MAX, StoreError};

#[test]
fn empty_and_whitespace_only_names_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(store.create("", ""), Err(StoreError::InvalidName));
    assert_eq!(store.create("   \t\n ", ""), Err(StoreError::InvalidName));
    assert!(store.is_empty(), "rejected creates must not mutate");
}

#[test]
fn name_at_the_byte_bound_passes_and_one_over_fails() {
    let mut store = ItemStore::new();
    let at_bound = "n".repeat(NAME_BYTES_MAX);
    assert!(store.create(&at_bound, "").is_ok());
    let over_bound = "n".repeat(NAME_BYTES_MAX + 1);
    assert_eq!(store.create(&over_bound, ""), Err(StoreError::InvalidName));
    assert_eq!(store.len(), 1, "only the at-bound create landed");
}

#[test]
fn name_bound_counts_bytes_not_chars() {
    let mut store = ItemStore::new();
    // 'é' is two bytes in UTF-8: 33 of them are 66 bytes > 64.
    let wide = "é".repeat(33);
    assert_eq!(wide.len(), 66);
    assert_eq!(store.create(&wide, ""), Err(StoreError::InvalidName));
}

#[test]
fn note_over_the_byte_bound_is_rejected() {
    let mut store = ItemStore::new();
    let at_bound = "x".repeat(NOTE_BYTES_MAX);
    assert!(store.create("ok", &at_bound).is_ok());
    let over_bound = "x".repeat(NOTE_BYTES_MAX + 1);
    assert_eq!(store.create("ok", &over_bound), Err(StoreError::InvalidNote));
    assert_eq!(store.len(), 1);
}

#[test]
fn get_of_a_missing_id_is_a_typed_not_found() {
    let store = ItemStore::new();
    assert_eq!(store.get(0), Err(StoreError::NotFound { id: 0 }));
    assert_eq!(store.get(u64::MAX), Err(StoreError::NotFound { id: u64::MAX }));
}

#[test]
fn a_full_store_rejects_without_mutating() {
    let mut store = ItemStore::new();
    for _ in 0..ITEMS_MAX {
        store.create("item", "").expect("under capacity");
    }
    assert_eq!(store.len(), ITEMS_MAX);
    assert_eq!(store.create("one more", ""), Err(StoreError::Full));
    assert_eq!(store.len(), ITEMS_MAX);
}
