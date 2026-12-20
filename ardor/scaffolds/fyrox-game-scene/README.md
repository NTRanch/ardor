# fyrox-game-scene

A Fyrox game scene in the estate core/surface shape: a
framework-free core crate holding a validated, bounded in-memory
item store, and a Fyrox surface crate that mirrors the store into
a Fyrox `Scene` (one named pivot node per item) and carries a
plugin-shaped `SceneController` implementing the documented
`Plugin` trait.

Census of record: `~/workspace/rust-framework-templates-20261212/CENSUS.md`
row 23 — Fyrox, crate `fyrox`, version **1.0.1**
(`"max_stable_version": "1.0.1"`, crates.io API), licence
`"MIT"` (version object of 1.0.1), stable release dated
2026-03-28. The surface crate pins `fyrox = "=1.0.1"` with
default features only (the `fyrox-impl` static route; `dylib`
and `mesh_analysis` are off — see the local-fyrox skill's docs
digest for the feature graph).

## Shape

- `crates/fyrox-game-scene-core` — framework-free: `ItemStore`
  (validated names, bounded capacity, typed `StoreError`), unit +
  adversarial tests. Its manifest's `[dependencies]` section is
  empty — enforced by the grep gate below.
- `crates/fyrox-game-scene-surface` — Fyrox-owned: `GameScene`
  (the store → scene-graph projection with a sync method),
  `SceneController` (the `Plugin` shape), and `main.rs` with the
  documented `Executor` bootstrap (compile-checked, never run by
  the gate).

## Build gate

```sh
cargo build --locked -p fyrox-game-scene-surface -p fyrox-game-scene-core
cargo test  --locked -p fyrox-game-scene-surface -p fyrox-game-scene-core
```

On primo this runs under the heavy broker (cargo/test class,
declared peak 12 GiB). The surface tests are headless at
scene-graph level: they construct a `Scene` with no engine
window, sync nodes from the store, run `Scene::update`, and
assert on node state. No window is opened and no server is left
running.

Edition 2024 in every crate; `license = "Apache-2.0"` in every
package; toolchain pinned by `rust-toolchain.toml`
(nightly-2026-09-25, the estate pin of record).

## Companion artefacts

- Skill: `~/workspace/custom-skills/local-fyrox/`
- Wannier cell: `cells/rust/templates/fyrox/game-scene`
- Boudoir link-record: `fw-fyrox` (`catalogue/templates/fw-fyrox.json`)
