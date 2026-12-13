# embassy-embedded-task

An Embassy embedded-task app in the estate core/surface shape: a
framework-free core crate (`embassy-embedded-task-core` — a validated,
bounded in-memory item store) and an Embassy surface crate
(`embassy-embedded-task-surface`, the only Embassy dependent) whose
`#[task]` producer/consumer pair drives the core store over
embassy-sync statics.

- **Census of record:** `~/workspace/rust-framework-templates-20261212/CENSUS.md`
  row 24 — Embassy, crate of record `embassy-executor` 0.10.0
  (`"max_stable_version": "0.10.0"`, crates.io API), licence
  `"MIT OR Apache-2.0"`. Companion pins, each from its own crates.io
  record: `embassy-sync` 0.9.0 (MIT OR Apache-2.0, 2026-12-07) and
  `embassy-time` 0.5.2 (MIT OR Apache-2.0, 2026-12-07).
- **Pins:** `embassy-executor = "=0.10.0"` with features
  `["platform-std", "executor-thread"]` — the documented host
  platform + thread executor. Embassy-executor 0.10.0 has **no**
  `arch-std` feature (its 19 flags are listed in the local-embassy
  docs digest); an embedded deployment swaps the platform feature
  for its HAL's and keeps the tasks.
- **Use-case:** `embedded-task` — a producer task adds the seed
  labels to the shared store (paced by `embassy-time`'s `Timer`,
  std driver) and signals readiness through an embassy-sync
  `Signal`; a consumer task waits, snapshots the store (behind an
  embassy-sync `Mutex`), and delivers a `Report` out of the
  executor over an `std::sync::mpsc` sender passed as a task
  argument.
- **Wannier cell:** `cells/rust/templates/embassy/embedded-task`
  renders this workspace as a template.
- **Skill of record:** `local-embassy`.

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface test runs the real executor on the host via
the documented `platform-std` route — a leaked `Executor` on a std
thread, both tasks spawned from the `run` init closure — and
asserts on the consumer's `Report` received with a bounded
`recv_timeout`. No embedded target, no simulated hardware. Exactly
one executor test runs per process (a `#[task]`'s default pool
size is 1). The core crate's manifest names no framework dependency
(grep gate on its `[dependencies]` section).

## Licence

Estate code Apache-2.0 (see `LICENSE`); embassy-executor,
embassy-sync, and embassy-time are MIT OR Apache-2.0 (census row 24
+ each companion's crates.io record).
