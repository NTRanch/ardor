# macroquad-game-loop

A macroquad game loop in the estate core/surface shape: a
framework-free core crate holding the game state and the per-frame
step transition, and a macroquad surface crate owning the entry
point, the frame loop, and all drawing.

**Census of record:** `~/workspace/rust-framework-templates-20261212/CENSUS.md`
row 22 — macroquad, version of record **0.4.16** (crates.io
`"max_stable_version": "0.4.16"`), licence **MIT OR Apache-2.0**.
The surface crate pins `macroquad = "=0.4.16"` and selects no
optional features (0.4.16 has 6 feature flags, 0 on by default;
`default` enables nothing — see the local-macroquad skill's docs
digest for the feature graph).

## Shape

- `crates/macroquad-game-loop-core` — framework-free: a validated,
  bounded sprite store (`World`: spawn / despawn / `step_frame`
  integrate-age-cull) with typed errors (`WorldError`), unit +
  adversarial tests. Its `[dependencies]` section is empty — the
  template grep gate enforces it.
- `crates/macroquad-game-loop-surface` — macroquad-owned:
  `GameApp` (core world + frame bookkeeping), the factored
  `step_frame` transition, the `draw` pass, and `src/main.rs`
  with `window_conf() -> Conf` and the `#[macroquad::main]`
  three-act loop (step, draw, `next_frame().await`).

## Build gate

```sh
cargo build --locked
cargo test  --locked
```

(On primo this runs under the heavy broker, cargo/test class,
declared peak 12 GiB; verdicts from in-log output.)

**Headless boundary:** macroquad 0.4.16 documents no in-process
headless test route — the `#[macroquad::main]` loop creates a
window/GL context through miniquad. The surface gate is therefore
the compile gate (entry, `window_conf`, loop, and draw path
compile and link; the surface links miniquad's native backends —
X11/GL class libraries on Linux) plus core-driven step tests:
`tests/step.rs` drives `GameApp::step_frame` with fixed deltas
and asserts on the core state. No test opens a window.

## Companion artefacts

- Skill: `~/workspace/custom-skills/local-macroquad/`
- Wannier cell: `cells/rust/templates/macroquad/game-loop`
- Boudoir link-record: `fw-macroquad`
  (`catalogue/templates/fw-macroquad.json`)

## Licence

The scaffold itself is Apache-2.0 (estate posture; see `LICENSE`).
macroquad is MIT OR Apache-2.0 per the census row above.
