# rtic-embedded-task — RTIC embedded app (estate core/surface shape)

An RTIC application in the estate template shape: a framework-free
core crate and an RTIC surface crate, for the RTIC book's own
device class.

- **Census of record:** CENSUS.md row 25
  (`~/workspace/rust-framework-templates-20261212/CENSUS.md`) —
  RTIC, crate `rtic`, version **2.4.0**
  (`"max_stable_version": "2.4.0"`, crates.io API), licence
  **MIT OR Apache-2.0**. The surface crate pins `rtic = "=2.4.0"`.
- **Device of record:** `lm3s6965` (PAC `lm3s6965 = "=0.2.0"`,
  MIT OR Apache-2.0, crates.io record) — the device of the RTIC
  book's documented examples, a Cortex-M3; target
  `thumbv7m-none-eabi`, backend feature `thumbv7-backend`.
  Companions (crates.io records, quoted in the local-rtic docs
  digest): `cortex-m = "=0.7.10"`, `cortex-m-rt = "=0.7.7"`
  (feature `device`), `cortex-m-semihosting = "=0.6.0"`,
  `panic-semihosting = "=0.7.0"` — all MIT OR Apache-2.0.

## Shape

- `crates/rtic-embedded-task-core` — framework-free, `#![no_std]`,
  allocation-free: a validated, bounded, fixed-capacity item
  store (`ItemStore`, capacity 16 items, labels ≤ 32 bytes) with
  typed errors (`StoreError`). No dependencies at all.
- `crates/rtic-embedded-task-surface` — the only crate that
  depends on RTIC. Its lib holds the host-testable task logic
  (`produce_reading` / `consume_oldest` over the core store); its
  `src/main.rs` holds the target-gated `#[rtic::app]` module: the
  core store as the single `#[shared]` resource, a producer
  software task that adds a reading under the documented
  `.lock()` pattern and spawns the consumer, the consumer task
  that drains the oldest reading, and `idle`. Linker plumbing:
  `memory.x` (LM3S6965: 256 KiB flash, 64 KiB SRAM), `build.rs`,
  `.cargo/config.toml` (`-Tlink.x` for the target).

## Build gate (two-legged)

```sh
rustup target add thumbv7m-none-eabi --toolchain nightly-2026-09-25
cargo build --locked -p rtic-embedded-task-core
cargo test  --locked -p rtic-embedded-task-core -p rtic-embedded-task-surface
cargo build --locked --target thumbv7m-none-eabi -p rtic-embedded-task-surface
```

Core purity gate: the core crate's `Cargo.toml` `[dependencies]`
section names no crate (grep gate).

## Runtime test (the book's documented QEMU route)

```sh
qemu-system-arm -cpu cortex-m3 -machine lm3s6965evb -nographic \
  -semihosting-config enable=on,target=native \
  -kernel target/thumbv7m-none-eabi/debug/rtic-embedded-task-surface
```

Expected semihosting output: `init`, `produced #1 temp=21`,
`consumed #1 temp=21`, then a success exit
(`debug::exit(EXIT_SUCCESS)` in the consumer task).

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/rtic/embedded-task`), rename the crates
keeping the `-core` / `-surface` split, state your domain in the
core first, and add tasks per the local-rtic skill's checked
procedures.

Licence: scaffold code Apache-2.0; RTIC and the companion crates
are MIT OR Apache-2.0 (above).
