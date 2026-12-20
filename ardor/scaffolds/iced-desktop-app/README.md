# iced-desktop-app

An Iced desktop app in the estate core/surface shape: a
framework-free core crate (`iced-desktop-app-core` — a validated,
bounded in-memory item store with typed errors) and an Iced
surface crate (`iced-desktop-app-surface`, the only iced
dependent) that owns the application state wrapping the store,
the `Message` enum, and the `new` / `update` / `view` triplet.

- **Framework:** Iced, crate `iced` pinned `iced = "=0.14.0"`,
  default features only (`crisp`, `linux-theme-detection`,
  `thread-pool`, `tiny-skia`, `wayland`, `web-colors`, `wgpu`,
  `x11` — no optional feature gates any API this surface uses).
  Census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 15 —
  `"max_stable_version": "0.14.0"` (crates.io API), licence `"MIT"`.
- **Test companion:** `iced_test = "=0.14.0"` (dev-dependency,
  licence MIT, crates.io API record) — the documented headless
  test route.
- **Estate packages:** edition 2024, `license = "Apache-2.0"`,
  toolchain pin nightly-2026-09-25 (`rust-toolchain.toml`).

## Shape

- `DesktopApp` (surface `lib.rs`) wraps the core `ItemStore` and
  adds the editing state: the draft text, the next id, and the
  last core rejection (`last_error`), which `view` renders.
- `Message` — `DraftChanged(String)`, `AddRequested`,
  `RemoveRequested(u32)` — connects `view` and `update`, per the
  documented Pocket Guide shape (docs.rs `iced` 0.14.0).
- The binary runs the app through the documented builder:
  `iced::application(DesktopApp::demo, DesktopApp::update,
  DesktopApp::view).run()`.

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface tests drive `update` directly with messages
and run the view through the `iced_test` `Simulator` (clicking
widgets, collecting produced messages, finding displayed values)
— no window is opened, no runtime is started, no port is bound.
The core crate's manifest names no framework dependency (grep
gate on its `[dependencies]` section).

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/iced/desktop-app`) to the new app's home,
rename the crates keeping the `-core` / `-surface` split, state
the real domain in the core first, then grow the message set and
the view in the surface. Skill of record: `local-iced`.
