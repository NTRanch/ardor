//! Relm4 surface for the desktop-app template.
//!
//! The only crate in the workspace that depends on Relm4. It owns
//! the component: [`ItemsApp`] is the model, [`AppMsg`] its
//! message type, and the manual `SimpleComponent` implementation
//! (the Relm4 book's "Your first app" shape) presents the
//! framework-free core store's items in a GTK window with one
//! validated add input. The core crate owns the domain rules;
//! this crate owns presentation only.
//!
//! Headless route (the documented boundary, named exactly): the
//! Relm4 book documents no in-process test harness — components
//! exist only after GTK initialisation inside a running app. So
//! the message logic lives in [`ItemsApp::apply`], a plain method
//! that `SimpleComponent::update` delegates to, and the tests
//! drive `apply` directly on a constructed model: no GTK init, no
//! display, no `RelmApp::run`. Widget construction in `init` /
//! `init_root` and the run loop are compile-gated only.
#![forbid(unsafe_code)]

use relm4::gtk;
use relm4::gtk::glib::clone;
use relm4::gtk::prelude::{BoxExt, ButtonExt, EditableExt, EntryExt, GtkWindowExt};
use relm4::{ComponentParts, ComponentSender, RelmWidgetExt, SimpleComponent};
use relm4_desktop_app_core::{Item, ItemStore};

/// The window title the template presents.
pub const WINDOW_TITLE: &str = "Items — Relm4 desktop app template";

/// The messages the component accepts (its `SimpleComponent::Input`).
#[derive(Debug)]
pub enum AppMsg {
    /// Add an item with the given name (the entry's text); the
    /// model assigns the next id and the core validates the name.
    AddItem(String),
}

/// The component model: the core store plus presentation state.
///
/// The component trait has no error channel (`update` returns
/// `()`), so a rejected core operation is recorded in
/// `last_error` and rendered by `update_view` — never unwrapped.
pub struct ItemsApp {
    store: ItemStore,
    next_id: u32,
    last_error: Option<String>,
}

impl ItemsApp {
    /// A model presenting `store`; the next assigned id follows
    /// the store's highest existing id (1 for an empty store).
    #[must_use]
    pub fn from_store(store: ItemStore) -> Self {
        let next_id = store
            .list()
            .iter()
            .map(Item::id)
            .max()
            .map_or(1, |max| max.saturating_add(1));
        Self {
            store,
            next_id,
            last_error: None,
        }
    }

    /// The store the component presents.
    #[must_use]
    pub fn store(&self) -> &ItemStore {
        &self.store
    }

    /// The last rejected operation's message, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// The one-line summary `update_view` renders: the item count
    /// and names in ascending id order, plus the last error when
    /// one is recorded.
    #[must_use]
    pub fn summary(&self) -> String {
        let items = self.store.list();
        let names: Vec<&str> = items.iter().map(Item::name).collect();
        let base = if names.is_empty() {
            "0 item(s)".to_owned()
        } else {
            format!("{} item(s): {}", items.len(), names.join(", "))
        };
        match &self.last_error {
            Some(error) => format!("{base} — last error: {error}"),
            None => base,
        }
    }

    /// Apply one message to the model.
    ///
    /// This is the component's whole update logic in a plain
    /// method: `SimpleComponent::update` delegates here, and the
    /// headless tests drive here — the two paths are the same code.
    pub fn apply(&mut self, msg: AppMsg) {
        match msg {
            AppMsg::AddItem(name) => match self.store.insert(self.next_id, &name) {
                Ok(_) => {
                    self.next_id = self.next_id.saturating_add(1);
                    self.last_error = None;
                }
                Err(error) => {
                    self.last_error = Some(error.to_string());
                }
            },
        }
    }
}

/// The widgets `update_view` touches: the summary label. (The
/// entry and button are stored only so their signal closures'
/// targets stay named in one place; GTK keeps children alive.)
pub struct ItemsWidgets {
    label: gtk::Label,
    entry: gtk::Entry,
}

impl SimpleComponent for ItemsApp {
    type Init = ItemStore;
    type Input = AppMsg;
    type Output = ();
    type Root = gtk::Window;
    type Widgets = ItemsWidgets;

    fn init_root() -> Self::Root {
        gtk::Window::builder()
            .title(WINDOW_TITLE)
            .default_width(360)
            .default_height(160)
            .build()
    }

    fn init(
        store: Self::Init,
        window: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = ItemsApp::from_store(store);

        let vbox = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(5)
            .build();
        vbox.set_margin_all(5);

        let entry = gtk::Entry::builder()
            .placeholder_text("Item name")
            .build();

        let add_button = gtk::Button::with_label("Add item");

        let label = gtk::Label::new(Some(&model.summary()));
        label.set_margin_all(5);

        window.set_child(Some(&vbox));
        vbox.append(&entry);
        vbox.append(&add_button);
        vbox.append(&label);

        entry.connect_activate(clone!(
            #[strong]
            sender,
            move |entry| {
                sender.input(AppMsg::AddItem(entry.text().to_string()));
            }
        ));

        add_button.connect_clicked(clone!(
            #[strong]
            sender,
            #[strong]
            entry,
            move |_| {
                sender.input(AppMsg::AddItem(entry.text().to_string()));
            }
        ));

        let widgets = ItemsWidgets { label, entry };
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        self.apply(msg);
    }

    fn update_view(&self, widgets: &mut Self::Widgets, _sender: ComponentSender<Self>) {
        widgets.label.set_label(&self.summary());
        if self.last_error.is_none() {
            widgets.entry.set_text("");
        }
    }
}

/// A store seeded with the template's demo items, for `main` and
/// for tests that want the standard starting state.
#[must_use]
pub fn demo_store() -> ItemStore {
    let mut store = ItemStore::new();
    store.insert(1, "anvil").expect("demo item is valid");
    store.insert(2, "bellows").expect("demo item is valid");
    store.insert(3, "crucible").expect("demo item is valid");
    store
}
