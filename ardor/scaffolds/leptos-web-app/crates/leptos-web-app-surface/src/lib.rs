//! Leptos surface for the web-app template.
//!
//! This is the only crate in the workspace that depends on the
//! framework (leptos 0.8.23, pinned `=0.8.23` with the `ssr` feature;
//! census of record:
//! `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 9,
//! licence MIT). It binds the framework-free core store
//! (`leptos-web-app-core`) to a Leptos component tree:
//!
//! - [`App`] — the page component: a heading, the item count, and
//!   the item list rendered by [`ItemRow`].
//! - [`render_page`] — renders [`App`] for a store's current items
//!   to an HTML string by the documented SSR route
//!   (`RenderHtml::to_html` under a fresh reactive [`Owner`]); the
//!   tests exercise exactly this function headlessly — no browser,
//!   no server, no port.

#![forbid(unsafe_code)]

use leptos::prelude::*;
use leptos::tachys::view::RenderHtml;
use leptos_web_app_core::{Item, ItemStore};

/// One row of the item list: the item's id as a `data-id` attribute
/// and its validated name as the row text (interpolated text is
/// HTML-escaped by the view renderer).
#[component]
pub fn ItemRow(item: Item) -> impl IntoView {
    let id = item.id;
    let name = item.name;
    view! { <li data-id=id>{name}</li> }
}

/// The application page component: renders the core store's items
/// as a page — heading, a bounded count line, and the list.
#[component]
pub fn App(items: Vec<Item>) -> impl IntoView {
    let count = items.len();
    view! {
        <main>
            <h1>"Items"</h1>
            <p>{format!("{count} item(s)")}</p>
            <ul>
                {items
                    .into_iter()
                    .map(|item| view! { <ItemRow item=item /> })
                    .collect_view()}
            </ul>
        </main>
    }
}

/// Render the page for `store`'s current items to an HTML string.
///
/// This is the template's documented headless route: server-side
/// rendering via `RenderHtml::to_html` inside a fresh reactive
/// owner, so the same component tree a browser build would hydrate
/// is what the tests assert on.
pub fn render_page(store: &ItemStore) -> String {
    let items: Vec<Item> = store.list().to_vec();
    Owner::new().with(|| view! { <App items=items /> }.to_html())
}
