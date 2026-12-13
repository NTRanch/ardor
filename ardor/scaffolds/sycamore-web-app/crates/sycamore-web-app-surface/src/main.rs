//! Binary entry point: seed the core store and render the page to
//! stdout through Sycamore's SSR route. All rendering machinery
//! lives in this surface crate; the core crate stays
//! framework-free. (A browser build would bootstrap with
//! `sycamore::render` instead; the template's gate never starts a
//! server and binds no port.)
#![forbid(unsafe_code)]

use sycamore_web_app_surface::{demo_store, render_items_page};

fn main() {
    let store = demo_store();
    println!("{}", render_items_page(&store));
}
