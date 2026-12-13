# tauri-desktop-app — Tauri desktop app scaffold (ardor)

The executable scaffold for the estate's Tauri template set: a
minimal, idiomatic desktop app in the core/surface shape,
workflow-neutral (the same set serves the SFW and NSFW workflows;
no workflow content is authored here).

## Census citation

- Framework: **Tauri 2.13.1** — census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 13
  (crates.io API: `"max_stable_version": "2.13.1"`).
- Licence (quoted from the census row): `"Apache-2.0 OR MIT"` (the
  2.13.1 version object's `"license"` field).
- Companions (crates.io API, same method as the census, fetched
  2026-12-13): tauri-build **2.8.1** (`"license": "Apache-2.0 OR
  MIT"`) — the build-dependency that reads `tauri.conf.json` at
  compile time; serde **1.0.230** and serde_json **1.0.157**
  (`"license": "MIT OR Apache-2.0"`).
- Companion artefacts: skill `local-tauri`
  (`~/workspace/custom-skills/local-tauri/`), wannier cell
  `cells/rust/templates/tauri/desktop-app`, boudoir link-record
  `fw-tauri` (`catalogue/templates/fw-tauri.json`).

## Shape

```
Cargo.toml                                  # workspace, resolver = "2"
Cargo.lock                                  # proven lockfile, committed
rust-toolchain.toml                         # estate pin nightly-2026-09-25
flake.nix + flake.lock                      # dev shell incl. the Linux WebKitGTK stack
crates/tauri-desktop-app-core/              # framework-FREE core crate
  src/lib.rs                                # validated bounded item store + unit tests
  tests/adversarial.rs                      # rejection / capacity / id-counter adversarial tests
crates/tauri-desktop-app-surface/           # Tauri-OWNED surface crate (only framework dependent)
  build.rs                                  # tauri_build::build()
  tauri.conf.json                           # app config (identifier, main window, frontendDist)
  capabilities/default.json                 # main-window capability (core:default only)
  frontend/index.html                       # minimal static frontend (invoke via global Tauri)
  icons/icon.png                            # app icon the config names
  src/lib.rs                                # run() + commands module (list_items / add_item over managed state)
  src/main.rs                               # wiring only: calls run()
  tests/ipc.rs                              # headless IPC tests via tauri::test (mock runtime)
```

Core crate: no framework dependency (mechanical gate: grep its
`Cargo.toml` `[dependencies]` section for `tauri` — zero hits).
Surface crate pins `tauri = "=2.13.1"` (default features only —
the wry runtime; the feature graph this set is chosen against is
recorded in the local-tauri skill's docs digest §7) and
`tauri-build = "=2.8.1"` as its build-dependency. The `test`
feature is enabled only under `[dev-dependencies]`, so the mock
runtime never enters a production build. Edition 2024,
`license = "Apache-2.0"` in every package.

App: the frontend lists the core store's items and adds new ones
through the two commands; domain state is the core store, managed
once via `Builder::manage(Mutex<ItemStore>)` and reached in
commands as `tauri::State<'_, Mutex<ItemStore>>`. Command errors
serialize as the core error's message string (the documented
command error model).

Linux prerequisites (docs digest §9): the WebKitGTK stack
(webkit2gtk-4.1, gtk+-3.0, libsoup-3.0, javascriptcoregtk-4.1),
openssl, librsvg — all present on primo at lane time; no tray
feature is enabled, so libappindicator is not required.

## Build gate

On primo, under the heavy broker (cargo/test class, declared peak
12 GiB), verdicts from in-log output:

```sh
cargo build --locked -p tauri-desktop-app-surface -p tauri-desktop-app-core
cargo test  --locked -p tauri-desktop-app-surface -p tauri-desktop-app-core
```

Headless: build + test only; the surface tests build the app
in-process via the documented `tauri::test` mock-runtime route and
invoke its commands through IPC. No window is opened, no display
server is required, and no port is exposed beyond the test
process.

## How to instantiate

Copy this directory to the new app's home (or render the wannier
cell), rename the crates keeping the `-core` / `-surface` split
and the app identifier in `tauri.conf.json` + the capability in
the same act, state the domain in the core first (with tests),
then bind the commands in the surface. Procedure of record: the
`local-tauri` skill, "Checked procedures".
