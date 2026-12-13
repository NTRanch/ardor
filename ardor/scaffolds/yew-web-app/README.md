# yew-web-app — Yew web-app template scaffold

An estate-authored minimal idiomatic Yew starter in the core/surface
shape: `yew-web-app-core` is a framework-free, bounded, validated
in-memory item store with a typed error; `yew-web-app-surface` is the
Yew-owned crate that renders the store as a page through a
`#[component]` function component and Yew's documented
`ServerRenderer` SSR route.

Version of record: framework Yew, crate `yew` **0.23.0**, licence
**MIT OR Apache-2.0** — CENSUS.md row 11
(`~/workspace/rust-framework-templates-20261212/CENSUS.md`), quoted
from the crates.io API (`"max_stable_version": "0.23.0"`). Companion:
tokio 1.54.2 (crates.io API, re-derived 2026-12-12), used only as the
runtime for the async SSR render call. Edition 2024 in every crate;
`license = "Apache-2.0"` in every estate package; toolchain pin
nightly-2026-09-25.

Build gate (on primo, under the heavy broker, declared peak 12 GiB):

```sh
cargo build --locked -p yew-web-app-surface -p yew-web-app-core
cargo test  --locked -p yew-web-app-surface -p yew-web-app-core
```

The surface tests render the app headlessly via `ServerRenderer`
(feature `ssr`) and assert on the rendered HTML — no browser, no
server. To instantiate: render the wannier cell
`cells/rust/templates/yew/web-app`, or copy this directory, rename
the crates, and add a browser entry point (feature `csr`) in the
surface's `main.rs` when the project needs client-side rendering.
