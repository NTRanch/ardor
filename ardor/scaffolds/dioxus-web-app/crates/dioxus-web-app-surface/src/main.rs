//! Binary entry point: seed the core store and print the rendered
//! page to stdout. All rendering behaviour lives in the surface
//! library (`dioxus_web_app_surface`); this file is wiring only.
//!
//! The binary renders through the documented SSR route rather than
//! `dioxus::launch`, so the template runs headlessly anywhere with
//! no platform feature, no browser, and no server. A project that
//! targets a live platform adds exactly one platform feature and
//! launches from its own binary (see the local-dioxus skill,
//! "Checked procedures").

#![forbid(unsafe_code)]

use dioxus_web_app_core::ItemStore;
use dioxus_web_app_surface::render_page;

fn main() {
    let mut store = ItemStore::new();
    store.create("alpha").expect("seed alpha");
    store.create("beta").expect("seed beta");
    println!("{}", render_page(&store));
}
