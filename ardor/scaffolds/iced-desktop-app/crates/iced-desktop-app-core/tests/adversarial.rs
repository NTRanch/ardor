//! Adversarial tests for the core store: every rejected operation
//! must leave the store unchanged, and the bounds must hold exactly
//! at their edges.

use iced_desktop_app_core::{ITEM_NAME_MAX_BYTES, ItemStore, STORE_CAPACITY_ITEMS, StoreError};

#[test]
fn empty_name_is_rejected_and_store_unchanged() {
    let mut store = ItemStore::new();
    let result = store.insert(1, "");
    assert!(matches!(result, Err(StoreError::InvalidName { .. })));
    assert!(store.is_empty());
}

#[test]
fn over_long_name_is_rejected_at_the_exact_cap() {
    let mut store = ItemStore::new();
    let at_cap = "x".repeat(ITEM_NAME_MAX_BYTES);
    assert!(store.insert(1, &at_cap).is_ok(), "name at the cap is valid");
    let over_cap = "x".repeat(ITEM_NAME_MAX_BYTES + 1);
    let result = store.insert(2, &over_cap);
    assert!(matches!(result, Err(StoreError::InvalidName { .. })));
    assert_eq!(store.len_items(), 1, "rejected insert changed nothing");
}

#[test]
fn duplicate_id_is_rejected_and_original_kept() {
    let mut store = ItemStore::new();
    store.insert(4, "first").expect("valid insert");
    let result = store.insert(4, "second");
    assert_eq!(result, Err(StoreError::DuplicateId { id: 4 }));
    assert_eq!(
        store.get(4).expect("present").name(),
        "first",
        "the original item survives a duplicate attempt"
    );
}

#[test]
fn remove_missing_id_is_rejected_and_store_unchanged() {
    let mut store = ItemStore::new();
    store.insert(4, "first").expect("valid insert");
    let result = store.remove(9);
    assert_eq!(result, Err(StoreError::NotFound { id: 9 }));
    assert_eq!(store.len_items(), 1, "rejected remove changed nothing");
}

#[test]
fn store_full_is_rejected_at_capacity() {
    let mut store = ItemStore::new();
    for id in 0..STORE_CAPACITY_ITEMS {
        let id_u32 = u32::try_from(id).expect("capacity fits in u32");
        store.insert(id_u32, "item").expect("insert under capacity");
    }
    assert_eq!(store.len_items(), STORE_CAPACITY_ITEMS);
    let overflow_id = u32::try_from(STORE_CAPACITY_ITEMS).expect("capacity fits in u32");
    let result = store.insert(overflow_id, "one too many");
    assert_eq!(
        result,
        Err(StoreError::StoreFull {
            capacity_items: STORE_CAPACITY_ITEMS
        })
    );
    assert_eq!(store.len_items(), STORE_CAPACITY_ITEMS);
}
