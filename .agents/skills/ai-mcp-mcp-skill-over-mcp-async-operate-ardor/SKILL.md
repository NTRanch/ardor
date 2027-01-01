---
name: ai-mcp-mcp-skill-over-mcp-async-operate-ardor
description: >-
  Operate/develop ardor, NTRanch's game/app maker MCP server (170 tools, 22
  contract groups, 0.5.0; census of 2026-12-25, card ↔ live agree): new
  projects (Genesis defaults, name clearance, age-gate-invariant creation),
  cast and canon census, scenes, dialogue and safety surfaces, portrait-lock
  registration, keeper-chain ops, media-instrument groups 11-16 (colour,
  sheet, clip verify, rig, verdict pack, paint, vector), VN/investigation
  group 17, pattern evaluators group 18, editor-session brokering group 20,
  localization group 21, release handoff (47 channels), channel credential
  references. Use for any ardor tool call, new NTRanch title scaffolding, or
  write-gate refusals (secret_value_refused, auth_kind_mismatch,
  canon_unverified, census_stale). Trigger keywords: ardor, create_project,
  run_canon_census, register_portrait, lock_portrait, prepare_handoff,
  publish_preflight, colour_sample, sheet_build, verdict_pack_build,
  loc_census, vn_case_mode. Do not use for SFW game authoring (that is
  meister/lumen).
metadata:
  evidence:
    strength: self-reported
    supporting-families: 0
    maturity: unrated
  origin_lane: ntranch
  content_label: nsfw
allowed-tools: Read Edit Bash
compatibility: >-
  Requires primo with the ardor install of record under /opt/ardor (ardor 0.5.0 of record) and the ardor MCP server; asset QA additionally requires python3 for scripts/asset_report.py.
---

# Ardor — game/app maker, gated

Ardor is NTRanch's authoring MCP server (repo `NTRanch/ardor`, Registry name
`io.github.NTRanch/ardor`): one authoring surface for building adult (18+) games
and apps end to end — project scaffolding, cast/canon, scenes/systems, structured
adult dialogue + reactions, story/levels, content-safety systems, asset
routing/provenance, deterministic playtest QA, release handoffs to 47 verified
channels, and channel credential *references* (never values). Tagline: *Works of
passion for passionate people.* Licensed Apache-2.0.

- **Version of record: 0.5.0, development register** — the deployed /opt specs pair
  (`/opt/ardor/specs/server.json` + `agent-card.json`) both carry 0.5.0 (probed on
  primo, 2026-12-25) and govern; the card's `generatedFrom` names the deployed
  source commit `d2b765f` (gunsmith 0.16.0, 2026-12-24). Superseded: 0.4.0
  (2026-12-21 census), and with it the version-file lag then reported — main's
  `ardor/Cargo.toml` and root `server.json` both read 0.5.0 now (probed 2026-12-25,
  at the deployed commit and at main's tip). (crates.io carries an earlier
  0.1.0 / 1.0.0–1.2.0 line as published history; the next publish follows the dev
  register.)
