//! Headless SSR tests for the surface: the real component tree is
//! rendered through the documented dioxus-ssr route and the HTML
//! string is asserted on. No browser, no server, no port.

use dioxus_web_app_core::ItemStore;
use dioxus_web_app_surface::render_page;

#[test]
fn renders_seeded_items_in_store_order() {
    let mut store = ItemStore::new();
    store.create("alpha").expect("create alpha");
    store.create("beta").expect("create beta");
    let html = render_page(&store);
    assert!(html.contains("<h1>Items</h1>"), "page heading missing: {html}");
    assert!(html.contains("1: alpha"), "first item missing: {html}");
    assert!(html.contains("2: beta"), "second item missing: {html}");
    let alpha_at = html.find("alpha").expect("alpha present");
    let beta_at = html.find("beta").expect("beta present");
    assert!(alpha_at < beta_at, "items must render in store order: {html}");
}

#[test]
fn empty_store_renders_the_empty_state() {
    let store = ItemStore::new();
    let html = render_page(&store);
    assert!(html.contains("No items yet."), "empty state missing: {html}");
    assert!(!html.contains("<li>"), "no rows may render: {html}");
}

#[test]
fn rejected_names_never_reach_the_page() {
    let mut store = ItemStore::new();
    store.create("alpha").expect("create alpha");
    assert!(store.create("").is_err(), "empty name must be rejected");
    assert!(store.create(&"x".repeat(65)).is_err(), "overlong name must be rejected");
    let html = render_page(&store);
    assert!(html.contains("1: alpha"), "kept item missing: {html}");
    assert!(!html.contains("<li>2:"), "rejected creates must not render: {html}");
}

#[test]
fn rendering_is_deterministic_for_the_same_store() {
    let mut store = ItemStore::new();
    store.create("alpha").expect("create alpha");
    assert_eq!(render_page(&store), render_page(&store));
}
