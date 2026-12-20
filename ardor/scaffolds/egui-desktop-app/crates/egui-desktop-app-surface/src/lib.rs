//! egui surface for the desktop-app template.
//!
//! The only crate that depends on egui (through eframe's
//! re-export). Owns the [`DesktopApp`] type — an `eframe::App`
//! implementation presenting the framework-free core store's items
//! in a central panel, with one validated add interaction — and
//! nothing else: all domain rules live in
//! `egui-desktop-app-core`.
//!
//! Census of record: CENSUS.md row 14 — egui 0.38.0, licence
//! MIT OR Apache-2.0 (crates.io `"max_stable_version": "0.38.0"`).
#![forbid(unsafe_code)]

use egui_desktop_app_core::{ItemStore, StoreError};

/// The desktop app: core store plus widget-local state.
///
/// egui stores no state between frames (docs.rs/egui, immediate
/// mode), so everything that must persist lives here or in the
/// core store: the draft text being edited and the last validation
/// error to show.
pub struct DesktopApp {
    store: ItemStore,
    next_id: u32,
    draft: String,
    last_error: Option<String>,
}

impl Default for DesktopApp {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopApp {
    /// A new app seeded with two items so the first frame shows the
    /// list shape, not an empty panel.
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

    /// Replace the draft text, as the text editor does each frame.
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
    /// error is recorded in [`Self::last_error`] for the panel to
    /// show; the same error is returned for programmatic callers.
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

    /// The panel content: heading, the store's items, the draft
    /// editor, the add button, and the last error if any.
    ///
    /// This is the whole app shape; `eframe::App::ui` delegates
    /// here, and the headless tests drive this same method through
    /// `egui::Context::run_ui`, so the tested path is the shipped
    /// path.
    pub fn show_panel(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("egui desktop app");
            ui.label(format!("{} item(s)", self.store.len_items()));
            for item in self.store.list() {
                ui.label(format!("#{} {}", item.id(), item.name()));
            }
            ui.separator();
            ui.label("New item name:");
            ui.text_edit_singleline(&mut self.draft);
            if ui.button("Add item").clicked() {
                // add_draft records the outcome in last_error for
                // the panel; the returned Result is for tests and
                // other programmatic callers, so discarding it here
                // loses nothing.
                let _ = self.add_draft();
            }
            if let Some(error) = &self.last_error {
                ui.label(format!("error: {error}"));
            }
        });
    }
}

impl eframe::App for DesktopApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show_panel(ui);
    }
}
