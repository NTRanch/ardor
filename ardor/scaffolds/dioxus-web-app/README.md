# dioxus-web-app — Dioxus web app scaffold (ardor)

The executable scaffold for the estate's Dioxus template set: a
minimal, idiomatic web app in the core/surface shape,
workflow-neutral (the same set serves the SFW and NSFW workflows; no
workflow content is authored here).

## Census citation

- Framework: **Dioxus 0.7.10** — census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 10
  (crates.io API: `"max_stable_version": "0.7.10"`).
- Licence (quoted from the census row): `"MIT OR Apache-2.0"` (the
  0.7.10 version object's `"license"` field).
- Companion (the dioxus project's own crate, docs.rs crate page at
  0.7.10, fetched 2026-12-12): dioxus-ssr **0.7.10** — the documented
  SSR renderer, used for the headless test route and the binary's
  render-to-stdout shape. No other companion is required: no router,
  no HTTP server, no async runtime (SSR rendering is synchronous).
- Companion artefacts: skill `local-dioxus`
  (`~/workspace/custom-skills/local-dioxus/`), wannier cell
  `cells/rust/templates/dioxus/web-app`, boudoir link-record
  `fw-dioxus` (`catalogue/templates/fw-dioxus.json`).

## Shape

```
Cargo.toml                                  # workspace, resolver = "2"
Cargo.lock                                  # proven lockfile, committed
rust-toolchain.toml                         # estate pin nightly-2026-09-25
crates/dioxus-web-app-core/                 # framework-FREE core crate
  src/lib.rs                                # validated bounded item store + unit tests
  tests/adversarial.rs                      # rejection / capacity / id-counter adversarial tests
crates/dioxus-web-app-surface/              # Dioxus-OWNED surface crate (only framework dependent)
  src/lib.rs                                # App + ItemRow components (rsx!), render_page via dioxus-ssr
  src/main.rs                               # seed store + print rendered page (wiring only)
  tests/render.rs                           # headless SSR render tests
```

Core crate: no framework dependency (mechanical gate: grep its
`Cargo.toml` `[dependencies]` section for `dioxus` — zero hits).
Surface crate pins `dioxus = "=0.7.10"` (features: default +
`third-party-renderer`, no platform feature — the feature graph this
set is chosen against is recorded in the local-dioxus skill's
docs digest §7) and `dioxus-ssr = "=0.7.10"`. Edition 2024,
`license = "Apache-2.0"` in every package.

Page: the root component renders the core store's items as
`<main><h1>Items</h1><ul>…</ul></main>`, or the empty state
`No items yet.` for an empty store. Core data enters the tree as an
owned snapshot via component props, so rendering is deterministic.

## Build gate

On primo, under the heavy broker (cargo/test class, declared peak
12 GiB), verdicts from in-log output:

```sh
cargo build --locked -p dioxus-web-app-surface -p dioxus-web-app-core
cargo test  --locked -p dioxus-web-app-surface -p dioxus-web-app-core
```

Headless: build + test only; the surface tests render the component
tree in-process via dioxus-ssr. No browser is driven, no server is
left running, and no port is exposed beyond the test process.

## How to instantiate

Copy this directory to the new app's home (or render the wannier
cell), rename the crates keeping the `-core` / `-surface` split,
state the domain in the core first (with tests), then bind the page
in the surface. Procedure of record: the `local-dioxus` skill,
"Checked procedures".
