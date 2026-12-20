//! Adversarial tests for the item store: every rejection path in the
//! core's contract, probed at and past its boundaries. A rejection
//! must leave the store unchanged.

use salvo_web_service_core::{ITEMS_MAX, ItemStore, NAME_CHARS_MAX, QUANTITY_MAX, StoreError};

#[test]
fn empty_and_overlong_names_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(store.create("", 1), Err(StoreError::InvalidName));
    let overlong = "x".repeat(NAME_CHARS_MAX + 1);
    assert_eq!(store.create(&overlong, 1), Err(StoreError::InvalidName));
    let at_max = "x".repeat(NAME_CHARS_MAX);
    assert!(store.create(&at_max, 1).is_ok());
    assert_eq!(store.len(), 1);
}

#[test]
fn separator_and_control_names_are_rejected() {
    let mut store = ItemStore::new();
    for bad in ["a/b", "a\\b", "a\tb", "a\nb", "a\u{7f}b"] {
        assert_eq!(store.create(bad, 1), Err(StoreError::InvalidName), "name {bad:?}");
    }
    assert!(store.is_empty());
}

#[test]
fn quantity_above_max_is_rejected_everywhere() {
    let mut store = ItemStore::new();
    assert_eq!(store.create("widget", QUANTITY_MAX + 1), Err(StoreError::InvalidQuantity));
    let created = store.create("widget", QUANTITY_MAX).expect("at max is accepted");
    assert_eq!(
        store.set_quantity(created.id, QUANTITY_MAX + 1),
        Err(StoreError::InvalidQuantity)
    );
    assert_eq!(store.get(created.id).map(|item| item.quantity), Some(QUANTITY_MAX));
}

#[test]
fn set_quantity_on_missing_id_is_not_found() {
    let mut store = ItemStore::new();
    assert_eq!(store.set_quantity(42, 1), Err(StoreError::NotFound));
}

#[test]
fn store_full_at_capacity() {
    let mut store = ItemStore::new();
    for index in 0..ITEMS_MAX {
        store.create(&format!("item-{index}"), 1).expect("fill");
    }
    assert_eq!(store.len(), ITEMS_MAX);
    assert_eq!(store.create("one-too-many", 1), Err(StoreError::StoreFull));
    assert_eq!(store.len(), ITEMS_MAX);
}
