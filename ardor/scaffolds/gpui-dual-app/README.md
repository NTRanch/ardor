# gpui-dual-app — GPUI desktop app with a full TUI build, one core

A Cargo workspace in the estate **dual-surface** shape: one
framework-free core crate holding the application logic, and TWO
surface crates over it — a GPUI desktop surface and a ratatui TUI
surface — exposing the **same functionality**: the same factored
operations over the same core, gated by a parity battery. Neither
surface is a stub for the other.

- `crates/gpui-dual-app-core` — the domain core: a validated,
  bounded in-memory item store with typed errors. No UI framework
  dependency (grep gate). Behaviour set of record: insert, get,
  list, remove, count.
- `crates/gpui-dual-app-surface-gpui` — the GPUI surface: the
  `GpuiApp` root view (title, item rows, draft row, status row,
  add/remove controls calling the factored operations).
- `crates/gpui-dual-app-surface-tui` — the TUI surface: the
  `TuiApp` widget tree (item list + status bar) over a terminal
  backend, same factored operations, same seeded state, same
  status-text format.

## Census / pins

- **GPUI 0.3.0** (crates.io `max_stable_version`: "0.3.0",
  published 2026-12-09, licence Apache-2.0), consumed as exact
  crates.io pins (`gpui = "=0.3.0"`, `gpui_platform = "=0.3.0"`)
  with the proven Cargo.lock committed (GPUI split out of the zed
  monorepo into `zed-industries/gpui` on 2026-12-09). A git-rev
  pin at the v0.3.0 release commit was attempted first and is
  impossible — GitHub refuses the direct-SHA fetch for that
  commit ("not our ref"); see the surface crate's Cargo.toml.
  Pin exactness is a checked gate:
  `bash scripts/check-gpui-pin.sh`.
- **ratatui 0.30.2** (CENSUS.md row 20, licence MIT), pinned
  `=0.30.2` in the TUI surface only.
- Edition 2024 in every crate; `license = "Apache-2.0"` in every
  package; toolchain pin `nightly-2026-09-25`.

## Gates

```sh
cargo build --locked
cargo test --locked            # core unit + adversarial, both surfaces'
                               # headless batteries, both parity batteries
bash scripts/check-parity.sh   # parity coverage: fails BY NAME when a
                               # surface lacks a core operation
bash scripts/check-gpui-pin.sh # pin exactness: fails BY NAME on any
                               # floating or unpinned GPUI reference
```

Headless routes: the GPUI surface is tested through GPUI's
documented test route (`#[gpui::test]` + `TestAppContext`, window
read back via `VisualTestContext`); the TUI surface through
ratatui's `TestBackend`. No display or GPU is needed for the test
gate. Running the binaries: the desktop binary needs a Wayland or
X11 session; the TUI binary needs a terminal.

## Out of scope (named)

- **Android**: GPUI's Android route is the third-party
  `gpui-mobile` experiment — not covered by this template.
- **Video/media elements**: GPUI has no media element upstream;
  the known route is decode-to-texture (mpv/ffmpeg), a separate
  capability, not part of this template.
