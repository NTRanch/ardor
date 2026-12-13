//! Binary entry point for the Leptos web-app template.
//!
//! Wiring only: build a demo core store, render the page to HTML
//! by the surface's SSR route, and print it. A deployed app would
//! serve this HTML from its server integration (e.g. leptos_axum)
//! and hydrate it in the browser; the template's gate is headless,
//! so no server is started here.

#![forbid(unsafe_code)]

use leptos_web_app_core::ItemStore;
use leptos_web_app_surface::render_page;

fn main() {
    let mut store = ItemStore::new();
    store.create("alpha").expect("demo item alpha");
    store.create("beta").expect("demo item beta");
    println!("{}", render_page(&store));
}
