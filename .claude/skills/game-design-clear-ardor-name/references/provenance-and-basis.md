# Provenance and basis — Ardor name clearance

This file records exactly what `SKILL.md` states about the basis this
procedure rests on. It adds no procedure of its own.

## What the skill is

A research procedure, worked in the NTRanch lane. Ardor stores the
clearance sheet and enforces its census; it does not perform searches
or confer trademark rights. A new working title stays conditional.
Owner rulings are obtained, never invented.

## The tool surface the procedure rests on

- `get_genesis_state({"project":"slug"})` and `list_channels({})` are
  read first; the project's intended `sheet.channel_targets` — not a
  guessed target list — determines the storefront legs.
- The finished sheet is submitted with `record_clearance_sheet`.
- The tool retains both a collision sheet and its successor in an
  append-only ledger; a project is genesis-complete only when its
  census reports complete.

## The evidence basis

- Four legs, each exactly once, each carrying evidence: package /
  namespaces (crates.io, GitHub owner/repo namespace, MCP Registry),
  storefronts (itch.io plus one leg per intended group-9 target),
  national trademark registers, and domains.
- Evidence grades are `primary` (direct register, publisher,
  namespace, registrar) or `secondary` (aggregator, article, search
  snippet). A leg is `verified:true` only when primary evidence
  supports its full stated scope; failed access is an owed step,
  never a clear result.
- Verdicts per leg and overall are `CLEAR`, `CLEAR WITH NOTES`, or
  `COLLISION`; adoption requires an actual Owner adoption ruling,
  recorded verbatim, and collision adoption is always refused.

## Standing cautions recorded in the skill

- Transfer no teaching-game content or credential material.
- No real clearance or visual/legal PASS follows from the example
  payload in `SKILL.md`; it is shape only, with fixture values.
