//! ratatui TUI surface for the gpui dual-app template.
//!
//! One of the two surface crates (the GPUI desktop surface is the
//! other). Owns the [`TuiApp`] type — an app struct holding the
//! framework-free core store, rendered as a ratatui widget tree
//! (item list + status bar) over a terminal backend — and nothing
//! else: all domain rules live in `gpui-dual-app-core`.
//!
//! The factored operations (`set_draft`, `add_draft`,
//! `remove_by_id`, `status_text`) are the SAME operations, with the
//! same contracts and the same seeded starting state, as the GPUI
//! surface's: the parity battery in `tests/parity.rs` drives both
//! surfaces through one scripted sequence with identical
//! assertions, and a surface missing an operation fails the
//! template gate by name.
//!
//! Census of record: CENSUS.md row 20 — ratatui 0.30.2, licence
//! MIT (crates.io `"max_stable_version": "0.30.2"`).
#![forbid(unsafe_code)]

use gpui_dual_app_core::{Item, ItemStore, StoreError};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::widgets::{Block, List, ListItem, Paragraph};

/// The TUI app: core store plus view-local state.
///
/// ratatui is immediate-mode rendering with intermediate buffers:
/// each frame renders the whole widget tree from current state, so
/// everything that must persist lives here or in the core store —
/// the draft text being edited and the last validation error to
/// show in the status bar.
pub struct TuiApp {
    store: ItemStore,
    next_id: u32,
    draft: String,
    last_error: Option<String>,
}

impl Default for TuiApp {
    fn default() -> Self {
        Self::new()
    }
}

impl TuiApp {
    /// A new app seeded with two items so the first frame shows the
    /// list shape, not an empty screen. The seed is part of the
    /// parity contract: the GPUI surface seeds identically.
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

    /// Replace the draft text, as the event loop's key handling
    /// does when the user edits the pending item name.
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
    /// error is recorded in [`Self::last_error`] for the status bar
    /// to show; the same error is returned for programmatic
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
    /// is returned. On failure the store is unchanged and the typed
    /// error is recorded in [`Self::last_error`], as in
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

    /// The status-bar text for the current state: the item count,
    /// the pending draft, and the last error if any. The format is
    /// part of the parity contract (identical on both surfaces).
    #[must_use]
    pub fn status_text(&self) -> String {
        match &self.last_error {
            Some(error) => format!("error: {error}"),
            None => format!("{} item(s) — draft: {}", self.store.len_items(), self.draft),
        }
    }

    /// Render one frame: the item list in the main area and the
    /// status bar below it.
    ///
    /// This is the whole app shape; `main.rs`'s event loop calls it
    /// through `Terminal::draw`, and the headless tests call it
    /// through a `TestBackend` terminal, so the tested path is the
    /// shipped path.
    pub fn render(&self, frame: &mut Frame) {
        let [main_area, status_area] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(frame.area());
        let items: Vec<ListItem> = self
            .store
            .list()
            .iter()
            .map(|item| ListItem::new(format!("#{} {}", item.id(), item.name())))
            .collect();
        let list = List::new(items).block(Block::bordered().title("gpui dual app (tui)"));
        frame.render_widget(list, main_area);
        frame.render_widget(Paragraph::new(self.status_text()), status_area);
    }
}
