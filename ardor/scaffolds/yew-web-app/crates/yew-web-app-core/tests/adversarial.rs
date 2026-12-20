//! Adversarial tests for the core item store: every rejection path
//! must leave the store unchanged.

use yew_web_app_core::{ITEMS_MAX, ItemStore, StoreError, TITLE_BYTES_MAX};

#[test]
fn empty_and_whitespace_titles_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(store.add(1, ""), Err(StoreError::EmptyTitle));
    assert_eq!(store.add(1, "   \t  "), Err(StoreError::EmptyTitle));
    assert!(store.is_empty());
}

#[test]
fn overlong_title_is_rejected_with_its_length() {
    let mut store = ItemStore::new();
    let title = "x".repeat(TITLE_BYTES_MAX + 1);
    assert_eq!(
        store.add(1, &title),
        Err(StoreError::TitleTooLong { len_bytes: TITLE_BYTES_MAX + 1 })
    );
    assert!(store.is_empty());
    // Exactly at the bound is accepted.
    let at_bound = "y".repeat(TITLE_BYTES_MAX);
    assert!(store.add(1, &at_bound).is_ok());
}

#[test]
fn duplicate_id_is_rejected_and_original_kept() {
    let mut store = ItemStore::new();
    store.add(7, "original").expect("valid add");
    assert_eq!(store.add(7, "impostor"), Err(StoreError::DuplicateId { id: 7 }));
    assert_eq!(store.get(7).expect("present").title, "original");
    assert_eq!(store.len(), 1);
}

#[test]
fn missing_id_operations_are_rejected() {
    let mut store = ItemStore::sample();
    assert_eq!(store.toggle(999), Err(StoreError::NotFound { id: 999 }));
    assert_eq!(store.remove(999), Err(StoreError::NotFound { id: 999 }));
    assert_eq!(store.len(), 3);
}

#[test]
fn store_full_is_rejected_at_capacity() {
    let mut store = ItemStore::new();
    for id in 0..ITEMS_MAX {
        let id_u32 = u32::try_from(id).expect("capacity fits u32");
        store.add(id_u32, "item").expect("under capacity");
    }
    assert_eq!(store.len(), ITEMS_MAX);
    assert_eq!(
        store.add(10_000, "one too many"),
        Err(StoreError::StoreFull { capacity: ITEMS_MAX })
    );
    assert_eq!(store.len(), ITEMS_MAX);
}
