//! Headless tests for the exported UniFFI surface: the exported
//! object API is exercised in-process exactly as the generated
//! foreign binding will call it (constructor → methods), and every
//! core rejection class is asserted at the boundary.

use uniffi_bindings_surface::{
    ItemRecord, ItemStoreHandle, SurfaceError, demo_handle, store_capacity_items,
};

#[test]
fn exported_object_round_trips_an_item() {
    let handle = ItemStoreHandle::new();
    let added = handle
        .add_item(7, "anvil".to_owned(), 3)
        .expect("valid insert crosses the boundary");
    assert_eq!(
        added,
        ItemRecord {
            id: 7,
            name: "anvil".to_owned(),
            quantity: 3,
        }
    );
    assert_eq!(handle.get_item(7).expect("present"), added);
    assert_eq!(handle.item_count(), 1);
    assert_eq!(handle.list_items(), vec![added]);
}

#[test]
fn demo_handle_is_seeded() {
    let handle = demo_handle();
    assert_eq!(handle.item_count(), 2);
    let items = handle.list_items();
    let names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, vec!["anvil", "bellows"]);
}

#[test]
fn exported_capacity_matches_the_core_constant() {
    assert_eq!(
        store_capacity_items() as usize,
        uniffi_bindings_core::STORE_CAPACITY_ITEMS
    );
}

#[test]
fn missing_id_surfaces_as_the_mirrored_error() {
    let handle = ItemStoreHandle::new();
    assert_eq!(
        handle.get_item(42),
        Err(SurfaceError::NotFound { id: 42 })
    );
}

#[test]
fn invalid_name_surfaces_and_changes_nothing() {
    let handle = ItemStoreHandle::new();
    let result = handle.add_item(1, String::new(), 1);
    assert!(matches!(result, Err(SurfaceError::InvalidName { .. })));
    assert_eq!(handle.item_count(), 0, "rejected insert changed nothing");
}

#[test]
fn duplicate_id_surfaces_and_original_kept() {
    let handle = ItemStoreHandle::new();
    handle
        .add_item(4, "first".to_owned(), 1)
        .expect("valid insert");
    assert_eq!(
        handle.add_item(4, "second".to_owned(), 2),
        Err(SurfaceError::DuplicateId { id: 4 })
    );
    assert_eq!(handle.get_item(4).expect("present").name, "first");
}
