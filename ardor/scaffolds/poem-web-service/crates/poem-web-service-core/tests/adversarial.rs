//! Adversarial tests for the core store: hostile inputs must be
//! refused with the typed error, and a refused operation must leave
//! the store exactly as it was.

use poem_web_service_core::{ITEMS_MAX, ItemStore, NAME_BYTES_MAX, NewItem, StoreError};

fn new_item(name: &str, note: &str) -> NewItem {
    NewItem {
        name: name.to_string(),
        note: note.to_string(),
    }
}

#[test]
fn empty_name_is_refused_and_consumes_no_id() {
    let mut store = ItemStore::new();
    let err = store.create(new_item("", "")).expect_err("empty name");
    assert!(matches!(err, StoreError::Validation { field: "name", .. }));
    assert!(store.is_empty());
    let ok = store.create(new_item("alpha", "")).expect("valid create");
    assert_eq!(ok.id, 1, "the refused create must not consume an id");
}

#[test]
fn oversize_name_and_note_are_refused() {
    let mut store = ItemStore::new();
    let long_name = "n".repeat(NAME_BYTES_MAX + 1);
    let err = store
        .create(new_item(&long_name, ""))
        .expect_err("oversize name");
    assert!(matches!(err, StoreError::Validation { field: "name", .. }));
    let long_note = "x".repeat(513);
    let err = store
        .create(new_item("alpha", &long_note))
        .expect_err("oversize note");
    assert!(matches!(err, StoreError::Validation { field: "note", .. }));
    assert!(store.is_empty());
}

#[test]
fn control_characters_in_name_are_refused() {
    let mut store = ItemStore::new();
    let err = store
        .create(new_item("bad\nname", ""))
        .expect_err("control char");
    assert!(matches!(err, StoreError::Validation { field: "name", .. }));
}

#[test]
fn missing_id_is_not_found() {
    let store = ItemStore::new();
    let err = store.get(999).expect_err("missing id");
    assert_eq!(err, StoreError::NotFound { id: 999 });
}

#[test]
fn capacity_bound_holds() {
    let mut store = ItemStore::new();
    for n in 0..ITEMS_MAX {
        store
            .create(new_item(&format!("item-{n}"), ""))
            .expect("create within capacity");
    }
    assert_eq!(store.len(), ITEMS_MAX);
    let err = store
        .create(new_item("one-too-many", ""))
        .expect_err("over capacity");
    assert_eq!(
        err,
        StoreError::AtCapacity {
            capacity: ITEMS_MAX
        }
    );
    assert_eq!(store.len(), ITEMS_MAX);
}
