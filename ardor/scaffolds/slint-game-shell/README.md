# slint-game-shell — Slint game shell scaffold (ardor)

The executable scaffold for the estate's Slint template set: a minimal,
idiomatic game shell in the core/surface shape, workflow-neutral (the
same set serves the SFW and NSFW workflows; no workflow content is
authored here).

## Census citation

- Framework: **Slint 1.19.1** — census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 1
  (crates.io API: `"max_stable_version": "1.19.1"`).
- Licence (quoted from the census row): `"GPL-3.0-only OR
  LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0"`.
  Coordinator ruling of record: the estate relies on
  **LicenseRef-Slint-Royalty-free-2.0**.
- Companion artefacts: skill `local-slint`
  (`~/workspace/custom-skills/local-slint/`), wannier cell
  `cells/rust/templates/slint/game-shell`, boudoir link-record
  `fw-slint` (`catalogue/templates/slint.json`).

## Shape

```
Cargo.toml                                  # workspace, resolver = "2"
Cargo.lock                                  # proven lockfile, committed
rust-toolchain.toml                         # estate pin nightly-2026-09-25
crates/slint-game-shell-core/               # framework-FREE core crate
  src/lib.rs                                # deterministic fixed-step state machine + tests
  tests/adversarial.rs                      # rejection + tick-bound adversarial tests
crates/slint-game-shell-surface/            # Slint-OWNED surface crate (only Slint dependent)
  build.rs                                  # slint_build::compile("ui/app-window.slint")
  ui/app-window.slint                       # the window: properties in, callbacks out
  src/main.rs                               # include_modules! + core<->surface binding
  tests/binding.rs                          # the callback input walk, headless
```

Core crate: no framework dependency (mechanical gate: grep its
`Cargo.toml` dependency list for `slint` — zero hits). Surface crate
pins `slint = "=1.19.1"` and `slint-build = "=1.19.1"`. Edition 2024,
`license = "Apache-2.0"` in every package.

## Build gate

On primo, under the heavy broker (cargo/test class, declared peak
12 GiB), verdicts from in-log output:

```sh
cargo build --locked -p slint-game-shell-surface -p slint-game-shell-core
cargo test  --locked -p slint-game-shell-surface -p slint-game-shell-core
```

Headless: build + test only; no GUI run.

## Licence duties at distribution time (Royalty-free-2.0)

A binary built from this scaffold is distributed as part of a desktop /
mobile application under LicenseRef-Slint-Royalty-free-2.0. Before
distributing: display the `AboutSlint` widget in the application **or**
the Slint attribution badge on the public download page (§2); do not
distribute Slint alone, do not expose Slint's APIs as the application's
own surface, and do not strip licence notices (§3). See the skill's
`references/docs-digest.md` §5 for the full position.

## How to instantiate

Copy this directory to the new title's home (or render the wannier
cell), rename the crates keeping the `-core` / `-surface` split, state
the title's game state in the core first (with tests), then author the
window and bindings. Procedure of record: the `local-slint` skill,
"Checked procedures".
