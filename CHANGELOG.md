# Changelog — Ardor

## Unreleased

- **Sprite pipeline sync (group 25)** — the export → register → re-sync loop over assembled sprite sets (spriteship census C5, in estate form): host file tools over the assembler's output directory. `sprite_set_check` verifies readiness — manifest parses, sheet SHA-256 and pixel dimensions match the manifest, frame ids unique, every frame's cell inside the grid unclaimed by another frame — and derives the animation list from the manifest's role/state groups, joining fps/loop from the frozen spec when a matching `*.spec.json` travels with the set (null when none does, never guessed). `sprite_set_register` exports the sheet + manifest into `<project_dir>/sprites/<set_id>/` with hash-verified copies and records the set in the project registry (`ardor-sprite-registry/1`: spec and sheet hashes, animations, per-frame hashes, recorded source_dir, file list; no timestamps — a revision is its hashes); an identical re-register is a byte-exact no-op, a drifted project copy is repaired, and a differing revision is refused `sprite_set_already_registered`. `sprite_set_resync` re-syncs from the recorded source: changed files only, recorded stale files (a renamed sheet) removed, nothing unrecorded ever deleted, an identical source a byte-exact no-op. New tools `sprite_set_check`, `sprite_set_register`, `sprite_set_resync` (contracts.rs registration; profiles READ / DECLARATIVE_WRITE / DESTRUCTIVE_IDEMPOTENT). Surface: 181 tools in 25 groups.

