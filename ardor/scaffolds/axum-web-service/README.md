# axum-web-service — Axum web service scaffold (ardor)

The executable scaffold for the estate's Axum template set: a minimal,
idiomatic web service in the core/surface shape, workflow-neutral (the
same set serves the SFW and NSFW workflows; no workflow content is
authored here).

## Census citation

- Framework: **Axum 0.8.9** — census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 2
  (crates.io API: `"max_stable_version": "0.8.9"`).
- Licence (quoted from the census row): `"MIT"` (the 0.8.9 version
  object's `"license"` field).
- Companions (crates.io API, fetched 2026-12-12 by the census
  method): tokio **1.54.2** (MIT) — the surface runtime; serde
  **1.0.230** and serde_json **1.0.157** (MIT OR Apache-2.0) — DTO
  derive and JSON bodies; tower **0.5.3** (MIT) — dev-only, for the
  `oneshot` headless test route.
- Companion artefacts: skill `local-axum`
  (`~/workspace/custom-skills/local-axum/`), wannier cell
  `cells/rust/templates/axum/web-service`, boudoir link-record
  `fw-axum` (`catalogue/templates/axum.json`).

## Shape

```
Cargo.toml                                  # workspace, resolver = "2"
Cargo.lock                                  # proven lockfile, committed
rust-toolchain.toml                         # estate pin nightly-2026-09-25
crates/axum-web-service-core/               # framework-FREE core crate
  src/lib.rs                                # validated bounded item store + unit tests
  tests/adversarial.rs                      # rejection / capacity / id-counter adversarial tests
crates/axum-web-service-surface/            # Axum-OWNED surface crate (only framework dependent)
  src/lib.rs                                # router, handlers, State, the one ApiError mapping
  src/main.rs                               # #[tokio::main] + TcpListener + axum::serve (wiring only)
  tests/routes.rs                           # headless route tests via tower oneshot
```

Core crate: no framework dependency (mechanical gate: grep its
`Cargo.toml` `[dependencies]` section for `axum` — zero hits).
Surface crate pins `axum = "=0.8.9"`, `tokio = "=1.54.2"`,
`serde = "=1.0.230"`, `serde_json = "=1.0.157"`. Edition 2024,
`license = "Apache-2.0"` in every package.

Routes: `GET /health`, `GET /items`, `POST /items`,
`GET /items/{id}`. Core errors map to statuses in exactly one place
(the surface's `ApiError` IntoResponse impl): validation 400,
missing item 404, full store 409.

## Build gate

On primo, under the heavy broker (cargo/test class, declared peak
12 GiB), verdicts from in-log output:

```sh
cargo build --locked -p axum-web-service-surface -p axum-web-service-core
cargo test  --locked -p axum-web-service-surface -p axum-web-service-core
```

Headless: build + test only; the route tests drive the router
in-process via `tower::ServiceExt::oneshot`. No server is left
running and no port is exposed beyond the test process.

## How to instantiate

Copy this directory to the new service's home (or render the wannier
cell), rename the crates keeping the `-core` / `-surface` split,
state the domain in the core first (with tests), then bind routes in
the surface. Procedure of record: the `local-axum` skill, "Checked
procedures".
