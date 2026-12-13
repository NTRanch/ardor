//! Headless surface tests: the app is rendered through Yew's
//! documented ServerRenderer SSR route and the rendered HTML string
//! is asserted on. No browser, no server, no port.

use yew_web_app_surface::render_app;

#[tokio::test]
async fn ssr_renders_the_page_shell() {
    let html = render_app().await;
    assert!(html.contains("<main>"), "rendered: {html}");
    assert!(html.contains("Yew Web App"), "rendered: {html}");
    assert!(html.contains("3 item(s), 1 done"), "rendered: {html}");
}

#[tokio::test]
async fn ssr_renders_every_sample_item() {
    let html = render_app().await;
    for title in [
        "Write the docs digest",
        "Render the first page",
        "Ship the template set",
    ] {
        assert!(html.contains(title), "missing {title:?} in rendered: {html}");
    }
    assert!(html.contains("class=\"done\""), "rendered: {html}");
    assert!(html.contains("class=\"open\""), "rendered: {html}");
}