- **Tool census of record: `ardor/src/contracts.rs`** — the single-source contract
  table (name + description + schema per tool). `server::tool_definitions` projects
  it into `tools/list`; `tools::dispatch` validates argument keys against the same
  table; parity is gated by `ardor/tests/contract_parity.rs`. **170 tools** on the
  live surface (census refreshed 2026-12-25: a `tools/list` probe against the
  installed server returns 170 names, the tool list in primo
  `/opt/ardor/specs/agent-card.json` carries the identical 170, and main's
  `contracts.rs` derives **170 tools / 22 groups** by the repo's own
  `tools/check_tool_census.py` logic — at the deployed commit `d2b765f` and at
  main's tip alike, name-for-name equal to the live surface; there are no
  installed-build extras). The groups are 1–18 plus 7b, 20 (editor sessions),
  21 (localization), and **22 (scene building 3D)** — there is **no group 19**;
  group 22 is live (the 2026-12-19 census's "no group 22" is superseded).
  Superseded figures: the 2026-12-21 census's 169 tools (card) / 167 (main) with
  `sprite_get` + `sprite_register` as installed-build extras — both are group-22
  contracts on main now — and the 2026-12-19 census's 156 tools / 21 groups.
  Read the table, not the notes.
- **Protocol: modern MCP era only (`2026-07-28`)**, rmcp 3.8. Legacy `initialize` is
  refused at the stdio front door with `-32022`. State rides on explicit arguments,
  never on protocol-session affinity. (Probe note, 2026-12-25: `initialize` answers
  `-32022` even when the requested version is the supported `2026-07-28` — the
  error's `supported` list names it; the working probe route is per-request
  `_meta` carrying `io.modelcontextprotocol/protocolVersion` and
  `io.modelcontextprotocol/clientCapabilities`, under which `tools/list` answers
  normally.)
- **Home:** one directory per project plus the studio-level channel-account document.
  Defaults to `$ARDOR_HOME`, else `$HOME/.local/share/ardor`. Run:
  `./target/release/ardor [--home <dir>]` (Rust pin in `rust-toolchain.toml`,
  nightly-2026-09-25).
- **Companion:** the Kotlin `ardor-companion/` re-runs the safety audit, age-gate
  check, deterministic replay, and channel artifact readiness on Android; its replay
  hash matches the server's byte-for-byte. QA module is debug/QA-only and is excluded
  from release artifacts by construction.
- **Boundary:** ardor is an authoring/project-state server — not a runtime, not an
  orchestrator, not a publish certifier. It prepares handoff records; executors
  (butler for itch.io, slipway for Android channels, manual elsewhere) release.

## Write-gate refusal discipline — read first

Every canonical write passes a pure `decide()`-class gate before any mutation: canon
locks, consent coverage, declared-reference checks, and the safety invariants are
enforced there. **A refused write leaves the on-disk project state byte-identical**
(proven by the integration suite) and returns a typed error with a stable code.
Discipline:

- A refusal is final for that payload. Never retry a refused write in altered form to
  sneak past the gate; fix the named cause (missing ruling reference, unresolved
  reference, frozen cell, failed audit) and resubmit honestly.
- Unknown argument keys are refused at dispatch — the contract table is the only key
  set. Do not invent tools or arguments; if a tool is not in `contracts.rs`, it does
  not exist.
- Agents must not invent rulings. Genesis rulings, canon amendments, portrait locks,
  and chain activations all require a recorded ruling reference — an attestation the
  caller supplies, never a value the agent fabricates.

## The 22 groups (from `contracts.rs` on main, matching the /opt card; refreshed 2026-12-25)

| # | Group | Tools |
| --- | --- | --- |
| 1 | Project scaffolding + Genesis | `get_genesis_state`, `record_default_ruling`, `record_clearance_sheet`, `record_denylist`, `create_project`, `get_project`, `list_projects`, `update_project_meta` |
| 2 | Cast and canon + census | `upsert_character`, `get_character`, `list_characters`, `add_canon_rule`, `list_canon`, `check_canon`, `declare_canon_table`, `declare_cast_pair`, `run_canon_census`, `get_canon_census` |
| 3 | Scenes and systems | `declare_flag`, `upsert_scene`, `upsert_dialogue`, `get_node`, `list_nodes`, `upsert_system`, `list_systems`, `upsert_conversation_graph`, `validate_conversation_graph`, `register_scene_command`, `declare_conditional_dialogue`, `upsert_timetable`, `declare_stat_block`, `upsert_schedule`, `declare_minigame`, `declare_threshold_events`, `declare_run_config`, `declare_wave_table`, `declare_card_offer`, `declare_text_table`, `declare_card_table`, `declare_chapter_hand`, `declare_unlock_gate`, `declare_gallery`, `declare_unlock_chain`, `declare_age_gate`, `declare_stage_gate`, `declare_difficulty_table`, `declare_skill_table`, `declare_combo_table`, `declare_buff_table`, `declare_effect_table`, `declare_battle_table`, `declare_enemy_table`, `declare_client_generator`, `declare_settlement`, `declare_scene_table`, `declare_deduction_board`, `declare_gauge_game` |
| 4 | Reaction profiles | `set_reaction_profile`, `preview_reaction`, `bind_reaction_item` |
| 5 | Story, plot, levels | `upsert_arc`, `validate_story`, `upsert_level`, `list_levels`, `generate_playtest`, `declare_timeline`, `declare_skill_tree`, `upsert_quest`, `declare_stage_sequence` |
| 6 | Content and safety | `get_safety`, `set_safety_surface`, `audit_safety` |
| 7 | Asset routing, provenance, keeper chains | `register_asset`, `list_assets`, `record_asset_handoff`, `register_chain`, `list_chains`, `get_chain`, `run_chain_validation`, `intake_session_record`, `activate_chain`, `record_custody_refusal` |
| 7b | Portrait-lock registry | `register_portrait`, `lock_portrait`, `get_portrait_lock`, `list_portrait_locks`, `list_portrait_history` |
| 8 | Playtest and QA | `run_playtest`, `verify_replay`, `add_screenshot_spec`, `record_defect`, `list_defects` |
| 9 | Channel registry + release handoff | `list_channels`, `get_channel`, `prepare_handoff`, `list_handoffs` |
| 10 | Channel credentials and sessions | `register_channel_account`, `list_channel_accounts`, `get_channel_account`, `record_auth_verification`, `credential_status`, `probe_channel_auth`, `publish_preflight` |
| 11 | Colour measurement | `colour_sample`, `colour_drift`, `pupil_screen` |
| 12 | Sheet building + clip verification | `sheet_build`, `clip_verify_freeze`, `clip_verify_bind`, `clip_verify_corpus` |
| 13 | Rig measurement instruments | `rig_bend_battery`, `rig_zone_census`, `rig_measure_bands` |
| 14 | Verdict-pack assembly | `verdict_pack_build` |
| 15 | Paint fill | `paint_fill` |
| 16 | 2D scene checks | `paint_check_gaps`, `paint_check_unpainted`, `paint_check_alpha`, `vector_check_styles` |
| 17 | VN / investigation authoring | `vn_chapter_summary`, `vn_episode_entry`, `vn_branch_flowchart`, `vn_case_mode`, `vn_evidence_present`, `vn_deduction_assemble`, `vn_relationship_define`, `vn_key_phrase_use` |
| 18 | Game-system pattern evaluators | `photo_score_submission`, `exploration_economy_plan`, `race_run_sequence`, `conversion_plan`, `minigame_autoclear` |
| 20 | Editor session brokering | `editor_session_describe`, `editor_session_query`, `editor_session_execute`, `editor_session_undo`, `editor_session_redo`, `editor_session_stack` |
| 21 | Localization | `loc_open`, `loc_intake_cue`, `loc_intake_scan`, `loc_census`, `loc_inventory_import`, `loc_inventory`, `loc_glossary_set`, `loc_glossary_check`, `loc_translate_job`, `loc_job_status`, `loc_job_result`, `loc_translation_set`, `loc_translations_import`, `loc_ocr_image`, `loc_image_pipeline_job`, `loc_artifact_register`, `loc_pack_xunity`, `loc_coverage` |
| 22 | Scene building (3D) | `scene_build_open`, `scene_build_apply`, `scene_build_check`, `scene_build_job`, `scene_build_job_status`, `scene_build_job_result`, `scene_cel_census`, `avatar_transfer`, `sprite_preset_dump`, `sprite_clip_sample`, `sprite_guide_eval`, `sprite_clip_inspect`, `sprite_register`, `sprite_get` |

**No installed-build extras (2026-12-25):** the live surface, the /opt card, and
main's `contracts.rs` are name-for-name identical at 170 — `sprite_get` and
`sprite_register`, which the 2026-12-21 census recorded as installed-build extras
beyond main's table, are group-22 contracts on main now, and 0.5.0's one new tool,
`scene_cel_census` (group 22), landed on main with them: it runs the cel law's §9
value census over a rendered PNG (the cel capability, SK-0702 law, per the deployed
`server.json` versionNote). Superseded (2026-12-19): the paragraph that stood here
called the sprite-motion panel tools, `avatar_transfer`, and the group-22
scene-building tools branch-only and absent from the /opt card and from main — all
are live now (group 22 above).

## Genesis + name clearance (group 1; `docs/GENESIS.md`)

A new project has **seven visible defaults, all `inherited`**. Reading state never
confirms them; the Owner confirms the block or re-rules individual items. The
versioned profile is `ardor/schemas/ntranch-defaults-1.0.json` (values are
`proposal`-marked commissioning proposals — no sibling project's
platform/pricing/connectivity/voice/language answer is adopted). The structural
contract is `ardor/schemas/ardor-genesis-sheet-1.0.schema.json`; the gate of record is
**ardor-genesis-sheet 1.0**. The sheet holds the profile, seven defaults,
candidate/adoption, immutable channel targets, denylist (initially empty), seed
manifest, and decision ledger; the stored `genesis.json` is canonical key-sorted JSON
saved by temp-and-rename.

Workflow:

1. `create_project` — accepts `channel_targets` (unique registry ids). See the
   age-gate invariant below.
2. `get_genesis_state({project})` — sheet/hash, census findings, runs. Incomplete or
   missing legacy state is **REVIEW**, never silently confirmed.
3. `record_default_ruling({project, rulings, ruling_ref})` — `rulings` is 1–7 unique
   `{item, state, value}` objects; `state` is `confirmed` (exact profile value) or
   `re-ruled` (a replacement). One reference can confirm the whole block. Each
   accepted call appends one D-numbered ledger event and one conformance run.
   Accessibility's enabled/ungated invariant **cannot be re-ruled away**.
4. `record_clearance_sheet({project, sheet, ruling_ref, adopt?})` — records the
   name-clearance research (the research procedure itself lives in the external
   name-clearance skill; **no server tool does network research** — evidence grades
   and ruling references are caller attestations; ardor validates consistency and
   retains evidence, not truth). Required legs: `package:crates.io`,
   `namespace:github`, `namespace:mcp`, `storefront:itch_io`, `trademark`, `domain`,
   plus `storefront:<id>` per additional intended target. An inapplicable leg needs an
   evidence-backed scope finding; it cannot simply disappear. Each leg: `id`,
   `finding`, `verified`, `evidence` (nonempty `{url, grade}` array, grade
   `primary`/`secondary`), `owed_steps`, `outcome`. Verdicts and leg outcomes are
   `CLEAR`, `CLEAR WITH NOTES`, or `COLLISION`. Secondary-only evidence cannot be
   marked verified and requires named owed steps; any unverified leg requires owed
   steps; any notes/owed steps force `CLEAR WITH NOTES` unless a collision forces
   `COLLISION`. `adopt` defaults false; true attests an Owner adoption ruling
   (including explicit acceptance of every note). **COLLISION always refuses
   adoption.** A new candidate supersedes the previous pick; every new sheet
   invalidates prior adoption unless adopted with its own ruling. Metadata name
   changes require adoption of that exact candidate; existing project data is not
   retroactively migrated.
5. Completion requires: every default ruled, a consistent complete clearance sheet,
   Owner adoption referencing that exact sheet hash, five hash-pinned seed files (from
   `repo-seed/`; genesis reads/writes check materialized files against the manifest
   hashes — edits are reported as a mismatch, never silently re-baselined), and a
   current conformance artifact. The census re-derives defaults, candidate, clearance,
   and adoption from the ledger; a missing/stale current run reads as REVIEW.

Genesis refusal codes: `genesis_missing`, `genesis_ledger_mismatch`,
`invalid_default_ruling`, `default_value_changed`, `safety_surface_immutable`,
`ruling_ref_required`, `invalid_clearance`, `clearance_evidence_unverified`,
`clearance_verdict_mismatch`, `name_conditional`, `clearance_collision`,
`seed_manifest_mismatch`; census-only findings add `defaults_unconfirmed`,
`genesis_run_mismatch`, `genesis_run_missing_or_stale`.

## Project creation — the age-gate invariant

Group 1 scaffolds projects with the studio conventions in place. **Adult-rated
projects require a non-empty age gate at creation and on every metadata patch**
(`update_project_meta`). There is no create-now-gate-later path: a project that cannot
state its age gate does not get created. Genesis/safety operations remain available
throughout incomplete genesis.

## Cast/canon + canon census (group 2; `docs/CANON-CENSUS.md`)

- Characters are identity records; canon is `lock`/`fact` rules plus versioned cast
  changes. **Conflicting writes are refused unless they carry a recorded amendment.**
- `declare_canon_table` — typed columns (`asset`, `boolean`, `character`, `integer`,
  `string`), one row per fact with a ruling reference, a declared row total, optional
  `required` (every character must appear), per-cell `frozen` marks. Changing or
  unfreezing a frozen cell is refused (`canon_frozen_cell`) unless the write carries an
  amendment with a reason; every redeclaration bumps the table version and appends a
  `table_history` entry.
- `declare_cast_pair` — a foreign cast's members with declared descriptor fields, a
  source reference, and optionally the Owner's overlap threshold in per-mille with its
  ruling ref.
- `record_denylist` (group 1 genesis state) — replaces the whole denylist (studio
  names, real persons, real projects) as one ledger entry; Owner ruling reference
  required; ≤1024 terms, no blank or fold-duplicate terms.
- **The census** — `run_canon_census` (records a conformance run) / `get_canon_census`
  (read-only status). Gate of record: **canon-census 1.0**. It is a pure function of
  canon state and reports: counts per table vs declared totals (`count_mismatch`);
  orphans both directions (`canon_orphan`); differentiation per pair — folded name
  equality is a collision outright, descriptor overlap is integer per-mille Jaccard
  over folded `field=value` tokens, judged against a recorded threshold or reported
  for the Owner's ruling (`differentiation_collision`, `differentiation_unruled`); and
  a sanitization sweep of shippable text against the denylist, hits listed by
  document/record/JSON pointer (`sanitization_hit`). **Safety documents are never
  swept, read, or gated — the census does not touch group 6.**
- **Verified means:** the latest run's input hash equals the current canon state's
  hash, the run re-derives exactly, and its verdict is `VERIFIED`. Any canon write
  after the run makes it stale. Downstream gates call this check and refuse with
  `canon_unverified`, `census_stale`, `census_run_mismatch`, or the run's own finding
  code. An unruled denylist is the finding `denylist_unruled`, never an empty sweep.
  Re-run the census after any canon change before trusting a downstream gate.

## Scenes, dialogue, safety (groups 3–6)

- **Scenes/systems (3):** dialogue/scene graphs, flags, schedules, progression DAGs,
  economies, state machines, minigame definitions, conversation graphs
  (`upsert_conversation_graph` / `validate_conversation_graph`,
  `register_scene_command`), and the large `declare_*` family of authored tables and
  gates (battle/enemy/effect/buff/combo/skill/card/scene/text tables, stat blocks,
  timelines' stage gates and sequences, unlock gates/chains, galleries, age gates,
  deduction boards, gauge games, client generators, settlements). **References must
  resolve or the write is refused.**
- **Dialogue/reactions (4):** adult dialogue as structured game data — sex actions,
  character reactions, consent and safety state, participant roles, prerequisites,
  intensity, continuity effects, branching, and animation/voice/sound/haptic cues.
  Per-character reaction profiles (`set_reaction_profile`) drive a deterministic
  preview (`preview_reaction`).
- **Story/levels (5):** arcs, beats, quests, character and relationship progression,
  branching endings, encounters, level composition with triggers and progression
  gates, plus deterministic playtest generation from the authored graph
  (`generate_playtest`). Playtest/QA (group 8) replays deterministically: SplitMix64
  walk, SHA-256 over the canonical run record (`run_playtest`, `verify_replay`).
- **Safety (6) — a managed invariant:** stop, safeword, accessibility, aftercare, and
  Purge surfaces are scaffolded **enabled and ungated**, and the write gate refuses to
  disable a surface or to progression-gate one, however deeply nested the payload
  (`safety_surface_immutable`). Includes content tags, rating metadata, and age-gate
  patterns. Run `audit_safety` before any handoff — `prepare_handoff` gates on it.

## Assets, portrait-lock + keeper chains (groups 7, 7b)

- **Assets (7):** intake, hash, provenance, lane stamp (`origin_lane` +
  `content_label` from birth; **unlabelled assets are refused**), and routing records
  (`register_asset`, `record_asset_handoff`). Specialist work stays with its owner
  (lumen for sprite-to-3D, torori for audio, ache for haptics, neemu for screened
  corpus work); ardor records handoffs, it does not re-implement domains. Sprite
  part-rig animation stays with torogao's PartRig family (the `game-2d-build-partrig`
  skill: named parts, sparse phase keys, frozen `sprite-part/1`, `import-partrig` from
  recovered pose data) — a PartRig clip registers as asset kind `sprite` with its
  chain like any other sprite asset; ardor does not author part-rig clips by hand, and
  a part-rig title is not censused through an engine's skeleton/sprite-animation
  surface (Maji_Iki landing, 2026-12-19: the source's pose data lived in its own data
  classes while the engine's 2D Animation/IK stack was entirely unused).
- **Portrait-lock registry (7b)** — the only correct route for portrait governance now
  (keeper portrait governs is estate law; the hand-run MoonDeep registries were
  migrated into it): `register_portrait` registers a frame in the
  `portrait-registry/1` registry — its SHA-256 is **recomputed from its bytes on disk,
  never taken from the caller**; `lock_portrait` locks a registered portrait as a
  character's frame of record (by portrait id or path) and **requires the Owner ruling
  that sets the lock** (a ruling object); `get_portrait_lock`, `list_portrait_locks`,
  `list_portrait_history` read the registry and its history. Never hand-maintain a
  portrait registry in a spreadsheet or lane record when this group exists.
- **Keeper chains (7; `docs/KEEPER-CHAINS.md`, keeper-chain 1.0)** — ardor holds the
  chain of record for every shipped asset: canon references it was generated against,
  exact prompt pair, model checkpoint + hash, conditioning, seed, finish operations in
  order (each may carry a `region`), final-file SHA-256, verdict + ruling reference.
  Asset kinds: `sprite`, `model3d`, `audio`, `haptic`, `text`, `build`, `other`.
  Registration input never carries server-managed fields; unknown fields are refused.
  Every chain carries a typed session-record state — `absent-unverified` at manual
  intake, `present-unverified` once a `torogao-scene-record/1` record is intaken,
  exactly `{state: verified, format: "torogao-scene-record/1", record_sha256}` once
  activated; the field is never absent and never free-form. Verbs: `register_chain`,
  `list_chains`, `get_chain`, `run_chain_validation`, `intake_session_record`,
  `activate_chain`, `record_custody_refusal`. Activation is ardor-side (no Torogao code
  is linked/spawned/consulted) and passes four legs: (a) the held session record
  validates whole against the `torogao-scene-record/1` schema; (b) the recipe's
  `conditioning_sha256` equals the SHA-256 ardor *derives* from the conditioning it
  holds (a transcribed hash is never compared against itself); (c) the chain's
  final-file SHA-256 equals the registered asset's SHA-256; (d) the custody map is
  well-formed — custody refusals Torogao issued are recorded verbatim and no ardor verb
  overrides a custody freeze. Any leg failing is a typed refusal
  (`record_schema_invalid`, `chain_hash_mismatch`, `chain_incomplete`,
  `chain_already_active`) and the chain stays in manual-intake form. Re-registering an
  active chain against a different final-file hash, or intaking a new session record
  over an active chain, returns it to manual-intake form — verification is earned
  against specific bytes and does not carry over. Honest limits: canon-reference and
  checkpoint hashes are shape-checked, not byte-checked (ardor holds neither the canon
  images nor the checkpoint bytes); finish operations are recorded, not replayed.

## Torogao frozen dialogue / scene surfaces (Hypnosis Master, 2026-12-19)

Torogao gained two frozen format families in the Hypnosis Master build (both gated; see
`ai-mcp-mcp-skill-over-mcp-async-drive-torogao`): `torogao-dialogue/1` (256 graphs /
3,327 nodes frozen) and `torogao-scene-spec/1` (17/17 scenes; transitions re-derived
from the fathom HM-T2 AnimatorController census). Ardor's routing for them:

- Groups 3–4 treat torogao's frozen dialogue graphs and scene specs as structured game
  data whose references must resolve or the write is refused — the same law ardor
  already applies to its own graphs. The surfaces themselves stay torogao's (ardor
  records handoffs, it does not re-implement domains).
