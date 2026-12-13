# poem-web-service — a Poem web service (core/surface template)

A minimal, idiomatic Poem web service in the estate core/surface
shape: a framework-free core crate (a validated, bounded in-memory
item store) and a Poem surface crate (handlers, one Route table,
shared-state wiring, the server entry point) backed by the core.

- **Census citation:** Poem, crate `poem`, version **3.1.12** —
  census of record `~/workspace/rust-framework-templates-20261212/CENSUS.md`
  row 5 (crates.io API: `"max_stable_version": "3.1.12"`, licence
  `"MIT OR Apache-2.0"`, stable release dated 2025-07-28). The
  surface crate pins `poem = "=3.1.12"` (with the `test` feature).
  Companion pins, each cited to its crates.io record (read
  2026-12-12): `tokio = "=1.54.2"`, `serde = "=1.0.230"`,
  `serde_json = "=1.0.157"`.
- **Crates:** `poem-web-service-core` (no framework dependency — its
  manifest's [dependencies] section names serde only) and
  `poem-web-service-surface` (the only crate that depends on Poem).
  Edition 2024 in every crate; `license = "Apache-2.0"` in every
  package; toolchain pin `rust-toolchain.toml` (nightly-2026-09-25).
- **Routes:** `GET /health`, `GET /items`, `GET /items/:id`,
  `POST /items`. Core errors map to statuses at the handler
  boundary: validation → 400, missing → 404, capacity → 409.
- **Build gate:** `cargo build --locked` + `cargo test --locked`
  for both crates (on primo: under the heavy broker, cargo/test
  class, declared peak 12 GiB). Route tests run headlessly through
  `poem::test::TestClient` — no listener, no port.
- **Instantiate:** copy this directory (or render the wannier cell
  `cells/rust/templates/poem/web-service`) to the new service's home,
  rename the crates keeping the `-core` / `-surface` split, state
  the real domain in the core first, then add handlers.
- **Skill of record:** `local-poem` (estate custom skills).

Licence: Apache-2.0 (see `LICENSE`).
