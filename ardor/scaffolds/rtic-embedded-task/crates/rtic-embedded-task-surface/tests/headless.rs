//! Headless tests for the surface's task logic: the exact
//! produce/consume functions the RTIC tasks call, driven on the
//! host over the core store. The app module itself is exercised by
//! the book's documented QEMU route (see the scaffold README).

use rtic_embedded_task_core::{ItemStore, StoreError};
use rtic_embedded_task_surface::{consume_oldest, pending_count, produce_reading};

#[test]
fn produce_then_consume_round_trip() {
    let mut store = ItemStore::new();
    let id = produce_reading(&mut store, "temp", 21).expect("produce");
    assert_eq!(pending_count(&store), 1);
    let item = consume_oldest(&mut store).expect("one item waiting");
    assert_eq!(item.id(), id);
    assert_eq!(item.label(), "temp");
    assert_eq!(item.value(), 21);
    assert_eq!(pending_count(&store), 0);
}

#[test]
fn consume_on_an_empty_store_is_none_not_a_panic() {
    let mut store = ItemStore::new();
    assert_eq!(consume_oldest(&mut store), None);
}

#[test]
fn producer_surfaces_core_rejections_as_typed_errors() {
    let mut store = ItemStore::new();
    assert_eq!(
        produce_reading(&mut store, "   ", 1),
        Err(StoreError::EmptyLabel)
    );
    assert_eq!(pending_count(&store), 0);
}

#[test]
fn producer_consumer_drain_is_oldest_first() {
    let mut store = ItemStore::new();
    produce_reading(&mut store, "first", 1).expect("produce 1");
    produce_reading(&mut store, "second", 2).expect("produce 2");
    assert_eq!(consume_oldest(&mut store).expect("first").label(), "first");
    assert_eq!(consume_oldest(&mut store).expect("second").label(), "second");
    assert_eq!(consume_oldest(&mut store), None);
}
