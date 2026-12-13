# leptos-web-app — Leptos web app scaffold (ardor)

The executable scaffold for the estate's Leptos template set: a minimal,
idiomatic Leptos web app in the core/surface shape, workflow-neutral (the
same set serves the SFW and NSFW workflows; no workflow content is
authored here).

## Census citation

- Framework: **Leptos 0.8.23** — census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 9
  (crates.io API: `"max_stable_version": "0.8.23"`).
- Licence (quoted from the census row): `"MIT"` (the 0.8.23 version
  object's `"license"` field).
- Feature set: `leptos` with `features = ["ssr"]` only — the documented
  SSR mode (docs.rs/leptos 0.8.23, "Feature Flags": exactly one of
  `csr` / `hydrate` / `ssr` per build target). No companion crates are
  needed for the SSR template; `leptos_meta` 0.8.7 and
  `leptos_router` 0.8.17 (crates.io API, fetched 2026-12-12 by the
  census method) are the companions of record when a set grows head
  management or routing.
- Companion artefacts: skill `local-leptos`
  (`~/workspace/custom-skills/local-leptos/`), wannier cell
  `cells/rust/templates/leptos/web-app`, boudoir link-record
  `fw-leptos` (`catalogue/templates/fw-leptos.json`).

## Shape

```
Cargo.toml                                  # workspace, resolver = "2"
Cargo.lock                                  # proven lockfile, committed
rust-toolchain.toml                         # estate pin nightly-2026-09-25
.gitignore                                  # /target
crates/leptos-web-app-core/                 # framework-FREE core crate
  src/lib.rs                                # validated bounded item store + unit tests
  tests/adversarial.rs                      # rejection / capacity / id-counter adversarial tests
crates/leptos-web-app-surface/              # Leptos-OWNED surface crate (only framework dependent)
  src/lib.rs                                # App + ItemRow components, render_page (SSR to_html)
  src/main.rs                               # wiring only: demo store -> render_page -> print
  tests/ssr.rs                              # headless SSR render tests (documented to_html route)
```

Core crate: no framework dependency (mechanical gate: grep its
`Cargo.toml` `[dependencies]` section for `leptos` — zero hits).
Surface crate pins `leptos = "=0.8.23"` (features `ssr`). Edition 2024,
`license = "Apache-2.0"` in every package.

The page: `<App>` renders a heading, the item count, and one
`<ItemRow>` per core item (`data-id` + name; interpolated names are
HTML-escaped by the renderer — asserted by a test).

## Build gate

On primo, under the heavy broker (cargo/test class, declared peak
12 GiB), verdicts from in-log output:

```sh
cargo build --locked -p leptos-web-app-surface -p leptos-web-app-core
cargo test  --locked -p leptos-web-app-surface -p leptos-web-app-core
```

Headless: build + test only; the surface tests render the component
tree to an HTML string in-process via `RenderHtml::to_html`. No
browser is driven, no server is left running, no port is exposed
beyond the test process.

## How to instantiate

Copy this directory to the new app's home (or render the wannier
cell), rename the crates keeping the `-core` / `-surface` split,
state the domain in the core first (with tests), then build the
component tree in the surface. Procedure of record: the
`local-leptos` skill, "Checked procedures".
