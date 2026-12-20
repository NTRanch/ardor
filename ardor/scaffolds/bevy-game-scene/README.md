# bevy-game-scene

A Bevy game scene in the estate core/surface shape: a
framework-free core crate (`bevy-game-scene-core` — a validated,
bounded in-memory item store) and a Bevy surface crate
(`bevy-game-scene-surface`, the only Bevy dependent, pinned
`bevy = "=0.20.1"` with a minimal headless feature set).

- **Census of record:** `~/workspace/rust-framework-templates-20261212/CENSUS.md`
  row 21 — bevy 0.20.1 (`"max_stable_version": "0.20.1"`, crates.io
  API), licence `"MIT OR Apache-2.0"`.
- **Feature set:** `default-features = false`,
  `features = ["default_app"]` — the collection docs.rs/bevy
  ("Cargo Features") documents as the baseline for headless apps
  that require no rendering. The default profile (2d+3d+ui+audio)
  and the platform collection (winit/X11/Wayland/gamepad) are
  excluded, so building and testing needs no windowing, render, or
  audio system libraries.
- **Use-case:** `game-scene` — a `GameScenePlugin` that holds the
  core store in a `StoreResource` and runs a sync system (Update
  schedule) spawning one entity (`SceneItemId` + `SceneItemName`
  components) per validated store item, tracked so repeated
  updates never double-spawn.
- **Wannier cell:** `cells/rust/templates/bevy/game-scene`
  renders this workspace as a template.
- **Skill of record:** `local-bevy`.

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface tests build the app with `MinimalPlugins`
(no window, no renderer), run counted `app.update()` calls, and
assert on the resulting ECS world state. The core crate's manifest
names no framework dependency (grep gate on its `[dependencies]`
section).

## Licence

Estate code Apache-2.0 (see `LICENSE`); Bevy is MIT OR Apache-2.0
(census row 21).
