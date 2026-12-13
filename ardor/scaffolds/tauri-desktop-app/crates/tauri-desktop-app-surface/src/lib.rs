//! Tauri surface for the desktop-app template.
//!
//! This crate is the only one that depends on Tauri. It follows
//! the documented Tauri 2 app shape (the `src-tauri/` layout at
//! this crate's root: `build.rs`, `tauri.conf.json`,
//! `capabilities/`, `frontend/`, `icons/`) and exposes the
//! framework-free core store (`tauri-desktop-app-core`) to the
//! frontend through two commands:
//!
//! - `list_items` — every stored item, in insertion order;
//! - `add_item` — validate a name and store a new item.
//!
//! Commands are thin adapters: lock the managed core store, call
//! one core operation, map the outcome. All domain rules live in
//! the core crate. The app is exercised headlessly in
//! `tests/ipc.rs` through Tauri's documented test route
//! (`tauri::test`, mock runtime) — no window, no display server.

#![forbid(unsafe_code)]

use std::fmt;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri_desktop_app_core::{Item, ItemStore, StoreError};

/// The wire view of a core [`Item`]: the shape commands return
/// over IPC (serialized to JSON for the frontend).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemView {
    /// Store-issued id (monotonic from 1, never reused).
    pub id: u64,
    /// Validated item name.
    pub name: String,
}

impl From<&Item> for ItemView {
    fn from(item: &Item) -> Self {
        ItemView { id: item.id, name: item.name.clone() }
    }
}

impl From<Item> for ItemView {
    fn from(item: Item) -> Self {
        ItemView::from(&item)
    }
}

/// The command error type. Per the documented command error model
/// everything returned from a command — errors included — must
/// implement `serde::Serialize`; this type serializes as its
/// message string, so the frontend's `invoke()` promise rejects
/// with the core error's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError(String);

impl From<StoreError> for CommandError {
    fn from(error: StoreError) -> Self {
        CommandError(error.to_string())
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for CommandError {}

impl Serialize for CommandError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.0)
    }
}

/// The Tauri commands: thin adapters over the managed core store.
///
/// The commands live in their own module, not at the crate root:
/// for a `pub` command, `#[tauri::command]` emits
/// `#[macro_export] macro_rules! __cmd__<name>` plus a
/// `pub use {__cmd__<name>, ..}` re-import in the defining module
/// (tauri-macros 2.8.1, command/wrapper.rs). At the crate root the
/// re-import lands in the same namespace as the exported macro
/// definition and rustc refuses it (error[E0255]: the name
/// `__cmd__add_item` is defined multiple times). Inside a module
/// the export hoists to the crate root and the re-import is legal.
pub mod commands {
    use std::sync::Mutex;

    use tauri::State;
    use tauri_desktop_app_core::ItemStore;

    use super::{CommandError, ItemView};

    /// List every stored item, in insertion order.
    #[tauri::command]
    pub fn list_items(state: State<'_, Mutex<ItemStore>>) -> Vec<ItemView> {
        let store = state.lock().expect("item store lock poisoned");
        store.list().iter().map(ItemView::from).collect()
    }

    /// Validate `name` and store a new item, returning it.
    ///
    /// Fails with the core store's validation message (empty name,
    /// overlong name, full store) as the command error; a rejected
    /// add leaves the store unchanged.
    #[tauri::command]
    pub fn add_item(
        name: String,
        state: State<'_, Mutex<ItemStore>>,
    ) -> Result<ItemView, CommandError> {
        let mut store = state.lock().expect("item store lock poisoned");
        Ok(store.create(&name)?.into())
    }
}

/// Build and run the Tauri application (the documented bootstrap:
/// manage the core store, register the command handler, run with
/// the compile-time context from `tauri.conf.json`).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Mutex::new(ItemStore::new()))
        .invoke_handler(tauri::generate_handler![commands::list_items, commands::add_item])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
