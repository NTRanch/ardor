# uniffi-bindings

A UniFFI bindings crate set in the estate core/surface shape: a
framework-free core crate (`uniffi-bindings-core` — a validated,
bounded in-memory item store with typed errors) and a UniFFI surface
crate (`uniffi-bindings-surface`, the only `uniffi` dependent) that
exposes the store across the FFI boundary and generates
foreign-language bindings.

- **Framework:** UniFFI, crate `uniffi` pinned `uniffi = "=0.33.0"`
  (default features + `cli`, so the in-crate `uniffi-bindgen` binary
  builds). Census of record:
  `~/workspace/rust-framework-templates-20261212/CENSUS.md` row 18 —
  `"max_stable_version": "0.33.0"` (crates.io API), licence
  `"MPL-2.0"`. Estate posture (coordinator ruling of record):
  dependency-only — this workspace depends on the published crate;
  no UniFFI source is copied or vendored.
- **Estate packages:** edition 2024, `license = "Apache-2.0"`,
  toolchain pin nightly-2026-09-25 (`rust-toolchain.toml`).

## Shape

- The interface is defined with the documented **proc-macro route**:
  `uniffi::setup_scaffolding!()` at the top of the surface `lib.rs`,
  `#[derive(uniffi::Object)]` on `ItemStoreHandle`,
  `#[uniffi::export]` on its impl (`#[uniffi::constructor]` +
  methods), `#[derive(uniffi::Record)]` on the `ItemRecord` mirror,
  `#[derive(uniffi::Error)]` on the `SurfaceError` mirror, and one
  exported free function (`store_capacity_items`).
- The surface builds as a `cdylib` (library-mode binding generation
  requires it) plus an `rlib` for the workspace's own tests.
- The core types never cross the boundary: the surface mirrors them
  and translates with exhaustive `From` impls.

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface tests exercise the exported object API
in-process and assert on results and mirrored errors — no foreign
runtime, no server, no port. The core crate's manifest names no
framework dependency (grep gate on its `[dependencies]` section).

## Binding generation (Python, the language of record)

Documented library-mode route (run from this workspace root, after
`cargo build --locked`):

```sh
cargo run --locked --bin uniffi-bindgen -- generate \
  --library target/debug/libuniffi_bindings_surface.so \
  --language python --out-dir bindings/python
```

This regenerates `bindings/python/uniffi_bindings_surface.py` (the
committed generated binding). The build gate regenerates into a
scratch directory and greps the generated module for the exported
names (`ItemStoreHandle`, `add_item`, `get_item`, `list_items`,
`item_count`, `store_capacity_items`, `ItemRecord`,
`SurfaceError`).

## Instantiate

Copy this directory (or render the wannier cell
`cells/rust/templates/uniffi/bindings`) to the new project's home,
rename the crates keeping the `-core` / `-surface` split, state the
real domain in the core first, then mirror it at the surface and
regenerate the binding. Skill of record: `local-uniffi`.
