//! Headless SSR tests for the Leptos surface: the app component
//! tree is rendered to an HTML string by the documented SSR route
//! (`RenderHtml::to_html`, via `render_page`) and the rendered
//! output is asserted on — no browser, no server, no port.

use leptos_web_app_core::ItemStore;
use leptos_web_app_surface::render_page;

#[test]
fn renders_seeded_items_as_a_page() {
    let mut store = ItemStore::new();
    store.create("alpha").expect("create alpha");
    store.create("beta").expect("create beta");
    let html = render_page(&store);
    assert!(html.contains("<h1>Items</h1>"), "heading missing: {html}");
    assert!(html.contains("2 item(s)"), "count line missing: {html}");
    assert!(html.contains("alpha"), "first item missing: {html}");
    assert!(html.contains("beta"), "second item missing: {html}");
    assert!(html.contains("data-id=\"1\""), "first id missing: {html}");
    assert!(html.contains("data-id=\"2\""), "second id missing: {html}");
}

#[test]
fn renders_the_empty_store() {
    let store = ItemStore::new();
    let html = render_page(&store);
    assert!(html.contains("0 item(s)"), "empty count missing: {html}");
    assert!(html.contains("<ul>"), "list element missing: {html}");
}

#[test]
fn item_names_are_html_escaped_in_the_rendered_output() {
    let mut store = ItemStore::new();
    store
        .create("<script>alert(1)</script>")
        .expect("create hostile name");
    let html = render_page(&store);
    assert!(
        !html.contains("<script>alert(1)</script>"),
        "raw markup must not reach the page: {html}"
    );
    assert!(
        html.contains("&lt;script&gt;"),
        "escaped form expected: {html}"
    );
}
