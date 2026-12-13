# loco-web-service — Loco web-service template scaffold

The executable scaffold of the Loco template set: a DB-free web
service in the estate core/surface shape, carrying Loco's documented
application shape inside the surface crate. It is the proven source
of the wannier cell `cells/rust/templates/loco/web-service`; boudoir
carries its link-record as `fw-loco`.

**Census citation:** Loco, crate `loco-rs`, version of record
**1.4.0**, licence **Apache-2.0** — CENSUS.md row 8
(`~/workspace/rust-framework-templates-20261212/CENSUS.md`, crates.io
API: `"max_stable_version": "1.4.0"`, `"license": "Apache-2.0"`).

## Shape

```
loco-web-service/
  Cargo.toml            # [workspace] members = core + surface, resolver = "2"
  Cargo.lock            # proven lockfile, committed
  rust-toolchain.toml   # estate pin nightly-2026-09-25
  crates/
    loco-web-service-core/     # framework-FREE: validated, bounded
                               # in-memory item store (domain service),
                               # typed errors, unit + adversarial tests
    loco-web-service-surface/  # Loco-owned: Hooks impl (app.rs),
                               # controllers (controllers/items.rs),
                               # config/<env>.yaml, CLI binary
                               # (src/bin/loco-web-service.rs),
                               # request tests (tests/requests.rs)
```

- Core crate: no framework dependency — enforced by a grep gate over
  the `[dependencies]` section of its `Cargo.toml` (zero hits for
  `loco`).
- Surface crate: pins `loco-rs = "=1.4.0"` with
  `default-features = false`, selecting `cli` + `cache_inmem` (the
  defaults would pull `with-db`/SeaORM+sqlx, auth, mailers, and
  generators this DB-free service does not use). Companion pins,
  each cited to its crates.io record in the skill's docs digest:
  tokio `=1.54.2`, serde `=1.0.230`, async-trait `=0.1.92`;
  dev-only: loco-rs `testing` feature, serde_json `=1.0.157`,
  serial_test `=4.0.1`.
- Edition 2024 in every crate; `license = "Apache-2.0"` in every
  package.

## The service

`GET /items` (list), `POST /items` (create; JSON
`{"name": …, "note": …}`), `GET /items/{id}` (show). Core validation
refusals map to 400, a missing item to 404 (one mapping function in
the controller). State is one core store per process behind a
`Mutex` — the template's documented no-DB state route; a
SeaORM-backed service replaces it with models reached through
`AppContext` and switches `app.rs` to the with-DB
`create_app::<Self, Migrator>` boot.

## Build gate

On primo, under the heavy broker (cargo/test class, declared peak
12 GiB), verdicts from in-log output:

```sh
cargo build --locked -p loco-web-service-surface -p loco-web-service-core
cargo test  --locked -p loco-web-service-surface -p loco-web-service-core
```

The surface tests exercise the routes headlessly through Loco's
documented testing route (`loco_rs::testing::request`, in-memory
test server, `#[serial]`) — no server is left running and no port is
exposed beyond the test process.

## Instantiate

Copy this directory (or render the wannier cell) to the new
service's home, rename the crates keeping the `-core` / `-surface`
split, state the domain in the core first, then add controllers per
the `local-loco` skill's checked procedures. To run the service
itself: `cargo loco start` from the surface crate (its `config/`
directory is read relative to the working directory).
