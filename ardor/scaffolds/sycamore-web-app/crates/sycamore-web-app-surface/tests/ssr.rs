//! Headless surface tests: the app is rendered through Sycamore's
//! documented SSR route (`render_to_string` on a native target) and
//! the assertions run on the rendered HTML string. No browser, no
//! server, no port.

use sycamore_web_app_core::ItemStore;
use sycamore_web_app_surface::{PAGE_HEADING, demo_store, render_items_page};

#[test]
fn page_renders_heading_and_count() {
    let html = render_items_page(&demo_store());
    assert!(html.contains(PAGE_HEADING), "heading missing: {html}");
    assert!(html.contains("3 item(s)"), "count missing: {html}");
}

#[test]
fn page_renders_every_item_name_in_id_order() {
    let html = render_items_page(&demo_store());
    let anvil = html.find("anvil").expect("anvil rendered");
    let bellows = html.find("bellows").expect("bellows rendered");
    let crucible = html.find("crucible").expect("crucible rendered");
    assert!(anvil < bellows && bellows < crucible, "order: {html}");
}

#[test]
fn empty_store_renders_the_empty_state() {
    let html = render_items_page(&ItemStore::new());
    assert!(html.contains("No items yet."), "empty state: {html}");
    assert!(html.contains("0 item(s)"), "zero count: {html}");
}

#[test]
fn item_names_are_html_escaped_by_the_renderer() {
    let mut store = ItemStore::new();
    store
        .insert(1, "<script>alert(1)</script>")
        .expect("name is within the core rules");
    let html = render_items_page(&store);
    assert!(
        !html.contains("<script>alert(1)</script>"),
        "raw markup leaked into the page: {html}"
    );
    assert!(html.contains("&lt;script&gt;"), "escaped form: {html}");
}
