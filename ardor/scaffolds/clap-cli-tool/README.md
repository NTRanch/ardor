# clap-cli-tool

A clap command-line tool in the estate core/surface shape: a
framework-free core crate (`clap-cli-tool-core` — a validated,
bounded in-memory item store) and a clap surface crate
(`clap-cli-tool-surface`, the only clap dependent, pinned
`clap = "=4.6.10"` with the `derive` feature).

- **Census of record:** `~/workspace/rust-framework-templates-20261212/CENSUS.md`
  row 19 — clap 4.6.10 (`"max_stable_version": "4.6.10"`, crates.io
  API), licence `"MIT OR Apache-2.0"`.
- **Use-case:** `cli-tool` — a `Cli` root (`#[derive(Parser)]`)
  with a `Command` subcommand enum (`list` / `add --id --name`)
  delegating every operation to the core store; domain
  rejections are the core's typed errors, printed by the binary
  with a non-zero exit.
- **Wannier cell:** `cells/rust/templates/clap/cli-tool`
  renders this workspace as a template.
- **Skill of record:** `local-clap`.

## Gate

```sh
cargo build --locked
cargo test --locked
```

Headless: the surface tests drive the CLI through clap's
documented in-process route — `Cli::command().debug_assert()`
validates the command definition, and
`Cli::try_parse_from([...])` parses argument vectors, asserting
parsed values on valid input and `ErrorKind` on invalid input
(no subprocess, no terminal). The core crate's manifest names
no framework dependency (grep gate on its `[dependencies]`
section).

## Licence

Estate code Apache-2.0 (see `LICENSE`); clap is
MIT OR Apache-2.0 (census row 19) — the estate relies on the
Apache-2.0 option.
