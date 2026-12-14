# Ardor — the game and app maker — evaluation and modular plan (D-1261)

**Status: DRAFT for the Owner's gate. Nothing here is built, and
nothing in this repository was changed except this file.** Written
2026-11-10. Gate numbers are proposals; a plan never declares a
keeper.

**Evidence basis.** Read at `8c1b9ed` (2026-10-28; 5 commits,
101 tracked files). **Read, not run**: no build, test or
playthrough was executed for this plan, so every state claim below
is the repository's own statement unless marked *seen* (a file was
opened and the fact is in it).

**The template referred to** is the studio template, `phorge`
repo, `docs/STUDIO-TEMPLATE.md` (stages T0–T9; a ❄ freeze point is
where a proposal becomes hashed data). The quality target is the
estate's bar library — all seven families — measured, when the
instrument exists, by the motion-study instrument (fathom plan
§6). No title is claimed to be at the bar by this document.

## What it is

The estate's authoring server (Rust) with a Kotlin companion: the
project graph, cast and canon, scenes and systems, safety surfaces,
deterministic playtests, release hand-offs. The README states 46
tools; this session's tool list shows 46.

## Where it stands

| Fact | Basis |
|---|---|
| Tracked: server crate, companion app, three build reports, an invocation transcript | seen |
| Server live in this session; **no tool was exercised** for this plan | session |
| The local checkout other lanes use was 3 commits behind `origin/main`; this plan is written on `origin/main` | git |

## Phorge path

A tool (D3). In the studio template it **owns stage T3** and is the
fourth system of the pipeline (lumen plan §2.5).

## How the studio template applies

Consumes: frozen characters, assets with hashes and lane labels,
reaction tables, defects. Hands back: canon decisions, safety
audits, the authored scene graph, seeded playtests as regression
input, release hand-off records. Every one of those is a claim
from tool names until probed.

## Extraction lessons it consumes

Story structure and branching specs from the originals (Ren'Py
and RPG Maker families) as *structure* measurements — node counts,
gate shapes, pacing — never text.

## Modules

- **A1 — Probe session on a scratch project**: exercise register,
  canon check, safety audit, playtest, replay verify; record what
  each returns. Turns §2.5 of the lumen plan from names to facts.
- **A2 — `phorge-path` on the project record** (after phorge P1).
- **A3 — Asset registration carries hash + lane label**; confirm
  or add (lumen X7).
- **A4 — Playtest → renderer replay** (lumen X8).
- **A5 — Safety surfaces as the UI/UX kit's contract**: one list,
  shared with `game_templates`.

**Pick-up order.** A1 first — everything else depends on what it finds.
