//! Dioxus surface for the web-app template.
//!
//! This crate is the only one that depends on the framework. It
//! renders the framework-free core store (`dioxus_web_app_core`) as
//! a Dioxus page: the root component takes an owned snapshot of the
//! store's items as props and declares the page with `rsx!`.
//!
//! Rendering follows Dioxus's documented headless route
//! (docs.rs/dioxus-ssr at 0.7.10): build a `VirtualDom` over the
//! component, `rebuild_in_place()`, then `dioxus_ssr::render`. The
//! VirtualDom is not `Send`, so rendering happens synchronously on
//! the calling thread and only the rendered `String` crosses thread
//! boundaries. Rendering from an owned snapshot — never from the
//! live store — keeps the output deterministic, which the SSR
//! hydration contract requires.

#![forbid(unsafe_code)]

use dioxus::prelude::*;
use dioxus_web_app_core::{Item, ItemStore};

/// Root component: the item-list page.
///
/// Props are the owned snapshot of the store's items, in store
/// order. An empty snapshot renders the empty state.
#[component]
pub fn App(items: Vec<Item>) -> Element {
    rsx! {
        main {
            h1 { "Items" }
            if items.is_empty() {
                p { "No items yet." }
            } else {
                ul {
                    for item in items {
                        ItemRow { key: "{item.id}", item: item.clone() }
                    }
                }
            }
        }
    }
}

/// One item row in the list.
#[component]
fn ItemRow(item: Item) -> Element {
    rsx! {
        li { "{item.id}: {item.name}" }
    }
}

/// Render the page for `store`'s current contents to an HTML string
/// via the documented SSR route.
///
/// Takes an owned snapshot of the store's items first, so the render
/// is a pure function of that snapshot.
pub fn render_page(store: &ItemStore) -> String {
    let snapshot: Vec<Item> = store.list().to_vec();
    let mut vdom = VirtualDom::new_with_props(App, AppProps { items: snapshot });
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}
