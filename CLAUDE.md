# Ardor — Claude Code notes

`AGENTS.md` in this repository root is the primary instruction file. Read it first; it covers ardor's maker surface, the contract-table census rule, the layout, and the build/test routes including the known sandbox test gap. This file adds only Claude-Code-specific notes.

## Claude-specific notes

- Run cargo from `ardor/`, never the repo root — the Rust crate is in the subdirectory and the Kotlin companion in `ardor-companion/`. Root-level cargo commands failing is a path error, not a build break.
- When asked "how many tools does ardor have", count from `ardor/src/contracts.rs` (118 in 21 groups at the evidence snapshot) rather than quoting the README or the agent card; then flag any document that disagrees as stale instead of repeating it.
- A green `nix flake check` skips five host-only tests (font-path `text::tests` and the two manifest-agreement tests). For changes touching text rendering, `server.json`, or `.well-known/agent-card.json`, run host `cargo test` in `ardor/` as well and report both results separately.
- There is no `skills/` directory in this repo — conventions live in `AGENTS.md`, `BRIEF.md`, `docs/GENESIS.md`, and `EFLO.md`. Don't hunt for a skill file.
- Before starting roadmap work, read `.ai/roadmap.md` for the task's `verify:` commands and use the bloch start/done flow it prescribes; baseline Phase 1 is already verified, so don't re-litigate it.
