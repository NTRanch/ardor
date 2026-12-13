# sycamore-web-app

A Sycamore web app in the estate core/surface shape: a
framework-free core crate (`sycamore-web-app-core` — a validated,
bounded in-memory item store with typed errors) and a Sycamore
surface crate (`sycamore-web-app-surface`, the only sycamore
dependent) that renders the store's items as a page through a
`#[component]` tree.

- **Framework:** Sycamore, crate `sycamore` pinned
  `sycamore = "=0.9.4"`, default features only (`web` +
  `wasm-bindgen-interning`; the web backend selects SSR on non-wasm
  targets, so the headless route needs no optional feature).
  Census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 12 —
  `"max_stable_version": "0.9.4"` (crates.io API), licence `"MIT"`.
- **Estate packages:** edition 2024, `license = "Apache-2.0"`,
  toolchain pin nightly-2026-09-25 (`rust-toolchain.toml`).

## Shape

- `App` (root component) reads the items provided as context and
  renders the heading, the item count, and the item list (static-list
  mapping: iterator → `view!` rows → collected `View`).
- `render_items_page(&store)` is the public entry point: it renders
  `App` with `sycamore::render_to_string` (the documented SSR route).
- The binary seeds a demo store and prints the rendered page.

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface tests render through `render_to_string` on
the native target and assert on the HTML string — no browser is
launched, no server is started, no port is bound. The core crate's
manifest names no framework dependency (grep gate on its
`[dependencies]` section).

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/sycamore/web-app`) to the new app's home,
rename the crates keeping the `-core` / `-surface` split, state the
real domain in the core first, then grow the component tree in the
surface. Skill of record: `local-sycamore`.