- Deterministic playtest generation (group 5) extends to dialogue-graph traversals.
- A scoped brief (HM-P4-ardor, filed in the Hypnosis Master consolidation manifest, not
  dispatched) scopes extending group-12 verification to recompute freeze hashes for the
  dialogue-graph and scene-spec families against their own canonical forms, with
  per-artefact family attribution and no silent skips.
- Assembled-part character manifests (G6) do **not** register as a generalised asset
  family: S3's assembler stayed title-scoped at close (see the consolidation manifest's
  G6 evaluation), so no ardor asset routing for character assembly is claimed until a
  second assembled-character title generalises it.

## Plate-stack stages (Pure Onyx study, 2026-12-04)
> A 2.5D stage may be authored as `plate-stack/1`: an ordered stack of painted plates (sky / haze / background sequence / playing-field / foreground silhouette) at fixed parallax depths around the 3D play plane, per the format of record at hatch `~/workspace/pure-onyx-level-art-20261204/PLATE-STACK-FORMAT.md` (proof: A1-RECORD.md in the same home — parallax, coverage, grade, and determinism gates all measured; spec amendments A–C were produced by the proof build). Estate deviations from the reference title bind: plates ≤8192 px wide, block compression + per-layer mip policy, no uncompressed 74–404 MB stage budgets, play plane stays lean. Reference material is mechanism-only (BASEDKICK): no reference-title asset, clip, or data enters an estate build.

