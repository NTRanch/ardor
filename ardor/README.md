# Ardor

**Works of passion for passionate people.**

Ardor is NTRanch's game/app maker MCP server: one authoring surface for
building adult (18+) games and apps end to end — project scaffolding,
cast and canon, scenes and systems, kink-legitimate dialogue as
structured data, story and levels, content-safety systems, asset
routing, deterministic playtest QA, release handoffs to 47 verified
distribution/service channels, and channel credential *references*
(never values).

- MCP Registry name: `mcp-name: io.github.NTRanch/ardor`
- Source: https://github.com/NTRanch/ardor
- License: Apache-2.0

## Protocol era: modern only (2026-07-28)

Ardor is built on [rmcp](https://crates.io/crates/rmcp) 3.8 and serves
the modern MCP era only. Sessions open with `server/discover`; there is
no legacy `initialize` handshake. Legacy contact is refused at the
stdio front door with the typed `-32022` unsupported-version error
naming `2026-07-28` as the one supported version. State rides on
explicit arguments, never on protocol-session affinity.


## The thirty-one tool groups (205 tools)

The census of record is the contract table in
`src/contracts.rs`: one table drives both the advertised
`tools/list` surface and dispatch validation, and the
`contract_parity` test pins the two together. The counts
above are derived from that table — re-derive them with
`tools/check_tool_census.py` (repo root) rather than
updating them by hand.

1. **Project scaffolding** — create/inspect projects with the studio
   conventions in place. Adult-rated projects require a non-empty age
   gate at creation and on every metadata patch. Genesis adds
   `record_default_ruling`, `get_genesis_state`, and `record_clearance_sheet`;
   see [the Genesis contract](../docs/GENESIS.md).
2. **Cast and canon** — character identity records, canon `lock`/`fact`
   rules, and versioned cast changes. Conflicting writes are refused
   unless they carry a recorded amendment.
3. **Scenes and systems** — dialogue/scene graphs, flags, schedules,
   progression DAGs, economies, state machines, minigame definitions.
   References must resolve or the write is refused.
4. **Dialogue and reactions** — adult dialogue as structured game
   data: sex actions, character reactions, consent and safety state,
   participant roles, prerequisites, intensity, continuity effects,
   branching, and animation/voice/sound/haptic cues. Per-character
   reaction profiles drive a deterministic preview.
5. **Story, plot, and levels** — arcs, beats, quests, character and
   relationship progression, branching endings, encounters, and level
   composition with triggers and progression gates, plus deterministic
   playtest generation from the authored graph.
6. **Content and safety systems** — stop, safeword, accessibility,
   aftercare, and Purge surfaces are scaffolded **enabled and
   ungated**, and that is a managed invariant: the write gate refuses
   to disable a surface or to progression-gate one, however deeply
   nested the payload. Includes content tags, rating metadata, and
   age-gate patterns.
7. **Asset routing and provenance** — intake, hash, provenance,
   lane stamp (`origin_lane` + `content_label` from birth;
   unlabelled assets are refused), and routing records. Specialist work stays with its owner (lumen for
   sprite-to-3D, torori for audio, ache for haptics, neemu for
   screened corpus work); Ardor records handoffs, it does not
   re-implement domains.
7b. **Portrait-lock registry** — register portrait frames
   by SHA-256, lock a character's frame of record through
   the gate, and read lock state, the lock manifest, and
   full portrait history (`register_portrait`,
   `lock_portrait`, `get_portrait_lock`,
   `list_portrait_locks`, `list_portrait_history`).
8. **Playtest and QA** — scripted playthrough definitions,
   deterministic replay/hash verification (SplitMix64 walk, SHA-256
   over the canonical run record), screenshot specifications, and
   defect records tied to authored project state.
9. **Build and release handoff** — a channel-target registry of 47
   English-language adult distribution, asset, and service channels,
   each verified live at build time and organised in six sections
   (distribution, own-storefront payment rail, adult assets, SFW-only
   assets, services, SFW-only services). `prepare_handoff` is gated:
   the safety audit must pass and a verified channel account must
   exist. Ardor prepares records; executors (butler for itch.io,
   slipway for Android channels, manual elsewhere) perform releases.
   Packaging pattern (adopted knowledge, no tool): a title's
   downloadable content ships as separable catalog groups in the
   addressables style — a base group every install carries, an
   adult group, an adult-scenes group, and per-DLC groups — so a
   handoff can name exactly which groups a channel build includes
   and a channel that refuses a group never blocks the rest. The
   handoff record's artifact list is where the group split is
   stated; `prepare_handoff` itself stays group-agnostic.
17. **VN and investigation authoring** — generalized VN/investigation
   mechanisms (AGW phase-3): chapter-end decision summaries,
   episode-entry starts with route-state defaults, branching
   flowcharts with missed-branch display and chapter replay, dual
   Story/Detective solve modes, evidence-presentation interrogation
   with threshold gating, tripartite clue-linking deduction
   assembly, relationship-definition framing, and key-phrase
   inventory. Pure and deterministic; malformed input is refused
   (`vn_refused`), defects in authored data return a fail verdict.
10. **Channel credentials and sessions** — credential **references
    and status, never values**. Records hold the channel, account
    identity, credential kind, where the value lives (a `pass` path
    or a Secure Vault entry), scopes, expiry, and verification
    attestations. Secret-shaped payloads are refused by scan
    (`secret_value_refused`); invented token flows for portal-only
    channels are refused by kind (`auth_kind_mismatch`); publish
    preflight refuses handoffs whose channel auth is missing or
    unverified.

11. **Colour measurement** — read-only patch-region HSV
   sampling of frames, signed colour drift between a judged
   base frame and a candidate, and the glowing-pupil screen
   (`colour_sample`, `colour_drift`, `pupil_screen`).
12. **Sheet building and clip verification** — contact
   sheets from panel stills with Rule-9 caption bands, and
   clip verification: freeze-hash recomputation, bind-report
   verification, and the full clip corpus sweep
   (`sheet_build`, `clip_verify_freeze`, `clip_verify_bind`,
   `clip_verify_corpus`, `clip_verify_faceparams` — the last
   verifies estate-faceparams/1 extended takes: header groups,
   frame `g` channels, and gesture events against GROUP_SPEC).
13. **Rig measurement instruments** — the A10.1 bend
   battery with Step 0 measures, face-zone and structural
   census, and torso band circumferences at true section
   rows (`rig_bend_battery`, `rig_zone_census`,
   `rig_measure_bands`).
14. **Verdict-pack assembly** — PACK.md in the D-629
   format: the SHOULD-be-seen statement, the one-sentence
   stakes line, and per-item frames with decision regions
   (`verdict_pack_build`).
15. **Paint fill and gap census** — flood-fill of line art
   where a line pixel is a barrier by alpha/brightness rule;
   enclosed regions are filled and gaps counted exactly
   (`paint_fill`).
16. **2D scene checks** — read-only checks over paint
   documents and images: line-layer gaps, unpainted regions,
   stray alpha, and style-reference checks over
   lumen-vector-level/1 documents (`paint_check_gaps`,
   `paint_check_unpainted`, `paint_check_alpha`,
   `vector_check_styles`).
18. **Game-system patterns** — read-only generalized
   game-system pattern evaluators (AGW phase-3):
   photography scoring with encyclopaedia submission, the
   exploration-economy gating loop, a race resolved as a
   timed choice sequence with a betting side-economy,
   two-phase resource conversion, and the minigame
   auto-clear-at-best-record anti-grind rule
   (`photo_score_submission`, `exploration_economy_plan`,
   `race_run_sequence`, `conversion_plan`,
   `minigame_autoclear`).

21. **Localization** — server-held workspaces over a game
   build root: the fathom-cue intake (idempotent, census-
   pending, never auto-starting), the filesystem carrier
   census, the string inventory with carrier/scope tags, the
   locked glossary, translation and image-pipeline jobs on
   the MCP Tasks store via configured LOCAL engine commands
   only (http(s) endpoints are refused at config load),
   OCR with its UNVERIFIED hallucination gate, the artifact
   ledger, XUnity pack assembly (reviewed by default, live
   MT off), and coverage verification with template-integrity
   defects (`loc_open`, `loc_intake_cue`, `loc_census`,
   `loc_inventory_import`, `loc_inventory`,
   `loc_glossary_set`, `loc_glossary_check`,
   `loc_translate_job`, `loc_job_status`, `loc_job_result`,
   `loc_translation_set`, `loc_translations_import`,
   `loc_ocr_image`, `loc_image_pipeline_job`,
   `loc_artifact_register`, `loc_pack_xunity`,
   `loc_coverage`).

22. **Scene building (3D)** — server-held `scene-3d/1`
   documents (torogao's hierarchical scene format: piece /
   character / light / camera / anchor nodes under one
   active camera): open or instantiate a shipped scaffold
   (`staging-lounge`, `tutorial-overlay`, `cel-stage` in
   `ardor/scaffolds/`, with `ardor-build-config/1`
   instantiation configs), apply named edits as data
   (validated before commit), fail-closed document checks
   with structured findings, and Tasks-backed build jobs
   whose `render_still` step runs a configured local
   renderer command and degrades honestly in-band when
   none is configured. Ardor builds the document; it does
   not render (`scene_build_open`, `scene_build_apply`,
   `scene_build_check`, `scene_build_job`,
   `scene_build_job_status`, `scene_build_job_result`).
   The group also carries the cel capability (SK-0702
   law): a material may carry the frozen cel spec
   (`cel: {base, steps, thresholds, gain, ratios,
   outline}`) as data, `validate()` enforces the law as
   named findings, the `cel-stage` scaffold authors a
   law-abiding cel scene (single key, three cel
   materials, hull-outlined subjects), and
   `scene_cel_census` runs the §9 value census over a
   rendered PNG against the scene's declared cel
   materials.
   The group also carries avatar hierarchy transfer
   (`avatar_transfer`), the maker console's sprite-motion
   panel (`sprite_preset_dump`, `sprite_clip_sample`,
   `sprite_guide_eval`, `sprite_clip_inspect`), and the
   DESIGN §7 sprite-motion registry (`sprite_register`,
   `sprite_get` — registrations persisted on the project
   spine through the decide() gate; the NSFW-lane home of
   the §7 manifest, the counterpart of meister's SFW-side
   registry).

23. **Shot planning** — the anime production workflow
   spine as server-held production documents: nine steps
   with gates after steps 3, 4, and 5; identity blocks
   (6 lines + 5 palette colours) carried byte-identical
   into every step; the step-3 shot table over the three
   estate motion routes only (a foreign route is refused
   `NoRouteForShot`), with hold spans checked
   arithmetically against `round(seconds x fps)`; and the
   step-9 review loop — approval only at round >= 3 with
   zero Fail and zero NotRun checklist items
   (`shotplan_create`, `shotplan_shots_set`,
   `shotplan_step_advance`, `shotplan_review`).
   Production workflow adapted from anime-studio by
   seeconever (MIT).

24. **Character production** — the coordination graph
   beside the shot branch, as server-held production
   documents: four specialist branches (head, body, hair,
   garments) accepting proposals in parallel, one writer
   at a time (a second writer is refused `writer_conflict`,
   by name), per-branch submission and review only with
   matched comparison evidence attached (refused
   `comparison_evidence_required` without it), approval
   only through the review tool, and resume from the saved
   run reproducing the graph exactly
   (`production_create`, `production_branch_submit`,
   `production_review`, `production_resume`).

25. **Sprite pipeline sync** — the export → register →
   re-sync loop over assembled sprite sets, as host file
   tools: a readiness check over the assembler's manifest
   and sheet (hashes and dimensions verified, failures
   named), registration into a project under
   `sprites/<set_id>/` with the registry
   (`ardor-sprite-registry/1`) as the record, and re-sync
   on revision — changed files only, hash-verified copies,
   recorded stale files removed, an identical source a
   byte-exact no-op (`sprite_set_check`,
   `sprite_set_register`, `sprite_set_resync`).
26. **Animation-effect authoring** — the effect documents of
   record: torogao-jiggle/1 paramblocks, game3d staging steps,
   segments camera shake, torogao-particles/1 specs, and the
   torogao-postfx cue stack, each validated rule-for-rule
   against its loader (`fx_jiggle_author`, `fx_staging_author`,
   `fx_shake_author`, `fx_particles_author`, `fx_postfx_author`).
27. **Param-inject drive profiles** — the authoring leg of
   param-inject/1: plugin manifests, capability grants, and
   custom parameter definitions validated against the spec
   registry (the fixed estate-faceparams/1 built-ins, the
   300/100 caps), plus declared injection samples
   (`drive_profile_author`, `drive_profile_validate`).
28. **OpenSeeFace face-parameter takes** — the OpenSeeFace
   protocol source for estate-faceparams/1 takes (item 2).
29. **Slide mode** — slide-deck validation and running over
   the bounded prioritised speak queue, plus the aituber
   emotion-tag crosswalk (item 10).
30. **Estate-rig authoring** — the iki fold-in's authoring leg
   over the in-tree `ardor-rig` crate: the `estate-rig/1`
   format (types, fail-fast path-qualified validator, writer),
   the deterministic pixel-measurement auto-rigger over
   role-named PNG layers (sumus C1 `layersplit/1`'s output
   shape), and the deterministic CPU driven render for pose
   gates. No image-generation leg, no hosted/paid leg
   (`estate_rig_validate`, `estate_rig_describe`,
   `estate_rig_measure_layers`, `estate_rig_auto_from_layers`,
   `estate_rig_render_poses`, `estate_rig_probe`).

## The write gate

Every canonical write runs through a pure `decide()` gate before any
mutation: canon locks, consent coverage, declared-reference checks,
and the safety invariants are enforced there, and a refused write
leaves the on-disk project state byte-identical (proven by the
integration suite). Refusals are typed errors with stable codes.

## Build and run

Requires the estate Rust pin (see `rust-toolchain.toml`,
nightly-2026-09-25).

```sh
cargo build --release
./target/release/ardor [--home <dir>]
```

The server speaks MCP over stdio. Its home directory holds one
directory per authored project plus the studio-level channel-account
document. The home defaults to `$ARDOR_HOME`, else
`$HOME/.local/share/ardor`.

## Companion

The Kotlin companion (`ardor-companion/` in the source repository)
provides a modern-era MCP client for host-side drivers and an
embeddable Android QA library that re-runs the safety audit, age-gate
check, deterministic replay, and channel artifact readiness on-device.
Its replay hash matches the server's byte-for-byte. The QA module is
debug/QA-only and is excluded from release artifacts by construction.

## Boundaries

Ardor is an authoring and project-state server. It is not a runtime
or orchestrator, not a live session host, and not a publish
certifier: release gates stay owned by the publish skills and their
executors.
