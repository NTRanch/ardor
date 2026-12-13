//! Adversarial tests for the core store: every rejection path, the
//! capacity bound, and the invariant that a rejected operation
//! leaves the store — including the id counter — unchanged.

use tauri_desktop_app_core::{ITEMS_MAX, ItemStore, NAME_LEN_MAX, StoreError};

#[test]
fn empty_and_whitespace_names_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(store.create(""), Err(StoreError::EmptyName));
    assert_eq!(store.create("   \t\n "), Err(StoreError::EmptyName));
    assert!(store.is_empty());
}

#[test]
fn overlong_name_is_rejected_at_the_exact_bound() {
    let mut store = ItemStore::new();
    let at_bound = "x".repeat(NAME_LEN_MAX);
    assert!(store.create(&at_bound).is_ok(), "name at the bound must pass");
    let over_bound = "x".repeat(NAME_LEN_MAX + 1);
    assert_eq!(
        store.create(&over_bound),
        Err(StoreError::NameTooLong { len_bytes: NAME_LEN_MAX + 1 })
    );
    assert_eq!(store.len(), 1, "the rejected create must not add an item");
}

#[test]
fn full_store_rejects_and_rejected_create_keeps_the_id_counter() {
    let mut store = ItemStore::new();
    for n in 0..ITEMS_MAX {
        store.create(&format!("item-{n}")).expect("fill store");
    }
    assert_eq!(store.len(), ITEMS_MAX);
    assert_eq!(store.create("one too many"), Err(StoreError::Full));
    // Free one slot; the next id must be ITEMS_MAX + 1, proving the
    // rejected create above did not consume an id.
    store.remove(1).expect("remove first");
    let item = store.create("after full").expect("create after full");
    assert_eq!(item.id, (ITEMS_MAX + 1) as u64);
}

#[test]
fn remove_of_unknown_id_is_not_found_and_changes_nothing() {
    let mut store = ItemStore::new();
    store.create("alpha").expect("create alpha");
    assert_eq!(store.remove(42), Err(StoreError::NotFound { id: 42 }));
    assert_eq!(store.len(), 1);
    assert_eq!(store.remove(0), Err(StoreError::NotFound { id: 0 }));
}