## Asset production (manifest + hero-target + scripted QA gate)

Producing a family of assets for a project follows six steps, in order; skipping ahead
is how unlicensed, unchecked families ship.

1. **Inspect first.** Census the project's existing assets and the target surface's
   technical frame — formats, size budgets, rig and texture constraints — before
   producing anything.
2. **Lock the technical frame.** Formats, budgets, and naming are fixed in writing
   before production; a change to any of them re-opens step 1.
3. **Asset manifest.** Every planned asset gets a manifest entry in
   `assets/asset-manifest.json` before it is produced. The manifest is a JSON object
   whose header names the family contact sheet (`contact_sheet`) and whose `assets`
   array carries one entry per asset with this shape: `id`, `kind`, `source` (the
   route of record the asset came by), `licence`, `provenance`, `approval_state`, and
   `technical_checks_passed` (false until step 6 passes).
4. **Hero target first.** Produce ONE hero asset to full standard and get it approved
   before producing its family. Families are never produced ahead of their hero.
5. **Deterministic normalisation.** Family members are normalised by scripted,
   re-runnable transforms — same input, same output — never by hand-tweaks that exist
   only in a session.
6. **Scripted QA gate.** Run `scripts/asset_report.py <project_dir>` (sha256: f2cce5c69179f90140a58dd466b10e3bbeeaaf9df28cd895e1dd2c0c2ab0436b; stdlib only; it
   reads `<project_dir>/assets/asset-manifest.json`, or a manifest path given
   directly). It fails non-zero unless every entry has source + licence recorded,
   every entry's `technical_checks_passed` is true, and the contact-sheet file named
   in the manifest header exists — and the contact sheet must also have been built and
   looked at. The gate's exit code is the verdict; a green claim without the run is
   not a pass.

