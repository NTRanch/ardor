//! GPUI desktop surface for the gpui dual-app template.
//!
//! One of the two surface crates (the ratatui TUI surface is the
//! other). Owns the [`GpuiApp`] root view — a GPUI entity holding
//! the framework-free core store, rendered as an element tree
//! (title, item rows, draft row, status row, add/remove controls)
//! — and nothing else: all domain rules live in
//! `gpui-dual-app-core`.
//!
//! The factored operations (`set_draft`, `add_draft`,
//! `remove_by_id`, `status_text`) are the SAME operations, with
//! the same contracts and the same seeded starting state, as the
//! TUI surface's: the parity battery in `tests/parity.rs` drives
//! both surfaces through one scripted sequence with identical
//! assertions, and a surface missing an operation fails the
//! template gate by name. Widget event handlers call these
//! methods; they contain no validation logic of their own.
//!
//! Census of record: GPUI 0.3.0, licence Apache-2.0, consumed as
//! a git pin at the v0.3.0 release commit of zed-industries/gpui
//! (see this crate's Cargo.toml for the census citation).
#![forbid(unsafe_code)]

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, Window, div, rgb,
};
use gpui_dual_app_core::{Item, ItemStore, StoreError};

/// The GPUI app: core store plus view-local state.
///
/// GPUI entities own their state (the framework stores nothing
/// for you between renders): everything that must persist lives
/// here or in the core store — the draft text being edited and
/// the last validation error to show in the status row.
pub struct GpuiApp {
    store: ItemStore,
    next_id: u32,
    draft: String,
    last_error: Option<String>,
}

impl GpuiApp {
    /// A new app seeded with two items so the first frame shows
    /// the list shape, not an empty screen. The seed is part of
    /// the parity contract: the TUI surface seeds identically.
    #[must_use]
    pub fn new() -> Self {
        let mut store = ItemStore::new();
        let first = store.insert(1, "alpha");
        assert!(first.is_ok(), "seed insert is valid by construction");
        let second = store.insert(2, "beta");
        assert!(second.is_ok(), "seed insert is valid by construction");
        Self {
            store,
            next_id: 3,
            draft: String::new(),
            last_error: None,
        }
    }

    /// The core store (read-only: mutations go through the
    /// validated operations).
    #[must_use]
    pub fn store(&self) -> &ItemStore {
        &self.store
    }

    /// The current draft text (the add interaction's input).
    #[must_use]
    pub fn draft(&self) -> &str {
        &self.draft
    }

    /// Replace the draft text, as the view's input handling does
    /// when the user edits the pending item name.
    pub fn set_draft(&mut self, draft: &str) {
        self.draft = draft.to_owned();
    }

    /// The last validation error to show, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// The validated add interaction: insert the draft as a new
    /// item under the next id.
    ///
    /// On success the draft is cleared and any shown error is
    /// cleared. On failure the store is unchanged (the core's
    /// contract), the draft is kept for correction, and the typed
    /// error is recorded in [`Self::last_error`] for the status
    /// row to show; the same error is returned for programmatic
    /// callers.
    pub fn add_draft(&mut self) -> Result<(), StoreError> {
        let name = self.draft.clone();
        match self.store.insert(self.next_id, &name) {
            Ok(_item) => {
                self.next_id += 1;
                self.draft.clear();
                self.last_error = None;
                Ok(())
            }
            Err(error) => {
                self.last_error = Some(error.to_string());
                Err(error)
            }
        }
    }

    /// The remove interaction: remove the item under `id`.
    ///
    /// On success any shown error is cleared and the removed item
    /// is returned. On failure the store is unchanged and the
    /// typed error is recorded in [`Self::last_error`], as in
    /// [`Self::add_draft`].
    pub fn remove_by_id(&mut self, id: u32) -> Result<Item, StoreError> {
        match self.store.remove(id) {
            Ok(item) => {
                self.last_error = None;
                Ok(item)
            }
            Err(error) => {
                self.last_error = Some(error.to_string());
                Err(error)
            }
        }
    }

    /// The status-row text for the current state: the item count,
    /// the pending draft, and the last error if any. The format
    /// is part of the parity contract (identical on both
    /// surfaces).
    #[must_use]
    pub fn status_text(&self) -> String {
        match &self.last_error {
            Some(error) => format!("error: {error}"),
            None => format!("{} item(s) — draft: {}", self.store.len_items(), self.draft),
        }
    }
}

impl Default for GpuiApp {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for GpuiApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<String> = self
            .store
            .list()
            .iter()
            .map(|item| format!("#{} {}", item.id(), item.name()))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .size_full()
            .bg(rgb(0x202020))
            .text_color(rgb(0xf0f0f0))
            .child(div().text_xl().child("gpui dual app (desktop)"))
            .children(rows)
            .child(div().child(format!("draft: {}", self.draft)))
            .child(div().child(self.status_text()))
            .child(
                div()
                    .id("add-draft")
                    .cursor_pointer()
                    .child("[ add draft ]")
                    .on_click(cx.listener(|app, _event, _window, cx| {
                        let _result = app.add_draft();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("remove-first")
                    .cursor_pointer()
                    .child("[ remove first ]")
                    .on_click(cx.listener(|app, _event, _window, cx| {
                        if let Some(first) = app.store().list().first() {
                            let _result = app.remove_by_id(first.id());
                            cx.notify();
                        }
                    })),
            )
    }
}