- **Cel census expectation space (group 22)** — the §9 census's band-presence leg no longer assumes an identity display transform. A cel block may declare `expected_bands` — the display-space band bytes the renderer certifies, computed on the renderer's side where the light scale and the display transform live — and the census then judges presence against the declared values within ±4 counts per channel (the measured CPU-mirror↔GPU divergence torogao's own census pins as its assignment tolerance), reporting `"expectation": "declared"` per material. Without the declaration, behaviour is unchanged: derived base × ratio values, exact match, `"expectation": "derived"` — the right space for a transform-free renderer. `validate()` holds the declaration to the ratios discipline (every band of the step count declared as [r, g, b] integer bytes, or `cel_malformed`; a non-band key is `cel_unknown_field`). Cures the fold-in defect of record: ardor's census failed a torogao filmic frame on band presence alone (3 × `cel_census_band_missing`, 0 declared bands found) that torogao's own census passed on every check; the measured frame now passes on declared expectations, and the pre-cure failure is reproduced in the test suite as the control. No new tools; surface unchanged at 178 tools in 24 groups.

- **Character production (group 24)** — the coordination graph, in ardor's own tree and idiom: server-held character-production documents beside the group-23 shot branch, with four specialist branches (head, body, hair, garments) accepting proposals in parallel, one writer at a time (a concurrent write from another writer is refused `writer_conflict`, naming the holder), per-branch submission and review only with matched comparison evidence attached (refused `comparison_evidence_required` without it), approval only through the review tool, and resume from a saved run reproducing the graph state exactly. New tools `production_create`, `production_branch_submit`, `production_review`, `production_resume` (contracts.rs registration). Surface: 178 tools in 24 groups.

- **Shot planning (group 23)** — the anime production workflow spine, in ardor's own tree and idiom: server-held production documents with the nine-step pipeline (gates after steps 3, 4, and 5, each approval recording the artefact that was shown), identity blocks validated by name (exactly 6 lines, exactly 5 #RRGGBB palette colours) and carried byte-identical into every step, the step-3 shot table over the estate's three motion routes only (a foreign route is refused `NoRouteForShot`) with hold spans contiguous from frame 0 and summing exactly to `round(seconds x fps)`, and the step-9 review loop (13-item checklist; approval only at round >= 3 with zero Fail and zero NotRun — a check not run blocks exactly as a check failed). Its review rounds consume ardor's verdict-pack / clip-verify outcomes as `verdict_refs`. New tools `shotplan_create`, `shotplan_shots_set`, `shotplan_step_advance`, `shotplan_review` (contracts.rs registration). Production workflow adapted from anime-studio by seeconever (MIT). Surface: 174 tools in 23 groups.

## 0.5.0 — 2026-12-24

- **Cel capability (SK-0702 law)** — group 22 learns cel authoring and the cel gate. A scene-3d/1 material may carry the frozen cel spec (`cel: {base, steps, thresholds, gain, ratios, outline}`) as data, in the authoring piece/character block or the runtime material object; `validate()` enforces the measured law as named findings: steps ∈ {2,3,4}; thresholds the normalised tables ({0.18} / {0.12, 0.30} / {0.12, 0.22, 0.38}) or strictly increasing values in (0,1); gain > 0; band ratios lit 1.00 / mid 0.78 / shadow 0.58 / deep 0.36 unless an explicit `ratios_override`; SSS and gradient terms forbidden on cel materials; a single key light in a cel scene; outline width 0.4–1.0 % of the declared subject height. The `cel-stage` scaffold (single key, three cel materials, hull-outlined subjects) instantiates through `scene_build_open`; `runtime_export()` emits the cel block unchanged — the export a torogao cel route consumes. New tool `scene_cel_census` runs the §9 value census over a rendered PNG (native pngcodec): distinct subject values, top-8 share, per-material band presence — PASS at ≤ 40 distinct values, top-8 share ≥ 0.95, ≥ 2 band colours per material, with a gradient melt named on failure. Surface: 170 tools in 22 groups.

Landed on main 2026-12-24 via the `ntranch` remote; the /opt deploy round (installed binary + gunsmith card regeneration) follows separately.

## 0.4.0 — 2026-12-21

- **Sprite-motion registry (DESIGN §7)** — the panel's stateful half lands in group 22: `sprite_register` persists one §7 manifest per character on the project spine (new store document `sprites`) through the decide() gate, under the same manifest rules meister's SFW-side registry enforces with the lane polarity reversed — the only label admitted is `nsfw`; an `sfw` entry is refused `lane_mismatch` — and `sprite_get` reads the registration back verbatim. Identical re-register is idempotent; a changed one is a `conflict`, never an overwrite. Surface: 169 tools in 22 groups.

Released as 0.4.0 on 2026-12-21 (deploy round: brokered release build installed at /opt/ardor; agent card / server.json regenerated from the deployed binary).

## Unreleased — 2026-12-11

- Fleet shape cure (2026-12-11): canonical Apache-2.0 LICENSE (holder: Nice Thoughts Ranch); agent-card invocation now names the /opt install path of record; identity stamps restamped to the landing commit.

## 1.2.0 — 2026-11-30

- **Portrait-lock registry (M-1)** — five tools generalize the
  MoonDeep portrait-lock registry CLI into the server, per game:
  `register_portrait` (server-computed sha256 pin; the frame is
  born as an asset record through the `register_asset` gate),
  `lock_portrait` (a lock without an Owner ruling is refused by
  the gate), `get_portrait_lock`, `list_portrait_locks`,
  `list_portrait_history`. New store document `portraits`
  (schema `portrait-registry/1`); reads re-verify every pin live.
  The MoonDeep registry (139 entries) is migrated as the first
  dataset under `tools/ardor-registry/moondeep/`, verified
  139/139 through the tools. Surface: 66 tools in ten groups.
  Published as 1.2.0 on 2026-11-30 (release run 20261130).
- Group 12 — sheet building and clip verification (media file tools,
  M-3/M-4 of the game-lessons-to-MCP mapping; the surface grows
  61 → 65 tools): `sheet_build` generalizes the ardor-sheet kit —
  row/cast contact sheets whose every panel carries its Rule-9
  class caption, layout constants in named per-game presets
  (moondeep: 4800px q90 chat JPEG + 2600px phone JPEG derivatives);
  `clip_verify_freeze`, `clip_verify_bind` and `clip_verify_corpus`
  generalize the ardor-verify kit — freeze hashes recomputed under
  torogao-format h0 canonicalisation (spec of record, cited not
  forked) and bind twin/loop frames pixel-diffed against gates.json
  claims. Pixel-exact ports (Pillow Lanczos + libraqm shaping) gated
  at 0 differing px against the kit reference sheets and at
  33/33 freeze + 64/64 bind over the MoonDeep tranche-1 corpus.


## 1.1.0 — 2026-11-26

The Stage 1–4 programme release: everything merged to main since the
1.0.1 crates.io publish (2026-11-15) ships as one minor release.

- Stage 1 Genesis: versioned defaults profile and genesis census,
  append-only project decision ledger, clearance evidence intake, seed
  hashes and conformance runs; three group-1 tools and the external
  Ardor name-clearance skill.
- Stage 2: canon-census 1.0 — denylist as genesis state, canon tables
  and cast pairs as data, census with run records and staleness
  (group 2 beside check_canon), with fixture census evidence.
- Stage 4: keeper-chain 1.0 registry (manual-intake form) and the
  ST4-2 Ardor-side activation per Amendment A1.
- Registry record: server.json now points at the cargo registry
  package (ardor 1.1.0); the v1.0.0 mcpb package reference is
  superseded.

## 1.0.0 — 2026-10-28

The 1.0 close-out of the 0.1.0 maker surface. No tool was added,
removed, or re-shaped: the surface stays at **46 tools in ten
groups**, and every 0.1.0 gate was re-run on this tree.

### Added

- **REQ-9 structural projection (D-235)** — `ardor/src/projection.rs`:
  the allowlist projection specified in
  `docs/REQ-9-PROJECTION.md` (identifiers, counts, verdict and
  presence booleans cross; canon content never does; drops
  counted; results labelled `sfw-structural` / origin
  `ntranch`). Pure and inert — not wired into tool dispatch, no
  new MCP tool.
- **EFLO record** — `EFLO.md`: the live 46-tool `tools/list`
  measured at **3,549 tokens (cl100k_base)** against the ≤2,500
  fleet budget, with a D-147-class waiver recommendation stated
  on the record (surface not shrunk; see the file for grounds
  and the revisit path).
- **COMPLIANCE.md** — the compliance record for the shipped
  surface: era posture, the `decide()` gate, U5 safety
  invariants, credential references-never-values, EFLO
  disposition, and the publication/registry state.

### Changed

- Version 0.1.0 → **1.0.0** (`ardor/Cargo.toml`, lockfile,
  `server.json`, README currency).
- Crate restructured lib + bin (`ardor/src/lib.rs`): the
  projection and the gate/store machinery are a library surface;
  the `ardor` binary is a thin shell over it. No behaviour
  change; the test battery count is unchanged in total.
- Kotlin companion interop re-run green on the 1.0.0 tree
  (evidence: `.ai/memory/evidence/kotlin-interop-1.0.0.md`).

## 0.1.0 — 2026-10-27

The initial landed release (IDEA-0096, D-124/D-125): a
born-modern rmcp server (modern MCP era only, 2026-07-28) with
46 tools in ten groups — project scaffolding; cast and canon;
scenes and systems; kink-legitimate dialogue as structured
data; story, plot, and levels; content and safety systems
(U5: stop, safeword, accessibility, aftercare, purge —
scaffolded enabled and ungated, never disable-able, never
progression-gated); asset routing and provenance; playtest and
QA with deterministic replay; build and release handoff over a
47-channel verified registry; and channel credentials managed
as references and status, never values. Every canonical write
passes the pure `decide()` gate before any mutation. Kotlin
MCP SDK companion (modern-era client + on-device QA library)
with interop 1/1. MCP Inspector strict `tools/list` exit 0.
