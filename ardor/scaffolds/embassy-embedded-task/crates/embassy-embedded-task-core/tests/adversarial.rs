//! Adversarial tests for the core store: every rejection path, and
//! the invariant that a rejected add never mutates the store.

use embassy_embedded_task_core::{ItemStore, MAX_ITEMS, MAX_LABEL_BYTES, StoreError};

#[test]
fn empty_and_whitespace_labels_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(store.add(""), Err(StoreError::EmptyLabel));
    assert_eq!(store.add("   \t "), Err(StoreError::EmptyLabel));
    assert!(store.is_empty(), "rejected adds must not mutate the store");
}

#[test]
fn over_long_label_is_rejected_at_the_bound() {
    let mut store = ItemStore::new();
    let at_bound = "x".repeat(MAX_LABEL_BYTES);
    assert!(store.add(&at_bound).is_ok(), "the bound itself is accepted");
    let over_bound = "y".repeat(MAX_LABEL_BYTES + 1);
    assert_eq!(
        store.add(&over_bound),
        Err(StoreError::LabelTooLong {
            len: MAX_LABEL_BYTES + 1,
            max: MAX_LABEL_BYTES,
        })
    );
    assert_eq!(store.len(), 1);
}

#[test]
fn duplicate_label_is_rejected_even_untrimmed() {
    let mut store = ItemStore::new();
    store.add("alpha").expect("first add is valid");
    assert_eq!(
        store.add("  alpha "),
        Err(StoreError::DuplicateLabel {
            label: "alpha".to_owned(),
        })
    );
    assert_eq!(store.len(), 1);
}

#[test]
fn store_full_is_rejected_at_capacity() {
    let mut store = ItemStore::new();
    for index in 0..MAX_ITEMS {
        store
            .add(&format!("item-{index}"))
            .expect("adds up to capacity are valid");
    }
    assert_eq!(
        store.add("one-too-many"),
        Err(StoreError::StoreFull {
            capacity: MAX_ITEMS,
        })
    );
    assert_eq!(store.len(), MAX_ITEMS);
}

#[test]
fn unknown_id_gets_nothing() {
    let mut store = ItemStore::new();
    store.add("alpha").expect("valid");
    assert_eq!(store.get(0), None);
    assert_eq!(store.get(999), None);
}
