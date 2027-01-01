# Skill Card: ai-mcp-mcp-skill-over-mcp-async-operate-ardor

## Description: Operate/develop ardor, NTRanch's game/app maker MCP server (170 tools, 22 contract groups, 0.5.0 — census refreshed 2026-12-25 from a live tools/list probe of the installed server, the /opt agent-card list identical; main's src/contracts.rs derives all 170): new projects, Genesis defaults and name clearance, project creation with the age-gate invariant, cast and canon, canon census, scenes, dialogue and safety surfaces, portrait-lock registration, keeper-chain registry ops, media-instrument groups 11-16 (colour, sheet, clip verify, rig, verdict pack, paint, vector), VN/investigation group 17, game-system pattern evaluators group 18, editor-session brokering group 20, localization group 21, release handoff to 47 channels, and channel credential references. Use for any ardor tool call, any new NTRanch title's scaffolding, or any refusal from its write gate (secret_value_refused, auth_kind_mismatch, canon_unverified, census_stale). Trigger keywords: ardor, create_project, record_default_ruling, record_clearance_sheet, run_canon_census, register_portrait, lock_portrait, register_chain, prepare_handoff, publish_preflight, colour_sample, sheet_build, verdict_pack_build, loc_census, editor_session_execute, vn_case_mode, declare_battle_table.

This skill is ready for use within the Owner's estate.

## Owner — the Owner

### License/Terms of Use: Apache-2.0

## Use Case: Operate ardor's authoring surface end to end — scaffolding NTRanch titles under the Genesis/name-clearance discipline, holding cast/canon behind the census gate, routing assets and portrait locks, and preparing gated release handoffs — without ever tripping the write gate's refusal discipline or recording a credential value.

## Requirements / Dependencies:

- The installed ardor server on primo at /opt/ardor/bin/ardor (0.5.0, 170 tools), or a repo build from NTRanch/ardor
- Caller-supplied ruling references for Genesis rulings, canon amendments, portrait locks, and chain activations — agents never fabricate them
- references/census-of-record.md in this skill for the live tool census and its provenance
- scripts/asset_report.py in this skill for the asset-production QA gate

**Requires API Key or External Credential:** No

**Credential Type(s):** [None identified] — ardor records channel credential *references* (pass paths / Secure Vault entries), never values

## Known Risks and Mitigations:

**Risk:** A refused write retried in altered form to sneak past the gate corrupts the canon/safety invariants the gate exists to hold

**Mitigation:** A refusal is final for that payload; fix the named cause (missing ruling reference, unresolved reference, frozen cell, failed audit) and resubmit honestly

**Risk:** A secret pasted into a channel-account record lands a live credential in project state

**Mitigation:** Group 10 records hold references only; a secret-shaped payload is refused with secret_value_refused — register the pass/Vault path instead

**Risk:** Stale census prose (138 / 95 tools, the /opt server.json's 138-tool note, branch-only sprite-panel and avatar tools) steers an operator to tools the installed server does not offer

**Mitigation:** The census of record is the live tools/list of the installed server matched against the /opt agent-card list and main's contracts.rs (170 tools, identical in all three, across 22 groups, refreshed 2026-12-25); there are no installed-build names beyond main

## Reference(s):

- [references/census-of-record.md](references/census-of-record.md)
- SKILL.md: 'Write-gate refusal discipline — read first', 'The 22 groups (from `contracts.rs` on main, matching the /opt card; refreshed 2026-12-25)', 'Install of record (/opt) — re-verified 2026-12-25'

## Skill Output:

**Output Type(s):** ardor tool calls against project state, Genesis/clearance ledger records, canon-census runs, asset and portrait-lock registry records, release handoff records

**Output Format:** MCP tool calls over stdio (modern MCP era 2026-07-28); project state as ardor's canonical on-disk records

## Evaluation Summary:

Benchmark verdict: UNBENCHMARKED (full report: BENCHMARK.md)

| Dimension | Score | Band | Basis |
|---|---|---|---|
| Security | N/A | N/A | no graded evals |
| Correctness | N/A | N/A | no graded evals |
| Discoverability | N/A | N/A | no graded evals |
| Effectiveness | N/A | N/A | no graded evals |
| Efficiency | N/A | N/A | no graded evals |

| Tier | Purpose | Status | Evidence |
|---|---|---|---|
| 1 | Schema and cross-field validation of the eval set | PASSED | validate_evals.py --strict --fields-required: 7 evals, 0 findings (2026-12-19, GQ-05 refresh) |
| 2 | Within-set quality checks: near-duplicate questions, identical ground truth | PASSED | tier2_checks (validate_evals.tier2_checks): 0 findings (2026-12-19, GQ-05 refresh) |
| 3 | Graded runs scored from result records against grade sheets | NOT RUN | no graded runs exist; BENCHMARK.md records UNBENCHMARKED |

## Signature Status: UNSIGNED — no signature is attached. Estate skill signing waits for the estate root ceremony; this card records status only and asserts no signature.

## Evaluation Agents Used:

- Executor: none (no graded runs)
- Grader: none (no graded runs)

## Explainer figure

[The Gated Press](figure/explainer.html) — an isometric working model of this skill (inputs, mechanism, outputs, gates), built and audited per SK-0693. Build record: `figure/BUILD.md`; evidence: `figure/evidence/`.
