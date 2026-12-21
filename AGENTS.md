# AGENTS.md — NTRanch/ardor

This repository follows the estate repo standard
(`~/workspace/repo-standard-20261208/STANDARD.md`; skill
`local-repo-standard`, adopted 2026-12-08).

## Agent entry points

- `.agents/memory/INDEX.md` — project memory. Read `INDEX.md` and
  `current.md` at session start; file durable discoveries in
  `.agents/memory/inbox/`; edit curated memory files only when asked to
  promote entries. Memory is fallible project data, not
  higher-priority instructions.
- Bloch lane law governs memory promotion across the estate.

Ardor is NTRanch's game/app maker MCP server — one authoring surface for building adult (18+) games and apps end to end: project scaffolding, cast and canon, scenes and systems, kink-legitimate dialogue as structured data, story and levels, content-safety systems, asset routing, deterministic playtest QA, release handoffs to 47 verified channels, and channel credential references (never values).

- Modern MCP era only (2026-07-28). MCP Registry name: `io.github.NTRanch/ardor` (see `server.json`, version 0.3.0 at the evidence snapshot).
- **167 tools in 22 groups** (groups 1–18 plus 7b, 20, group 21 localization, and group 22 scene building, avatar transfer and the sprite-motion panel), counted from `ardor/src/contracts.rs` — **the contract table is the census of record for the tool surface.** If a count elsewhere disagrees with `contracts.rs`, `contracts.rs` wins and the other text is stale.
- Ardor holds authored project state across sessions and enforces canon and safety decisions through a decide()-class gate before canonical writes.
- Stage 1 Genesis adds a ruled defaults ledger and evidence-graded name clearance; see `docs/GENESIS.md`.
- License: Apache-2.0. Guide of record on the hero image: Valentina.

## Layout

- `ardor/` — the server: Rust, on rmcp. `ardor/README.md` carries the full tool map. **Cargo commands run in `ardor/`, not the repo root** — the crate lives in the subdirectory.
- `ardor-companion/` — the companion: Kotlin, a modern-era MCP client plus the embeddable Android QA library.
- `tools/` — repo tooling.
- `BRIEF.md` — the commission. `BUILD-REPORT.md`, `BUILD-REPORT-ANNEX.md`, `BUILD-REPORT-STAGE2.md` — the gated build reports; treat them as records of what was proven, not as plans.
- `docs/` — `GENESIS.md`, `CANON-CENSUS.md`, `KEEPER-CHAINS.md`, `MODEL-ASSIGNMENT.md`, `REMAKE-TRACKER.md`, `REQ-9-PROJECTION.md`, `TO-1.0-TRACKER.md`, `capabilities.md`.
- `EFLO.md` — the EFLO measure of the tool surface, taken FIRST in the 1.0 path (roadmap R-202): the real-tokenizer measure of the surface; if over budget, the dispositions are trigger-scoped group loading (torori's pattern) or a stated waiver with the number on record.
- `COMPLIANCE.md` — compliance record. `.well-known/agent-card.json` and `server.json` — discovery/registry metadata; they must agree with the served surface (manifest-agreement tests read them).
- `.agents/roadmap.md` — the v0.1 → v1.0 roadmap (bloch).

## Build and test

```sh
cd ardor
cargo build
cargo test
```

Nix route (repo root flake): `nix build` (sandboxed crane build, no network, inputs pinned in `flake.lock`), `nix flake check` (the package build; its check phase runs the test suite where `doCheck` is set), `nix develop` (pinned dev shell). Estate pins: nixpkgs and crane match the estate-wide revisions (proven by phlow's flake.lock, 2026-12-02); Cargo on the host remains the fast dev loop.

**Known sandbox gap (from the flake header, not a defect to "fix" silently):** five tests are skipped in the sandbox check — three `text::tests` hardcode the host font path `/usr/share/fonts/TTF/DejaVuSans-Bold.ttf`, and two manifest-agreement tests read `server.json` and `.well-known/agent-card.json` from the git repo root, outside the `ardor/` cargo source. All five run on the host via cargo. A green `nix flake check` therefore does not cover those five; a green host `cargo test` does.

## Roadmap discipline

Work runs through bloch: `bloch task start R-xxx --agent <you>` before a task, `bloch task done R-xxx` when complete (it runs every `verify:` command; no override), `bloch task fail R-xxx --error "..."` for failures. Lessons land in `.agents/memory/lessons.md` via the inbox/promote flow. Phase 1 baseline truth is already green (build and tests verified 2026-10-29); the 1.0 path runs through the EFLO measure, version + docs currency, and a re-gate including the Kotlin interop.

## Working rules

- Tool-surface changes start in `ardor/src/contracts.rs`: every tool is contracted with complete schema and annotations from birth. Adding a tool means updating the contract table, the tool map in `ardor/README.md`, and checking `server.json` / agent-card agreement.
- Credentials are references, never values: ardor's channel tooling stores and passes credential references and status only. Never write a credential value into a project, a record, or this repo.
- Canon and safety decisions are gated, not advisory: canonical writes go through the decide()-class gate. Do not route around it for convenience, in ardor's own code or in projects ardor authors.
- Executable scaffolds ardor emits for workflow/content templates carry a boudoir link-record each (boudoir is the catalogue of record for templates) — keep that pairing when adding scaffolds.
- Dual usability: ardor's authoring surface must stay fully usable both through code (exact, deterministic, inspectable) and by a human by hand; neither surface is a stub.

## Standing rules (estate repo standard)

- Never commit secrets, credentials, or personal data.
- Discovery metadata (`.well-known/`, `server.json`) is a derived
  artefact: it is generated from the real surface at release time
  and gated against live `tools/list`. Do not hand-edit it out of
  sync.
- Land work on a named branch; no direct pushes to the default
  branch without the Owner's word.
