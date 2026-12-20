# actix-web-service — the Actix web-service template scaffold

An estate-authored, minimal, idiomatic Actix Web service in the
estate's core/surface shape. It is a starter to copy and rename, not a
library to depend on.

- **Core crate** `crates/actix-web-service-core` — framework-free
  domain logic: a validated, bounded in-memory item store with unit +
  adversarial tests. Its `Cargo.toml` dependency list contains no
  framework crate (a mechanical grep gate enforces this).
- **Surface crate** `crates/actix-web-service-surface` — the only
  crate that depends on Actix: the `App` configuration, handlers and
  extractors, the `web::Data<Mutex<Core>>` shared state, the single
  core-error → HTTP-status mapping, and a `main` that serves on
  127.0.0.1:8080. Routes: `GET /health`, `GET /items`,
  `POST /items`, `GET /items/{id}` — all exercised headlessly in
  tests through `actix_web::test` (no socket bound).

## Census citation

Framework: **Actix**, crate of record **`actix-web`**, version of
record **4.23.0**, licence **MIT OR Apache-2.0** — CENSUS.md row 3
(crates.io API, quoted; `"max_stable_version": "4.23.0"`,
`"license": "MIT OR Apache-2.0"`):
`~/workspace/rust-framework-templates-20261212/CENSUS.md`.
The surface pins `actix-web = "=4.23.0"`; companions pinned exact
from their crates.io records: `serde = "=1.0.230"` (derive),
`serde_json = "=1.0.157"` (see the local-actix skill's
`references/docs-digest.md` §8). Edition 2024 in every crate;
`license = "Apache-2.0"` in every package; toolchain pinned by
`rust-toolchain.toml` (estate pin nightly-2026-09-25).

## Build gate

```sh
cargo build --locked -p actix-web-service-surface -p actix-web-service-core
cargo test  --locked -p actix-web-service-surface -p actix-web-service-core
```

On primo this runs under the heavy broker (cargo/test class,
declared peak 12 GiB); verdicts are read from the in-log output.
The lockfile is committed; a scaffold that does not build `--locked`
does not land.

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/actix/web-service`), rename the crates keeping
the `-core` / `-surface` split, state your domain in the core first
with its tests, then adapt the surface handlers.
