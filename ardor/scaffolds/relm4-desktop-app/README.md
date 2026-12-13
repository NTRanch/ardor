# relm4-desktop-app

A Relm4 desktop app in the estate core/surface shape: a
framework-free core crate (`relm4-desktop-app-core` — a validated,
bounded in-memory item store with typed errors) and a Relm4
surface crate (`relm4-desktop-app-surface`, the only relm4
dependent) whose component presents the store's items in a GTK
window with one validated add input.

- **Framework:** Relm4, crate `relm4` pinned `relm4 = "=0.11.0"`,
  default features only (`macros` + `gnome_42`; the manual
  component shape needs no optional feature, and `libadwaita`
  stays off until a surface adopts Adwaita widgets). Census of
  record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row
  17 — `"max_stable_version": "0.11.0"` (crates.io API), licence
  `"Apache-2.0 OR MIT"`.
- **Estate packages:** edition 2024, `license = "Apache-2.0"`,
  toolchain pin nightly-2026-09-25 (`rust-toolchain.toml`).
- **System prerequisite:** GTK4 (pkg-config `gtk4`) to build the
  surface; the core builds anywhere.

## Shape

- `ItemsApp` (the model) holds the core store, the next id, and
  the last rejected operation's error; `AppMsg::AddItem(String)`
  is its one input message, sent by the entry's activate signal
  and the add button.
- The component is the Relm4 book's manual `SimpleComponent`
  shape: `init_root` builds the `gtk::Window`, `init` builds the
  widgets and connects signals with cloned senders, `update`
  delegates to `ItemsApp::apply`, `update_view` renders
  `ItemsApp::summary()` into the label.
- The trait has no error channel, so a rejected add is recorded
  in the model and shown in the summary — never unwrapped.
- `main` runs `RelmApp::new("relm4.template.desktop-app")
  .run::<ItemsApp>(demo_store())`.

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface tests drive `ItemsApp::apply` — the exact
method `update` delegates to — on a constructed model and assert
on the store and error state. Relm4 documents no in-process test
harness, and GTK widget construction needs a display, so `init` /
`init_root` / the run loop are compile-gated only; no window is
opened, no server is started, no port is bound. The core crate's
manifest names no framework dependency (grep gate on its
`[dependencies]` section).

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/relm4/desktop-app`) to the new app's home,
rename the crates keeping the `-core` / `-surface` split, state
the real domain in the core first, then grow the component in
the surface. Skill of record: `local-relm4`.
