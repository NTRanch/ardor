# warp-web-service

A Warp web service in the estate core/surface shape: a framework-free
core crate (`warp-web-service-core` — a validated, bounded in-memory
item store with typed errors) and a Warp surface crate
(`warp-web-service-surface`, the only warp dependent) that composes
the routes as Filters and serves them on tokio.

- **Framework:** Warp, crate `warp` pinned `warp = "=0.4.4"` with
  features `["server", "test"]` (0.4.4 enables no features by
  default). Census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 7 —
  `"max_stable_version": "0.4.4"` (crates.io API), licence `"MIT"`.
- **Companions (surface crate only):** tokio `=1.54.2` (warp's
  runtime; crates.io record: tokio 1.54.2, MIT, stable dated
  2026-12-11), serde `=1.0.230` + serde_json `=1.0.157` (wire DTOs;
  MIT OR Apache-2.0).
- **Estate packages:** edition 2024, `license = "Apache-2.0"`,
  toolchain pin nightly-2026-09-25 (`rust-toolchain.toml`).

## Routes

- `GET /health` → `200 {"status":"ok"}`
- `GET /items/<id>` → `200` + the item, or `404`
- `POST /items` `{"id": <u32>, "name": <string>}` → `201` + the
  stored item, `409` duplicate id, `422` invalid name / store full

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface tests exercise the routes through
`warp::test` — no server is started, no port is bound. The core
crate's manifest names no framework dependency (grep gate on its
`[dependencies]` section).

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/warp/web-service`) to the new service's home,
rename the crates keeping the `-core` / `-surface` split, state the
real domain in the core first, then grow the routes in the surface.
Skill of record: `local-warp`.
