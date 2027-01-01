---
name: game-design-clear-ardor-name
description: Research an Ardor title candidate across namespaces, target storefronts, trademark registers, and domains; grade evidence and record the clearance sheet through Ardor. Use before adopting or publicly using a title name. Do not use as a legal clearance — Ardor confers no trademark rights.
compatibility: Requires network access to the public namespaces, storefronts, trademark registers and domain registries under research, plus the Ardor server of record for sheet recording.
metadata:
  content_label: nsfw
  phi_handling: none
---

# Ardor name clearance

This is a research procedure. Ardor stores the sheet and enforces its census;
it does not perform searches or confer trademark rights. Work in the NTRanch
lane. Transfer no teaching-game content or credential material.

Read `get_genesis_state({"project":"slug"})` and `list_channels({})` first.
Use the project's intended `sheet.channel_targets`, not a guessed target list.
A new working title stays conditional. Obtain Owner rulings; never invent them.

Run these legs in order, recording actual queries, scope, date, jurisdiction
(where relevant), findings, and links in each leg's `finding` and `evidence`:

1. Package/namespaces: crates.io (`package:crates.io`), GitHub owner/repo
   namespace (`namespace:github`), MCP Registry (`namespace:mcp`). For a
   genuinely inapplicable registry, explain why and cite the official registry
   scope; this is a recorded applicability finding, not an omitted leg.
2. Storefronts: itch.io (`storefront:itch_io`) plus one `storefront:<channel_id>`
   for each intended group-9 target; deduplicate itch_io. Search exact and
   confusable names on each publisher's own surface. For service-only targets,
   record an applicability finding against its official scope.
3. National trademark registers (`trademark`): identify relevant jurisdictions
   and search exact/confusable names and relevant classes. Search each relevant
   direct register. Record jurisdiction-specific gaps individually in owed_steps;
   a secondary article or search snippet cannot substitute for a direct search.
4. Domains (`domain`): examine the proposed domain and relevant confusables,
   recording the registry/registrar evidence and exact scope. Availability alone
   does not establish trademark clearance.

Grade every evidence link `primary` (direct register, publisher, namespace,
registrar) or `secondary` (aggregator, article, search snippet). Cite the page
that supports the finding. Failed access is an owed step, never a clear result.
A leg has `verified:true` only when primary evidence actually supports its full
stated scope. With secondary-only evidence set `verified:false` and name the
owed direct check. A partly checked leg also stays unverified with owed steps,
 even when some primary evidence exists. Do not suppress uncertainties as notes.

Produce this tool payload (example shape only; replace all fixture values):

```json
{
  "project": "slug",
  "sheet": {
    "candidate": "Working title",
    "verdict": "CLEAR WITH NOTES",
    "legs": [{
      "id": "trademark",
      "finding": "Date, jurisdiction, queries, classes, result and access gap",
      "verified": false,
      "evidence": [{"url": "https://official-or-secondary-source.example/record", "grade": "secondary"}],
      "owed_steps": ["Search the named national register directly before filing"],
      "outcome": "CLEAR WITH NOTES"
    }],
    "notes": []
  },
  "ruling_ref": "actual Owner or commissioned intake ruling reference",
  "adopt": false
}
```

The real sheet must include every required leg exactly once, each with evidence.
Each leg's `outcome` is `CLEAR`, `CLEAR WITH NOTES`, or `COLLISION`.
Any collision makes the overall verdict `COLLISION`; otherwise any note,
unverified leg, or owed step makes it `CLEAR WITH NOTES`; only a note-free,
fully verified sheet is `CLEAR`. A collision supersedes the pick: record it
without adoption, then research the next candidate from scratch. The tool
retains both sheets in the append-only ledger.

Submit using `record_clearance_sheet`. Set `adopt:true` only with an actual
Owner adoption ruling; for notes that ruling must explicitly accept them.
Record the reference verbatim. Acceptance does not erase owed steps. Collision
adoption is always refused. Read the resulting census and report every finding.
Do not call a project genesis-complete unless its census reports complete.
No real clearance or visual/legal PASS follows from the example above.

## Guardrails

- Preconditions: a named title candidate and the four research legs (namespaces, storefronts, trademark registers, domains) are in scope.
- Forbidden: representing the sheet as a legal opinion or a granted trademark right; adopting a name on a COLLISION verdict; setting adopt:true without an actual Owner adoption ruling.
- Stop conditions: any leg cannot be verified — the sheet records it as unverified and the verdict caps at CLEAR WITH NOTES; a collision supersedes the pick.
- Owner escalation: name adoption, and any acceptance of notes on a CLEAR WITH NOTES sheet, are the Owner's acts.

## Outputs

- Artefacts and homes: the clearance sheet (one entry per leg, evidence-graded) recorded through Ardor's record_clearance_sheet, retained in its append-only ledger, plus the census read-back reported in chat.
- Verification: the sheet includes every required leg exactly once; the resulting census is read back and every finding reported.
- Failure output: an unverifiable leg is recorded as unverified with the reason — never graded as cleared.
