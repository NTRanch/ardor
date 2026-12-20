//! Adversarial tests for the core store: every rejected operation
//! must leave the store unchanged (validate → prepare → commit).

use gpui_dual_app_core::{ITEM_NAME_MAX_BYTES, ItemStore, STORE_CAPACITY_ITEMS, StoreError};

#[test]
fn empty_name_is_rejected_and_store_unchanged() {
    let mut store = ItemStore::new();
    store.insert(1, "kept").expect("valid insert");
    let before = store.list();
    assert_eq!(
        store.insert(2, ""),
        Err(StoreError::InvalidName {
            reason: "name must not be empty"
        })
    );
    assert_eq!(store.list(), before);
}

#[test]
fn overlong_name_is_rejected_and_store_unchanged() {
    let mut store = ItemStore::new();
    let name = "x".repeat(ITEM_NAME_MAX_BYTES + 1);
    assert!(matches!(
        store.insert(1, &name),
        Err(StoreError::InvalidName { .. })
    ));
    assert!(store.is_empty());
}

#[test]
fn duplicate_id_is_rejected_and_original_kept() {
    let mut store = ItemStore::new();
    store.insert(4, "first").expect("valid insert");
    assert_eq!(
        store.insert(4, "second"),
        Err(StoreError::DuplicateId { id: 4 })
    );
    assert_eq!(store.get(4).expect("present").name(), "first");
    assert_eq!(store.len_items(), 1);
}

#[test]
fn store_full_refuses_the_insert_over_capacity() {
    let mut store = ItemStore::new();
    for id in 0..STORE_CAPACITY_ITEMS {
        let id_u32 = u32::try_from(id).expect("capacity fits u32");
        store.insert(id_u32, "item").expect("within capacity");
    }
    let over_id = u32::try_from(STORE_CAPACITY_ITEMS).expect("capacity fits u32");
    assert_eq!(
        store.insert(over_id, "overflow"),
        Err(StoreError::StoreFull {
            capacity_items: STORE_CAPACITY_ITEMS
        })
    );
    assert_eq!(store.len_items(), STORE_CAPACITY_ITEMS);
}

#[test]
fn remove_missing_id_is_not_found_and_store_unchanged() {
    let mut store = ItemStore::new();
    store.insert(1, "kept").expect("valid insert");
    let before = store.list();
    assert_eq!(store.remove(99), Err(StoreError::NotFound { id: 99 }));
    assert_eq!(store.list(), before);
}
