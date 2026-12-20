# salvo-web-service — a Salvo web service in the estate shape

A minimal, idiomatic Salvo web service in the estate core/surface
shape: a framework-free core crate (a validated, bounded in-memory
item store) and a Salvo surface crate (Router tree, handlers,
`StatusError` mapping, Tokio bootstrap) exposing a health endpoint
and one resource (`/items`) backed by the core.

- **Census of record:** `~/workspace/rust-framework-templates-20261212/CENSUS.md`
  row 6 — Salvo, crate `salvo`, version **1.3.0** (crates.io
  `max_stable_version` `"1.3.0"`), licence **Apache-2.0**. The
  surface pins `salvo = "=1.3.0"`. Companion runtime: `tokio =
  "=1.54.2"` (crates.io API, 2026-12-12; MIT), features
  `["macros", "rt-multi-thread"]` per the Salvo Quick Start.
- **Edition / licence:** edition 2024 in every crate;
  `license = "Apache-2.0"` in every package; toolchain pin
  `rust-toolchain.toml` = nightly-2026-09-25 (estate pin).

## Routes

| Method | Path | Result |
| ------ | ---- | ------ |
| GET | `/health` | `200` plain text `ok` |
| POST | `/items/{name}` | `201` + the created item; `409` on a duplicate name |
| GET | `/items/{id:num}` | `200` + the item; `404` when absent |
| PUT | `/items/{id:num}/{quantity:num}` | `200` + the updated item; `400`/`404` |

Items render as plain text (`id=`, `name=`, `quantity=`, one per
line). Core errors map to `StatusError`s in exactly one place
(`map_error` in the surface's `lib.rs`).

## Build gate

```sh
cargo build --locked -p salvo-web-service-surface -p salvo-web-service-core
cargo test  --locked -p salvo-web-service-surface -p salvo-web-service-core
```

On primo this runs under the heavy broker (cargo/test class,
declared peak 12 GiB); verdicts are read from in-log output. The
surface tests exercise every route headlessly through Salvo's
documented test client (`salvo::test::TestClient`) — no port is
bound. Core purity gate: the `[dependencies]` section of
`crates/salvo-web-service-core/Cargo.toml` names no Salvo crate
(grep gate).

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/salvo/web-service`) to the new service's home,
rename the crates keeping the `-core` / `-surface` split, state the
domain in the core first with its tests, then shape the routes.
The companion skill is `local-salvo`
(`~/workspace/custom-skills/local-salvo/`); the boudoir link-record
is `fw-salvo`.

## Run

```sh
cargo run --locked -p salvo-web-service-surface
# serves http://127.0.0.1:8698 — GET /health, POST /items/widget, …
```