Attribution: the six-step structure is adapted from
gamedev-skills/awesome-gamedev-agent-skills (Apache-2.0, HEAD 38c4a026),
`skills/disciplines/create-game-assets/SKILL.md`; all wording here is estate-fresh.

For Godot/Bevy headless-capture recipes and silent-failure traps, see the
game-engine-capture-traps skill.

## Media-instrument groups 11–16 — use the tools, not the kits

Groups 11–16 are the game-lessons-to-MCP landings. They **replaced the hand kits**
(ardor-sheet, ardor-verify and the per-lane scripts): route this work through the ardor
tools and do not run the superseded kit scripts.

- **11 Colour measurement (M-2), read-only:** `colour_sample` (background corner RGB,
  per-region patch HSV by the judged-picks method, iris annulus readings),
  `colour_drift` (signed drift between a judged base frame and a candidate: d_hue
  wrapped to [-180, 180), d_sat, d_val, iris drift), `pupil_screen` (glowing-pupil
  screen: per-eye pupil-disc median V and dark-core fraction; verdict GLOWING iff every
  eye passes).
- **12 Sheet building + clip verification:** `sheet_build` builds a contact sheet from
  panel stills, every panel under a caption band naming it and its Rule-9 class
  (fixture/construction/finished/candidate); `clip_verify_freeze` recomputes frozen
  clips' freeze hashes against the recorded `freeze.sha256` (canonical form is
  torogao-format's h0 canonicalisation); `clip_verify_bind` pixel-diffs bind reports'
  twin and loop-closure frames; `clip_verify_corpus` runs the full corpus sweep (freeze
  over every `.json` plus bind over every `bind_report.json`).
