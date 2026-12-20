//! Adversarial tests for the core store: hostile labels, capacity
//! edges, stale ids. Every rejection must leave the store unchanged.

use rtic_embedded_task_core::{CAPACITY_ITEMS, ItemStore, LABEL_LEN_MAX, StoreError};

#[test]
fn empty_and_whitespace_labels_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(store.add("", 1), Err(StoreError::EmptyLabel));
    assert_eq!(store.add("   \t  ", 1), Err(StoreError::EmptyLabel));
    assert!(store.is_empty());
}

#[test]
fn overlong_label_is_rejected_at_the_boundary() {
    let mut store = ItemStore::new();
    let at_max = "x".repeat(LABEL_LEN_MAX);
    assert!(store.add(&at_max, 1).is_ok());
    let over_max = "x".repeat(LABEL_LEN_MAX + 1);
    assert_eq!(
        store.add(&over_max, 1),
        Err(StoreError::LabelTooLong {
            len: LABEL_LEN_MAX + 1,
            max: LABEL_LEN_MAX,
        })
    );
    assert_eq!(store.len(), 1);
}

#[test]
fn full_store_rejects_without_mutating() {
    let mut store = ItemStore::new();
    for index in 0..CAPACITY_ITEMS {
        store.add("reading", index as i32).expect("fill");
    }
    assert_eq!(
        store.add("one-too-many", 0),
        Err(StoreError::StoreFull {
            capacity: CAPACITY_ITEMS,
        })
    );
    assert_eq!(store.len(), CAPACITY_ITEMS);
}

#[test]
fn removing_a_missing_id_is_a_typed_error() {
    let mut store = ItemStore::new();
    store.add("temp", 21).expect("add");
    assert_eq!(store.remove(999), Err(StoreError::NotFound { id: 999 }));
    assert_eq!(store.len(), 1);
}

#[test]
fn stale_id_cannot_alias_a_new_item() {
    let mut store = ItemStore::new();
    let stale = store.add("old", 1).expect("add");
    store.remove(stale).expect("remove");
    let fresh = store.add("new", 2).expect("add");
    assert_ne!(stale, fresh);
    assert_eq!(store.get(stale), None);
    assert_eq!(store.remove(stale), Err(StoreError::NotFound { id: stale }));
}
