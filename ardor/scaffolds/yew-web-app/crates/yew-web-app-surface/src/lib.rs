//! Yew surface for the web-app template.
//!
//! The only crate in the workspace that depends on Yew. It renders the
//! framework-free core store (`yew-web-app-core`) as a page through a
//! function component, and exposes the documented server-side
//! rendering route (`ServerRenderer`, feature `ssr`) so the app can be
//! rendered and asserted on headlessly in tests.
//!
//! Version of record: `yew = "=0.23.0"` — CENSUS.md row 11
//! (`~/workspace/rust-framework-templates-20261212/CENSUS.md`):
//! crates.io API `"max_stable_version": "0.23.0"`,
//! `"license": "MIT OR Apache-2.0"`.
#![forbid(unsafe_code)]

use yew::prelude::*;
use yew::ServerRenderer;
use yew_web_app_core::ItemStore;

/// The root function component: renders the core store's sample items
/// as one page. Function components are the documented shape for
/// server-side rendering; no Web APIs are touched in the render path.
#[component]
pub fn App() -> Html {
    let store = ItemStore::sample();
    let done_count = store.items().iter().filter(|item| item.done).count();
    html! {
        <main>
            <h1>{ "Yew Web App" }</h1>
            <p class="summary">
                { format!("{} item(s), {} done", store.len(), done_count) }
            </p>
            <ul>
                { for store.items().iter().map(|item| html! {
                    <li key={item.id} class={if item.done { "done" } else { "open" }}>
                        { &item.title }
                    </li>
                }) }
            </ul>
        </main>
    }
}

/// Render the app to an HTML string through Yew's documented
/// server-side rendering route. Runs on any target with the `ssr`
/// feature enabled; no browser is involved.
pub async fn render_app() -> String {
    ServerRenderer::<App>::new().render().await
}
