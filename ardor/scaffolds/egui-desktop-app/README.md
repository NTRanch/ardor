# egui-desktop-app

An egui desktop app in the estate core/surface shape: a
framework-free core crate (`egui-desktop-app-core` — a validated,
bounded in-memory item store) and an egui surface crate
(`egui-desktop-app-surface`, the only egui dependent, pinned
`egui = "=0.38.0"` through the companion pin `eframe = "=0.38.0"`).

- **Census of record:** `~/workspace/rust-framework-templates-20261212/CENSUS.md`
  row 14 — egui 0.38.0 (`"max_stable_version": "0.38.0"`, crates.io
  API), licence `"MIT OR Apache-2.0"`. Companion: eframe 0.38.0
  (crates.io API, MIT OR Apache-2.0).
- **Use-case:** `desktop-app` — a `DesktopApp` implementing
  `eframe::App` (0.38.0's required method is `ui`) presenting the
  core store's items in a `CentralPanel`, with one validated add
  interaction (draft text → core insert → error shown in-panel on
  rejection).
- **Wannier cell:** `cells/rust/templates/egui/desktop-app`
  renders this workspace as a template.
- **Skill of record:** `local-egui`.

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface tests drive the app through egui's
documented headless route — `egui::Context::default()` with
`Context::run_ui(RawInput::default(), …)` (no viewport, no window,
no GPU) — and assert on the returned `FullOutput` and the app/core
state. The core crate's manifest names no framework dependency
(grep gate on its `[dependencies]` section).

## Licence

Estate code Apache-2.0 (see `LICENSE`); egui and eframe are
MIT OR Apache-2.0 (census row 14 + the eframe crates.io record).
