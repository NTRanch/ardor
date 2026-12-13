//! Adversarial tests: hostile and boundary inputs to the core store.

use rocket_web_service_core::{BODY_BYTES_MAX, ITEMS_MAX, ItemStore, NAME_CHARS_MAX, StoreError};

#[test]
fn empty_and_whitespace_names_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(store.insert("", "x"), Err(StoreError::EmptyName));
    assert_eq!(store.insert("   ", "x"), Err(StoreError::EmptyName));
    assert_eq!(store.count(), 0);
}

#[test]
fn control_characters_in_name_are_rejected() {
    let mut store = ItemStore::new();
    assert_eq!(
        store.insert("bad\u{0007}name", "x"),
        Err(StoreError::ControlCharInName)
    );
    assert_eq!(
        store.insert("bad\nname", "x"),
        Err(StoreError::ControlCharInName)
    );
}

#[test]
fn name_at_limit_passes_and_over_limit_fails() {
    let mut store = ItemStore::new();
    let at_limit = "n".repeat(NAME_CHARS_MAX);
    assert!(store.insert(&at_limit, "x").is_ok());
    let over_limit = "n".repeat(NAME_CHARS_MAX + 1);
    assert_eq!(
        store.insert(&over_limit, "x"),
        Err(StoreError::NameTooLong {
            chars: NAME_CHARS_MAX + 1
        })
    );
}

#[test]
fn body_over_limit_fails() {
    let mut store = ItemStore::new();
    let body = "b".repeat(BODY_BYTES_MAX + 1);
    assert_eq!(
        store.insert("alpha", &body),
        Err(StoreError::BodyTooLong {
            bytes: BODY_BYTES_MAX + 1
        })
    );
}

#[test]
fn store_full_is_a_typed_error() {
    let mut store = ItemStore::new();
    for index in 0..ITEMS_MAX {
        store
            .insert(&format!("item-{index}"), "x")
            .expect("fill insert");
    }
    assert_eq!(store.insert("one-too-many", "x"), Err(StoreError::StoreFull));
    assert_eq!(store.count(), ITEMS_MAX);
}

#[test]
fn missing_id_is_not_found() {
    let store = ItemStore::new();
    assert_eq!(store.get(999), Err(StoreError::NotFound { id: 999 }));
}
