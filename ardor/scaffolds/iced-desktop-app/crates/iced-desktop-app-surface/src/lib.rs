//! Iced surface for the desktop-app template.
//!
//! The only crate that depends on `iced`. It owns the application
//! state ([`DesktopApp`], wrapping the framework-free core store),
//! the [`Message`] enum, and the `new` / `update` / `view` triplet
//! of the documented Elm-style app shape (docs.rs `iced` 0.14.0,
//! crate root "The Pocket Guide"), wired in `main.rs` through the
//! `iced::application` builder. Domain rules stay in the core
//! crate: a rejected core operation is recorded here as app state
//! (`last_error`) and shown by `view` — never a panic, never a
//! swallowed error.
#![forbid(unsafe_code)]

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Element, Fill};
use iced_desktop_app_core::ItemStore;

/// One interaction with the application.
///
/// Every variant is produced by a widget in [`DesktopApp::view`]
/// (or by a test driving the app headlessly) and consumed by
/// [`DesktopApp::update`]. Derives `Debug + Clone`, as the runtime
/// requires of message types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The draft item name being typed changed.
    DraftChanged(String),
    /// The user asked to add the current draft as a new item
    /// (the Add button, or Enter in the text input).
    AddRequested,
    /// The user asked to remove the item with this id.
    RemoveRequested(u32),
}

/// The application state: the core store plus the surface's own
/// editing state (the draft text, the next id to hand out, and the
/// last core rejection to show).
#[derive(Debug)]
pub struct DesktopApp {
    store: ItemStore,
    next_id: u32,
    draft: String,
    last_error: Option<String>,
}

impl DesktopApp {
    /// Boot the application with an empty store (the `new` function
    /// of the documented builder shape).
    #[must_use]
    pub fn new() -> Self {
        Self {
            store: ItemStore::new(),
            next_id: 1,
            draft: String::new(),
            last_error: None,
        }
    }

    /// Boot the application with a small demo store (used by the
    /// binary entry point so a first run shows a populated list).
    #[must_use]
    pub fn demo() -> Self {
        let mut app = Self::new();
        app.update(Message::DraftChanged("anvil".to_owned()));
        app.update(Message::AddRequested);
        app.update(Message::DraftChanged("lantern".to_owned()));
        app.update(Message::AddRequested);
        app
    }

    /// Number of items currently in the store.
    #[must_use]
    pub fn item_count(&self) -> usize {
        self.store.len_items()
    }

    /// The item names currently in the store, in ascending id order.
    #[must_use]
    pub fn item_names(&self) -> Vec<String> {
        self.store
            .list()
            .iter()
            .map(|item| item.name().to_owned())
            .collect()
    }

    /// The current draft text.
    #[must_use]
    pub fn draft(&self) -> &str {
        &self.draft
    }

    /// The last core rejection, as display text, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Change the state in response to a message.
    ///
    /// A validated add consumes the draft and clears the error; a
    /// rejected add leaves the store unchanged, keeps the draft for
    /// correction, and records the rejection in `last_error`.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::DraftChanged(draft) => {
                self.draft = draft;
            }
            Message::AddRequested => {
                let draft = std::mem::take(&mut self.draft);
                match self.store.insert(self.next_id, &draft) {
                    Ok(_item) => {
                        self.next_id = match self.next_id.checked_add(1) {
                            Some(next) => next,
                            None => {
                                self.last_error =
                                    Some("item id space exhausted".to_owned());
                                return;
                            }
                        };
                        self.last_error = None;
                    }
                    Err(error) => {
                        self.draft = draft;
                        self.last_error = Some(error.to_string());
                    }
                }
            }
            Message::RemoveRequested(id) => match self.store.remove(id) {
                Ok(_item) => {
                    self.last_error = None;
                }
                Err(error) => {
                    self.last_error = Some(error.to_string());
                }
            },
        }
    }

    /// Display the current state as a widget tree.
    ///
    /// Pure over `&self`: the tree is rebuilt on every call and no
    /// `Element` is ever stored in the state.
    pub fn view(&self) -> Element<'_, Message> {
        let heading = text("Iced desktop app — item store").size(24);
        let status = text(format!("{} item(s)", self.store.len_items()));
        let draft_row = row![
            text_input("New item name", &self.draft)
                .on_input(Message::DraftChanged)
                .on_submit(Message::AddRequested),
            button("Add item").on_press(Message::AddRequested),
        ]
        .spacing(10);

        let mut items = column![].spacing(6);
        for item in self.store.list() {
            items = items.push(
                row![
                    text(format!("#{} {}", item.id(), item.name())),
                    button("Remove").on_press(Message::RemoveRequested(item.id())),
                ]
                .spacing(10),
            );
        }

        let mut content = column![heading, status, draft_row].spacing(12);
        if let Some(error) = &self.last_error {
            content = content.push(text(format!("Error: {error}")));
        }
        content = content.push(scrollable(items));

        container(content)
            .padding(20)
            .center_x(Fill)
            .center_y(Fill)
            .into()
    }
}

impl Default for DesktopApp {
    fn default() -> Self {
        Self::new()
    }
}
