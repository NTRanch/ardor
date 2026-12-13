//! Adversarial tests for the core store: every rejection leaves
//! the store byte-for-byte unchanged in observable state.

use fyrox_game_scene_core::{ItemStore, StoreError, ITEM_COUNT_MAX, NAME_LEN_MAX};

#[test]
fn empty_and_whitespace_names_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(store.insert(1, ""), Err(StoreError::EmptyName));
    assert_eq!(store.insert(1, "   \t "), Err(StoreError::EmptyName));
    assert!(store.is_empty());
}

#[test]
fn overlong_name_is_rejected_with_its_length() {
    let mut store = ItemStore::new();
    let long = "x".repeat(NAME_LEN_MAX + 1);
    assert_eq!(
        store.insert(1, &long),
        Err(StoreError::NameTooLong {
            len_bytes: NAME_LEN_MAX + 1
        })
    );
    assert!(store.is_empty());
    // Exactly at the bound is accepted.
    let exact = "y".repeat(NAME_LEN_MAX);
    assert!(store.insert(1, &exact).is_ok());
}

#[test]
fn duplicate_id_is_rejected_and_original_kept() {
    let mut store = ItemStore::new();
    store.insert(4, "first").expect("valid insert");
    assert_eq!(
        store.insert(4, "second"),
        Err(StoreError::Duplicate { id: 4 })
    );
    assert_eq!(store.get(4).expect("present").name(), "first");
    assert_eq!(store.len_items(), 1);
}

#[test]
fn full_store_rejects_new_ids_but_not_removal() {
    let mut store = ItemStore::new();
    for id in 0..ITEM_COUNT_MAX as u32 {
        store.insert(id, "item").expect("valid insert");
    }
    assert_eq!(store.insert(999, "overflow"), Err(StoreError::Full));
    assert_eq!(store.len_items(), ITEM_COUNT_MAX);
    assert!(store.remove(0).is_ok());
    assert!(store.insert(999, "fits now").is_ok());
}

#[test]
fn remove_missing_id_is_not_found() {
    let mut store = ItemStore::new();
    assert_eq!(store.remove(9), Err(StoreError::NotFound { id: 9 }));
}
