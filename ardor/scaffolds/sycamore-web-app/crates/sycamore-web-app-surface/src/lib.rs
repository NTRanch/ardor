//! Sycamore surface for the web-app template.
//!
//! The only crate in the workspace that depends on Sycamore. It owns
//! the component tree: [`App`] renders the framework-free core
//! store's items as a page. The core crate owns the domain rules;
//! this crate owns presentation only.
//!
//! Headless route (documented in the Sycamore docs, sycamore-web
//! "Server Side Rendering"): on a non-wasm target the web backend
//! runs in SSR mode, so [`render_items_page`] renders the app to an
//! HTML string with `sycamore::render_to_string` — the route the
//! tests exercise. No browser, no server.
#![forbid(unsafe_code)]

use sycamore::prelude::*;
use sycamore_web_app_core::{Item, ItemStore};

/// The page heading the template renders.
pub const PAGE_HEADING: &str = "Items";

/// One item row: a sub-tree function returning a [`View`] (the
/// static-list mapping of the Sycamore Book, "Rendering Lists").
fn item_row(item: &Item) -> View {
    let name = item.name().to_owned();
    view! {
        li {
            (name)
        }
    }
}

/// The item list section for `items`, in the store's ascending-id
/// order. An empty store renders the bounded empty-state line.
fn item_list(items: &[Item]) -> View {
    if items.is_empty() {
        return view! {
            p(class="empty") { "No items yet." }
        };
    }
    let rows: Vec<View> = items.iter().map(item_row).collect();
    view! {
        ul(class="items") {
            (rows)
        }
    }
}

/// The root component: the whole page for the store's current state.
///
/// Components run once; the view tree is built from the items the
/// caller seeded into the reactive scope by [`render_items_page`].
#[component]
pub fn App() -> View {
    let items = use_context::<Vec<Item>>();
    let count = items.len();
    let list = item_list(&items);
    view! {
        main {
            h1 { (PAGE_HEADING) }
            p(class="count") { (format!("{count} item(s)")) }
            (list)
        }
    }
}

/// Render the items page for `store` to an HTML string, server-side.
///
/// This is the template's public rendering entry point: it provides
/// the store's items to the component tree as context and renders
/// [`App`] with Sycamore's documented SSR route.
#[must_use]
pub fn render_items_page(store: &ItemStore) -> String {
    let items = store.list();
    sycamore::render_to_string(|| {
        provide_context(items);
        view! { App() }
    })
}

/// A store seeded with the template's demo items, for `main` and
/// for tests that want the standard page.
#[must_use]
pub fn demo_store() -> ItemStore {
    let mut store = ItemStore::new();
    store.insert(1, "anvil").expect("demo item is valid");
    store.insert(2, "bellows").expect("demo item is valid");
    store.insert(3, "crucible").expect("demo item is valid");
    store
}
