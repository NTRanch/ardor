//! RTIC surface (lib half) for the embedded-task template.
//!
//! The task-logic helpers the `#[rtic::app]` tasks call: producing a
//! reading into the shared core store and consuming the oldest one.
//! They are plain functions over the framework-free core store, so
//! they are host-testable with `cargo test` — the RTIC app module
//! itself lives in `src/main.rs`, target-gated to the embedded
//! target where the RTIC backend exists.
//!
//! Census of record: CENSUS.md row 25 — RTIC 2.4.0, licence
//! MIT OR Apache-2.0 (crates.io `"max_stable_version": "2.4.0"`).

#![no_std]
#![forbid(unsafe_code)]

use rtic_embedded_task_core::{Item, ItemId, ItemStore, StoreError};

/// Produce one reading: validate and add it to the shared store.
///
/// This is the body of the producer task; the task itself only adds
/// the RTIC `.lock()` critical section around the call.
pub fn produce_reading(
    store: &mut ItemStore,
    label: &str,
    value: i32,
) -> Result<ItemId, StoreError> {
    store.add(label, value)
}

/// Consume the oldest reading, if one is waiting.
///
/// This is the body of the consumer task (oldest-first drain).
pub fn consume_oldest(store: &mut ItemStore) -> Option<Item> {
    store.take_oldest()
}

/// How many readings are currently waiting in the store.
pub fn pending_count(store: &ItemStore) -> usize {
    store.len()
}