- **13 Rig measurement (M-6):** `rig_bend_battery` (A10.1 bend battery + Step 0
  measures on an exported GLB, run under the official Blender build; skeletal
  instrument primary), `rig_zone_census` (face-zone and structural census of a
  `.glb`/`.blend`, optional pair for the A10.2 one-body proof), `rig_measure_bands`
  (torso band circumferences at the artefact's true section rows).
- **14 Verdict packs (M-7):** `verdict_pack_build` assembles a D-629 verdict pack into
  `out_dir` — `PACK.md` with the SHOULD-be-seen statement, the one-sentence stakes
  line, and one section per item.
- **15 Paint fill (OpenToonz §2.4):** `paint_fill` flood-fills line art with a gap
  census (writes one output PNG; a pixel is a barrier when alpha ≥ 128 and integer
  luminance ≤ `barrier_max_luminance`).
- **16 2D scene checks (OpenToonz §2.13):** `paint_check_gaps`,
  `paint_check_unpainted`, `paint_check_alpha` are the read-only paint checks (gaps,
  unpainted enclosed regions, stray/partial alpha counted exactly with coordinates);
  `vector_check_styles` censuses every stroke's style binding in a
  `lumen-vector-level/1` document against the palette the level declares.

## Groups 17, 18, 20, 21 — the surfaces past the old table

- **17 VN / investigation authoring:** generalized visual-novel and investigation
  mechanisms — chapter summaries and episode entries, branch flowcharts, case mode,
  evidence presentation, deduction assembly, relationship definitions, key-phrase use
  (`vn_*`).
- **18 Game-system pattern evaluators (read-only):** generalized pattern checks over
  authored game systems — photo scoring, exploration economy, race sequences,
  conversion plans, minigame autoclear (`photo_score_submission`,
  `exploration_economy_plan`, `race_run_sequence`, `conversion_plan`,
  `minigame_autoclear`).
- **20 Editor session brokering:** describe, query, execute, undo, redo, and inspect
  the stack of an editor session (`editor_session_*`). This is the surface where an
  editor command stack is observable from ardor.
- **21 Localization:** server-held localization workspaces — open a workspace, intake
  cues (text and scan), census, inventory import/read, glossary set/check, translation
  jobs with status/result polling, translation set/import, OCR and image-pipeline jobs,
  artifact registration, XUnity packing, and coverage (`loc_*`).

## Release handoff + channel credentials (groups 9–10)

- **Channels:** a registry of **47** English-language adult distribution, asset, and
  service channels, each verified live at build time, in six sections (distribution,
  own-storefront payment rail, adult assets, SFW-only assets, services, SFW-only
  services). Browse with `list_channels` / `get_channel`.
- **Handoff:** `prepare_handoff` is gated — it refuses when the channel is unknown or
  flagged, artifacts are missing or lack SHA-256 digests, **no verified channel account
  exists** (group 10), or **the safety audit fails**. Ardor prepares the record; the
  channel's executor performs the release. `list_handoffs` reads them back.
- **Credential references — never values:** group 10 records hold the channel, account
  identity, credential kind, where the value lives (a `pass` path or a Secure Vault
  entry), scopes, expiry, and verification attestations (`register_channel_account`,
  `record_auth_verification`, `credential_status`, `probe_channel_auth`). The two
  refusals a skill exists to pre-empt:
  - `secret_value_refused` — a secret-shaped payload was offered where a reference
    belongs. Never paste a token, password, or key into any ardor call; register the
    *path/entry* instead.
  - `auth_kind_mismatch` — an invented token flow for a portal-only channel. Match the
    credential kind to how the channel actually authenticates; do not fabricate an API
    flow the channel does not have.
- **Preflight:** `publish_preflight` refuses handoffs whose channel auth is missing or
  unverified. Run it before handing a release to its executor; a preflight refusal is
  fixed by registering/verifying the account, never by bypassing.

## Build and test (development)

Work in the repo's `ardor/` directory:

```sh
cargo build --release        # the ardor binary
cargo test                   # incl. tests/contract_parity.rs
```

The contract-parity gate is the surface's guard: if a change touches a tool name,
description, or schema, it belongs in `src/contracts.rs` alone — the advertised and
enforced surfaces both derive from it, and the gate fails on any drift.

## Install of record (/opt) — re-verified 2026-12-25

The surface of record is the /opt install on primo: `/opt/ardor/bin/ardor` (sha256
`05a3e88084ded6bf3bfe5848cc4c55daee062d0b10de45dce80b22386918617d`, binary dated
2026-12-24), version 0.5.0. The binary takes no `--version` flag (it answers "unknown
argument" — re-probed 2026-12-25); the version of record comes from the specs pair.
**170 tools / 22 groups** — a live `tools/list` probe against the installed server
returns 170 names; the tool list in `/opt/ardor/specs/agent-card.json` carries the
identical 170, and main's `contracts.rs` derives all 170 of them in 22 groups (at the
deployed commit `d2b765f`, which the card's `generatedFrom` names, and at main's tip).
Superseded (2026-12-21 verification): sha256 `8df6611d…`, binary dated 2026-12-21,
version 0.4.0, 169 tools / 22 groups with main deriving 167. The /opt pair's metadata
is current, not stale: `server.json` carries the 0.5.0 `versionNote` and the card
carries `generatedFrom` (gunsmith 0.16.0, 2026-12-24, sourceCommit `d2b765f`).
Companion binaries: `/opt/ardor/tools/ardor-tui`, `/opt/ardor/tools/ardor-cine`.
Registry pair: `/opt/ardor/specs/server.json` + `/opt/ardor/specs/agent-card.json`
(Ardor / 0.5.0 / io.github.NTRanch/ardor). Ardor ships no config artefacts;
`/opt/ardor/config/` stands empty by design.

## Guardrails

- **Preconditions:** the write-gate refusal discipline section is read first; the project's canon state is censused before any write that depends on it.
- **Forbidden:** routing around a write-gate refusal; creating a project that fails the age-gate invariant; registering or locking a portrait outside the keeper-chain discipline; publishing past a failed publish_preflight.
- **Stop conditions:** any gate refuses (write gate, age gate, preflight) — stop, record the refusal verbatim, and do not rephrase the request to slip the gate.
- **Owner escalation:** channel credentials, publication, and any change to a locked keeper are the Owner's acts.

## Outputs

- **Artefacts:** project artefacts in the ardor project home (genesis sheet, canon census, scenes, dialogue), the asset manifest with its contact sheet, and handoff packages from prepare_handoff.
- **Homes:** the ardor project home of record on primo; published artefacts only through the publish route of record.
- **Formats:** the server's structured results and schema'd JSON (ardor-genesis-sheet 1.0, ntranch-defaults 1.0) for machine consumers; Markdown censuses for human readers.
- **Verification:** the scripted QA gate — scripts/asset_report.py (sha256 pinned where this skill cites it) — plus the server's own gate verdicts, run and quoted.
- **Failure output:** the gate's refusal or the QA gate's non-zero exit with its findings — never a green claim without the run.
