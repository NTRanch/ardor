# ratatui-tui-app — ratatui TUI app scaffold

An estate-authored starter for a ratatui terminal application, in
the core/surface shape:

- `crates/ratatui-tui-app-core` — framework-free domain core: a
  validated, bounded in-memory item store (`ItemStore`) with typed
  errors (`StoreError`), unit + adversarial tests. Its
  `Cargo.toml` `[dependencies]` section is empty — enforced by the
  template grep gate.
- `crates/ratatui-tui-app-surface` — the only crate that depends
  on ratatui: the `TuiApp` struct holding the core store, rendered
  as a widget tree (item `List` + status-bar `Paragraph`) over a
  terminal backend, plus a `main.rs` event loop on the documented
  `ratatui::run` bootstrap (crossterm events; `q` quits).

**Census citation:** ratatui 0.30.2, licence MIT — CENSUS.md row
20 (`~/workspace/rust-framework-templates-20261212/CENSUS.md`;
crates.io API `"max_stable_version": "0.30.2"`, version object
`"license": "MIT"`). The surface pins `ratatui = "=0.30.2"` and
keeps its default features; the default crossterm backend selects
crossterm 0.29 (companion of record: crossterm 0.29.0, MIT,
crates.io API). Estate code is Apache-2.0 (see `LICENSE`).
Edition 2024 in every crate; toolchain pin
`rust-toolchain.toml` = nightly-2026-09-25.

**Build gate (headless):**

```sh
cargo build --locked
cargo test --locked
```

The surface tests are headless by the framework's documented test
route: they draw the app into a `Terminal` over a `TestBackend`
(in-memory backend) and assert on the resulting buffer contents —
no real terminal is ever opened. On primo the gate runs under the
heavy broker (cargo/test class, declared peak 12 GiB).

**Instantiate:** copy this directory (or render the wannier cell
`cells/rust/templates/ratatui/tui-app`), rename the crates if the
project needs its own names keeping the `-core`/`-surface` split,
state the domain in the core first, then shape the widget tree in
the surface. Companion artefacts: skill `local-ratatui`, boudoir
link-record `fw-ratatui`.
