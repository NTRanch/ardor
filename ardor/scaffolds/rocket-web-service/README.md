# rocket-web-service — Rocket web-service scaffold (ardor)

An estate-authored minimal idiomatic Rocket web service: a
framework-free core crate (validated, bounded in-memory item store
with typed errors) and a Rocket surface crate (builder, managed
state, health + item routes), exercised headlessly through Rocket's
documented local client.

Census citation: Rocket, crate `rocket`, version of record **0.5.4**,
licence **MIT OR Apache-2.0** — `~/workspace/rust-framework-templates-20261212/CENSUS.md`
row 4 (crates.io API: `"max_stable_version": "0.5.4"`, version-object
`"license": "MIT OR Apache-2.0"`). The surface crate pins
`rocket = "=0.5.4"`. No companion crates are required (Rocket
re-exports tokio; tests use its local client).

## Shape

- `crates/rocket-web-service-core/` — framework-free domain core.
  Its `Cargo.toml` `[dependencies]` section is empty (mechanical grep
  gate). Bounds: 128 items, 64-char names, 4096-byte bodies.
- `crates/rocket-web-service-surface/` — the only crate depending on
  Rocket. `build_rocket()` returns the `Rocket<Build>` instance that
  `main.rs` launches and tests dispatch against.
  Routes: `GET /health`, `GET /items/<id>`.

## Build gate

```sh
cargo build --locked
cargo test --locked
```

(On primo this runs under the heavy broker, cargo/test class,
declared peak 12 GiB; verdicts from in-log output.)

Edition 2024 in every crate; `license = "Apache-2.0"` in every
package; toolchain pin `rust-toolchain.toml` = nightly-2026-09-25.

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/rocket/web-service`), rename the crates keeping
the `-core` / `-surface` split, state the domain in the core first,
and add routes in the surface per the `local-rocket` skill's checked
procedures.
