# Capability doc — ardor

- **Server:** ardor 0.5.0 (`io.github.NTRanch/ardor`)
- **Implementation:** rmcp
- **Protocol era:** 2026-07-28
- **Transport:** stdio
- **Surface of record:**
  - The installed server at `/opt/ardor/bin/ardor` (gunsmith specs at `/opt/ardor/specs/`, generated 2026-12-10 by bespoke 0.2.0 from source commit `fef941f` — see the divergence note in §6)
  - This repo's source (doc base: local `main` tip `76b7699`)
- **Evidence rule:** every claim below traces to a live probe of the installed server (2026-12-11) or to source in this tree — file named where it matters.
  - The probe was list/discover only: `server/discover`, `tools/list`, `prompts/list`, `resources/list`, `resources/templates/list`. No tool was called.
  - Adult-game project data appears only as shape evidence (tool names, payload shapes); no project content is reproduced.
- **Scope:** this doc is descriptive and prescriptive only; it changes no code.
- **Group-22 update (landed 2026-12-20, GQ-08 schisma-vendoring landing):** group 22 (scene building, 6 tools, marked ‡ below) joins the surface at this landing; the joined surface at this landing is **162 tools in 22 groups**; the sprite-motion panel landing joined the same night (item 8), and the final surface is **167 tools in 22 groups**. Group-22 rows are source-derived from the scene branch's contract table, now in this tree; no installed server carries group 22 yet, so no live probe of it exists. The reconciliation is recorded as §6 item 7.
- **Avatar + sprite-motion panel update (landed 2026-12-20, panel landing):** `avatar_transfer` and the four sprite-motion panel tools (`sprite_preset_dump`, `sprite_clip_sample`, `sprite_guide_eval`, `sprite_clip_inspect`, marked ‡ below) join group 22 at this landing; the joined surface is **167 tools in 22 groups**. The panel rows are source-derived from the panel branch's contract table, now in this tree; no installed server carries them yet, so no live probe of them exists. The reconciliation is recorded as §6 item 8.
- **Sprite-motion registry update (landed 2026-12-21, §7-registry landing):** `sprite_register` and `sprite_get` — the DESIGN §7 registry pair, the panel's stateful half — join group 22 at this landing; the joined surface is **169 tools in 22 groups**. The rows are source-derived from this tree's contract table; no installed server carries them yet, so no live probe of them exists. The reconciliation is recorded as §6 item 9.
- **Cel capability update (landed 2026-12-24, cel-capability landing):** group 22 gains the cel authoring + gate surface — materials carry the frozen cel spec (SK-0702 law) as data, `validate()` enforces it as named findings, the `cel-stage` scaffold authors a law-abiding cel scene, `runtime_export()` emits the cel block unchanged, and `scene_cel_census` runs the §9 value census over a rendered PNG; the joined surface is **170 tools in 22 groups**. The rows are source-derived from this tree's contract table; no installed server carries the tool yet, so no live probe of it exists. The reconciliation is recorded as §6 item 10.

---

## Format spec — the fixed section set for every fleet capability doc

- Every fleet MCP server carries one capability doc in its repo's docs, following this exact section set, in this order:
  - **0. Header**
    - Server name, version, registry name, implementation, protocol era, transport
    - The surface of record (installed binary / card / specs) and the date of the probe the doc rests on
    - Example:
    ```markdown
    # Capability doc — ardor

    - **Server:** ardor 0.5.0 (`io.github.NTRanch/ardor`)
    - **Implementation:** rmcp
    - **Protocol era:** 2026-07-28
    - **Transport:** stdio
    - **Surface of record:** the installed server at `/opt/ardor/bin/ardor` (probe date 2026-12-11)
    ```
  - **1. Instructions**
    - The server's `instructions` string, drafted to the surveyed pattern (see the fleet instructions survey)
    - First line ≤ 250 chars carrying the key rule (some clients show only the first 250 chars of a deferred server's first line)
    - Call rules paired with skip rules
    - Failure behaviour stated
    - Total ≤ 2,048 chars (the known client truncation ceiling)
    - The doc prints the string verbatim and its two counts
    - Example (excerpt — the string as entered, first and last lines shown):
    ```json
    "instructions": "Author adult games and apps only as ardor project state: read first (list_projects, get_project, get_canon_census, list_defects), then write through the declare_*, upsert_* and record_* tools — never edit project files directly.\n…\nProject, character, node and channel ids are exactly as the list_* and get_* tools return them. If an id does not resolve, list again; never invent or approximate an id."
    ```
  - **2. Capability declarations**
    - Field by field, alphabetical (completions, experimental, extensions, logging, prompts, resources, tools)
    - Current declaration (from a live discover/probe or the code)
    - Recommended declaration
    - The behaviour that backs it — or why it stays undeclared
    - No recommended declaration without the behaviour that backs it
    - Example (one field, entered as ardor enters it):
    ```json
    "resources": {}
    ```
    - Example (the field's doc entry):
    ```markdown
    - **Current:** declared `{}`
    - **Recommended:** keep `{}`
    - **Why:** `list_resources` returns exactly one resource (the project-state board) and `read_resource` renders it from live state; no `subscribe` and no `listChanged` (the list is static per build).
    ```
  - **3. Per-tool annotations**
    - A table over *every* tool from a live `tools/list`
    - The four hints (readOnly, destructive, idempotent, openWorld)
    - Current value (or "unset → spec default") and recommended value
    - Each justified by what the tool does in code
    - The meaning of each hint, with its spec citation
    - Example (one tool family's row, and the profile it comes from):
    ```markdown
    | get_project, list_projects | T | F | T | F | Pure reads over server-held project state. |
    ```
    ```json
    "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
    ```
  - **4. Completions candidates**
    - Which prompt arguments / resource-template variables should complete, and from which server-held set
    - If no surface exists where completions apply, the doc says so plainly, with the evidence
    - Example (the exchange a candidate would serve):
    ```json
    → { "method": "completion/complete",
        "params": {
          "ref": { "type": "ref/prompt", "name": "author" },
          "argument": { "name": "project", "value": "val" } } }

    ← { "result": { "completion": {
          "values": ["valentina"],
          "total": 1, "hasMore": false } } }
    ```
    - Example (the no-surface verdict, as this doc states it in §4):
    ```markdown
    - **Verdict: none.** Live probes return `-32601` for `prompts/list` and `resources/templates/list`, and the single resource is a fixed URI with no template variables — there is no argument surface a `completion/complete` handler could serve.
    ```
  - **5. Structured-output candidates**
    - Which tools should declare `outputSchema` and return `structuredContent` (schema shape sketched for the top candidates)
    - Which stay text, and why
    - Example (one candidate's declaration):
    ```json
    "outputSchema": { "type": "object", "properties": { "project": { "type": "string" }, "checks": { "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "ok": { "type": "boolean" } } } } } }
    ```
  - **6. Gaps summary**
    - The delta between current and recommended, ordered by value
    - The implementation backlog this doc creates
    - Example (one gap entry):
    ```markdown
    - **1. No annotations on any of the 156 tools.**
      - Spec defaults present every pure read as a destructive open-world write.
      - Fix: set the §3 profiles in the contract table. No surface change.
    ```

---

## 1. Instructions

- **Current state: present, but not to the surveyed pattern.**
  - A live `server/discover` against the installed server returns an `instructions` string of **513 chars on one line** — the first line is the whole string, so it is over the 250-char first-line ceiling, and it carries no call/skip pairs and no failure behaviour.
  - In source, the string is the `INSTRUCTIONS` const in `ardor/src/server.rs`, set by `get_info`.
  - Current string, verbatim:
    - "Ardor — the NTRanch game/app maker: author adult games and apps as gated project state. Every canonical write passes a decide() gate (canon + safety) before it lands; safety surfaces (stop/safeword, accessibility, aftercare, purge) are never progression-gated. Deterministic playtest generation replays the authored graph under a seed. Release handoffs are prepared records for the channel registry's executors; channel credentials are managed as references and status only — Ardor never holds a credential value."
  - What the current string gets right, and the draft keeps: the decide() gate rule, the never-gated safety surfaces, the credentials-are-references-only rule.
- **Counts (draft below):** 1,959 chars total; first line 228 chars.
- **Cite:** [MCP schema — `instructions` on the discover/initialize result](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter:**

```json
"instructions": "Author adult games and apps only as ardor project state: read first (list_projects, get_project, get_canon_census, list_defects), then write through the declare_*, upsert_* and record_* tools — never edit project files directly.\nEvery canonical write passes a decide() gate (canon + safety) before it lands; safety surfaces (stop/safeword, accessibility, aftercare, purge) are never progression-gated, and no write may disable or gate one.\nCall check_canon to dry-run a proposed write and publish_preflight before any handoff; call generate_playtest for an unrecorded deterministic run and run_playtest only when the run must be recorded for verify_replay. Skip ardor entirely when the work is not about an ardor project.\nChannel credentials are references and status only: never enter a credential value into any ardor tool. probe_channel_auth only describes the probe, which executes on the value holder's side.\nUse editor_session_* only against a live editor session the caller names; editor_session_execute applies named commands, and editor_session_undo / editor_session_redo walk that session's command stack.\nRead every refusal by its code: a domain refusal returns isError JSON {\"error\": {\"code\", \"message\"}} and a params failure returns -32602. A gate refusal is the gate working — stop and report the code; never route around it or retry a refused write unchanged.\nCall loc_open before any loc_* localization work, loc_coverage before loc_pack_xunity, and loc_job_status for a job's state; skip the loc_* tools entirely when the work is not game localization. Translation, OCR and pipeline engines are configured local commands only — ardor holds no engine and no key — and a translate job's output is draft until loc_translation_set or loc_translations_import marks it reviewed.\nProject, character, node and channel ids are exactly as the list_* and get_* tools return them. If an id does not resolve, list again; never invent or approximate an id."
```

- **Drafting notes** — each line forced by the live surface:
  - The read-first list names tools that exist live: `list_projects`, `get_project`, `get_canon_census`, `list_defects` are all in the live `tools/list`.
  - The `generate_playtest` / `run_playtest` distinction is in the tools' own descriptions: `generate_playtest` generates "without recording it"; `run_playtest` records the run "for later replay verification" by `verify_replay`.
  - The failure-behaviour line restates the taxonomy documented at the head of `ardor/src/server.rs`: params failures return protocol errors (`-32602`); domain failures return `isError` content carrying `{error: {code, message}}`.
  - The localization line names tools that exist on `main` (group 21, landed 2026-12-11): `loc_open`, `loc_coverage`, `loc_pack_xunity`, `loc_job_status`, `loc_translation_set`, `loc_translations_import` — the call/skip pair for the localization surface, with its two standing rules (local commands only; engine output is draft until a review path marks it).
  - **LANDED (2026-12-11, MCP feature wave):** this string is wired verbatim — it lives in `ardor/src/instructions.md`, is embedded with `include_str!` and set in `get_info`; the limits test in `ardor/src/server.rs` pins both counts (1,959 total / 228 first line), the first line's key tool, and that every named token is a real tool (globs must match at least one).
  - The scene-building line drafted on the scene branch names `scene_build_open`, `scene_build_check`, `scene_build_job`, `scene_build_job_status` — the call/skip pair for the 3D scene surface, with its two standing rules (ardor builds the document, never renders; an unconfigured renderer degrades in-band, never silently). **NOT WIRED:** the landed string above predates group 22 and carries no scene line; wiring it (and re-pinning the counts) is §6 item 7's follow-on.

## 2. Capability declarations

- **Source:** the live `server/discover` result (installed server, 2026-12-11).
- **Current declarations, as returned:**

```json
"capabilities": {
  "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } },
  "resources": {},
  "tools": {}
}
```

- **Net:**
  - The declared set is honest and matches the code on `main`: `get_info` (`ardor/src/server.rs`) enables tools, resources and tasks, and its extensions map carries both the UI extension from `ardor/src/app.rs` and the Tasks extension.
  - The capability-class gaps are elsewhere: the `instructions` shape (§1), the `-32601` answers to `prompts/list` and `resources/templates/list` (§4, §6), and the stamped-commit divergence (§6).

### completions

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - No surface exists for completions to attach to: live `prompts/list` and `resources/templates/list` answer `-32601` (see §4).
  - Declaring it would promise a handler with nothing to complete.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (only if a surface existed — ardor enters nothing):

```json
"completions": {}
```

### experimental

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server offers no experimental, non-standard capability.
  - Everything it does is in the era's core surface or the one declared extension.
- **Cite:** [MCP schema — `experimental` capability map](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter** (ardor enters nothing):

```json
"experimental": {}
```

### extensions

- **Current:** `io.modelcontextprotocol/ui` with `mimeTypes: ["text/html;profile=mcp-app"]`
- **Recommended:** keep, unchanged
- **Why:**
  - Backed in code on `main`: `ardor/src/app.rs` serves the project-state board as the `ui://ardor/project-state-board` resource, and `list_projects`' tool definition carries the `_meta.ui.resourceUri` link.
  - Verified live: the resource is in `resources/list`, the extension is in the discover result, and the link is on the `list_projects` tool in `tools/list` (the only tool carrying `_meta`).
- **Cite:** [MCP — Extensions overview](https://modelcontextprotocol.io/extensions/overview)
- **What you enter:**

```json
"extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } }
```

- **Second extension:** `io.modelcontextprotocol/tasks` with `{}` — the MCP Tasks extension (SEP-2663), advertised beside the UI extension above.
  - **Current:** declared on `main` (landed 2026-12-11 with group 21): `get_info` in `ardor/src/server.rs` builds capabilities with tools, resources and tasks enabled, and the extensions map carries the Tasks extension beside the UI extension.
  - **Recommended:** keep both extensions.
  - **Why:**
    - Backed in code on the branch: `tasks/get` returns the handle's status view, `tasks/cancel` requests cooperative cancellation (terminal handles refuse — a finished record is final), and `tasks/update` releases an `input_required` hold; the era guard forwards all three methods, and the handles persist in the server home's `tasks.json` under the store's write-temp-then-rename discipline.
    - Task-augmented tools (`loc_translate_job`, `loc_image_pipeline_job`) create the handle *before* the work runs. A client that did not negotiate the extension degrades in-band: the ordinary tool result carries the job id, and `loc_job_status` / `loc_job_result` read the same store.
    - The cue intake (`loc_intake_cue`) is also Tasks-backed: its census-pending work item is a handle in `working` with the stage recorded, pollable through the same wire shape.
    - The fathom cue's spool form joins the same surface (the fathom-cue JOIN, 2026-12-11): `loc_intake_scan` scans the durable cue spool (`translation-cues/cue-<line>-<slug>.json`, contract `fathom-translation-cue/1` — format exact, `cue_id` integrity recomputed, §3 CLEARED gate) and materializes the SAME `ardor-translation-work/1` work items in the shared `translation-work` store that `loc_intake_cue` writes. Idempotency keys agree across both entry shapes: a cue ingested via the spool and re-delivered directly (same manifest line) returns the existing item, and vice versa. Ingestion by either shape seeds one census-pending Task per work item in the persisted Tasks store (the work item carries its `task_id`), findable via `loc_job_status`; re-ingestion never duplicates the Task. The intake never auto-starts translation.
  - **Cite:** [MCP — Tasks (SEP-2663)](https://modelcontextprotocol.io/extensions/tasks/overview)
  - **What you enter** (the declaration, as entered on `main`):

```json
"extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] }, "io.modelcontextprotocol/tasks": {} }
```

  - **What you enter** (polling a handle, and cancelling one):

```json
→ { "method": "tasks/get", "params": { "taskId": "task-1" } }

← { "result": { "taskId": "task-1", "status": "working", "ttlMs": 900000, "pollIntervalMs": 250 } }

→ { "method": "tasks/cancel", "params": { "taskId": "task-1" } }
```

### logging

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server emits no `notifications/message`; the probe captured no stderr output from the installed binary.
  - Logging is also deprecated in the 2026-07-28 era.
  - Nothing to declare.
- **Cite:** [MCP — Logging](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/logging)
- **What you enter** (ardor enters nothing):

```json
"logging": {}
```

### prompts

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server defines no prompts; the handler does not implement `prompts/list`, which answers `-32601 method not found` live instead of an empty list (see §6 gap 4).
  - Its guidance to callers belongs in `instructions` (§1), not in prompt templates it does not have.
- **Cite:** [MCP — Prompts](https://modelcontextprotocol.io/specification/2026-07-28/server/prompts)
- **What you enter** (ardor enters nothing):

```json
"prompts": { "listChanged": false }
```

### resources

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: `list_resources` returns exactly one resource (the project-state board, `ui://ardor/project-state-board`) and `read_resource` renders it from live state (`ardor/src/app.rs`, wired in `ardor/src/server.rs` on `main`).
  - No `subscribe` — no resource-update notifications exist.
  - No `listChanged` — the list is one static entry per build; both flags correctly absent.
- **Cite:** [MCP — Resources](https://modelcontextprotocol.io/specification/2026-07-28/server/resources)
- **What you enter:**

```json
"resources": {}
```

### tools

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: 167 tools served from the single contract table in `ardor/src/contracts.rs` — the same table dispatch validates against (`ardor/src/tools.rs`, `dispatch`), so the advertised and enforced surfaces cannot drift apart. Group 21 (localization, 18 tools) is part of the table on `main` (landed 2026-12-11), group 22 (scene building, 6 tools) joins at the 2026-12-20 schisma-vendoring landing, and avatar transfer + the sprite-motion panel (5 tools, group 22) join at the panel landing the same night, and the sprite-motion registry pair (2 tools, group 22) joins at the 2026-12-21 §7-registry landing, and the cel census (1 tool, group 22) joins at the 2026-12-24 cel-capability landing; the surface is 170 tools in 22 groups.
  - No `listChanged` — the tool list cannot change within a build, so the flag's absence is accurate.
- **Cite:** [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter:**

```json
"tools": {}
```

## 3. Per-tool annotations

- **Source:** the contract table of landed `main` — **167 tools**. Group 21's 18 tools (below, marked †) and group 22's 11 tools (below, marked ‡) are taken from the same table and its tool descriptions.
  - **LANDED (2026-12-11, MCP feature wave):** every tool now carries the §3 profile below — `annotation_profile()` in `ardor/src/contracts.rs` assigns each contract its family profile (the table refuses to build for an unprofiled name), and `tool_definitions()` (`ardor/src/server.rs`) projects all four hints explicitly into `tools/list`. The tables below stand as the profile of record; the pre-landing state was **unset → spec default** on all 156, which inverted reality for most of the surface.
- **Grouping rule for this section (explicit, per the surface's size):**
  - Justifications group by tool family where the recommended annotation profile is uniform; every family row enumerates all of its member tools by name, and every one of the 167 tools appears in exactly one row; group 21's rows follow the same rule.
  - Family membership and each family's read/write character are taken from the tools' own live descriptions.
- **The four recommended profiles:**
  - **Read:** readOnly T / destructive F / idempotent T / openWorld F — 71 tools.
  - **Declarative write:** F / F / T / F — 61 tools. The `declare_*` / `upsert_*` authoring families set a named record to the supplied document; re-applying the identical document converges to the same state with no additional effect.
  - **Append / record write:** F / F / F / F — 21 tools. Each call adds a new record, registration, or recorded run; a blind retry is a second record, not the same call.
  - **Output build:** F / F / T / F — 4 tools. Each writes an output artefact (a PNG, a contact sheet, a verdict-pack directory) that rebuilding from the same inputs reproduces.
  - **Specials:** 5 tools with individual rows (two replace/patch writes, one destructive editor write, undo/redo).
- **openWorld F is recommended for all 167:** ardor interacts only with its own project store, the files a tool's arguments name on the server host, and a live editor session the caller names — never with an open set of external entities. Channel credentials are never touched (references and status only).
- **Cite:** [MCP — Tools (annotations)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter — the read profile:**

```json
"annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the declarative-write profile:**

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the append/record-write profile:**

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }
```

- **What you enter — the destructive-write profile** (the §3 specials; does not exist in source yet):

```json
"annotations": { "readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": false }
```

- **What each hint means** (spec wording, [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)):
  - **`readOnlyHint`** — if true, the tool does not modify its environment.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`destructiveHint`** — if true, the tool may perform destructive updates to its environment; if false, the tool performs only additive updates.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`idempotentHint`** — if true, calling the tool repeatedly with the same arguments will have no additional effect on its environment.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`openWorldHint`** — if true, the tool may interact with an "open world" of external entities; if false, the tool's domain of interaction is closed.
    - The schema's own example: the world of a web search tool is open, whereas that of a memory tool is not.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **Standing caveat (the schema's own note):** all annotation properties are *hints* — they are not guaranteed to faithfully describe tool behaviour, and clients should never make tool-use decisions based on annotations received from untrusted servers.
    - Cite: [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### Reads — current: unset → defaults (F / T / F / T); recommended: T / F / T / F for all 63 (68 with group 21, 71 with group 22, 76 with the avatar + sprite-motion panel, 77 with the sprite-motion registry)

- **Verdict:** the spec defaults are wrong on three of four hints for every row below — each is a pure read over server-held state or a deterministic computation over named inputs, with no side effects.

| Family (members enumerated) | readOnly | destructive | idempotent | openWorld | Justification (from the tool descriptions) |
|---|---|---|---|---|---|
| Project & genesis reads: `get_genesis_state`, `get_project`, `list_projects` | T | F | T | F | "without writing" (genesis); project summary and project list over the server home. `list_projects` also backs the Apps board (the `_meta.ui` link is not an annotation concern). |
| Cast & canon reads: `get_character`, `list_characters`, `list_canon`, `check_canon`, `get_canon_census` | T | F | T | F | Full-record and list reads; `check_canon` is an explicit dry-run "without writing anything"; `get_canon_census` reads "without writing". |
| Graph & story reads: `get_node`, `list_nodes`, `list_systems`, `validate_conversation_graph`, `validate_story` | T | F | T | F | Node/system reads; both validators are described as read-only conformance/audit checks over stored or candidate documents. |
| Preview & unrecorded playtest: `preview_reaction`, `generate_playtest` | T | F | T | F | Deterministic preview scoring; `generate_playtest` generates a playthrough "without recording it" — the run hash is the replay contract, nothing is stored. |
| Safety reads: `get_safety`, `audit_safety` | T | F | T | F | The safety document and the standalone audit; neither description records a write, and the audit's result is also embedded in `get_project`. |
| Level reads: `list_levels` | T | F | T | F | All levels for a project. |
| Asset & chain reads: `list_assets`, `list_chains`, `get_chain` | T | F | T | F | Asset/handoff and keeper-chain record reads, with stored validation state reported, not recomputed-and-recorded. |
| Portrait reads: `get_portrait_lock`, `list_portrait_locks`, `list_portrait_history` | T | F | T | F | Registry reads whose SHA-256 pins are "re-verified against the files on disk" — verification is a read of the file, not a write. |
| QA reads: `verify_replay`, `list_defects` | T | F | T | F | `verify_replay` regenerates a recorded run from its seed and compares hashes — it reads the QA document, it does not append to it (contrast `run_playtest`). Defect list with status filter. |
| Channel & publish reads: `list_channels`, `get_channel`, `list_handoffs`, `list_channel_accounts`, `get_channel_account`, `credential_status`, `probe_channel_auth`, `publish_preflight` | T | F | T | F | Registry, account-reference and status reads. `probe_channel_auth` only *describes* the probe and its attested status — "the probe executes on the estate-store side". `publish_preflight` is a set of named checks, nothing prepared or recorded. |
| Image, rig & paint checks: `colour_sample`, `colour_drift`, `pupil_screen`, `clip_verify_freeze`, `clip_verify_bind`, `clip_verify_corpus`, `rig_bend_battery`, `rig_zone_census`, `rig_measure_bands`, `paint_check_gaps`, `paint_check_unpainted`, `paint_check_alpha`, `vector_check_styles` | T | F | T | F | Each is described as "(read-only)" / "(read: … on the server host)" or as a verify/census/measurement over a named artefact; the clip verifiers recompute hashes and pixel-diff against recorded claims. Heavy compute (the bend battery runs Blender) is not a write. |
| VN mechanism reads: `vn_chapter_summary`, `vn_episode_entry`, `vn_branch_flowchart`, `vn_case_mode`, `vn_evidence_present`, `vn_deduction_assemble`, `vn_relationship_define`, `vn_key_phrase_use` | T | F | T | F | All eight are described "(read-only)": deterministic computations over authored VN data and caller-supplied play state; nothing is stored. |
| Deterministic sim reads: `photo_score_submission`, `exploration_economy_plan`, `race_run_sequence`, `conversion_plan`, `minigame_autoclear` | T | F | T | F | All five are described "(read-only, SFW mechanism)" / "(read-only)": scoring and planning computations over caller-supplied inputs. |
| Editor-session reads: `editor_session_describe`, `editor_session_query`, `editor_session_stack` | T | F | T | F | The read-only query surface of estate-editor-session/1 plus the command-stack read ("Read-only; the stack is the session's edit-history artefact"). |
| Localization reads †: `loc_inventory`, `loc_glossary_check`, `loc_job_status`, `loc_job_result`, `loc_coverage` | T | F | T | F | Totals and slices over the workspace inventory; the glossary scan reports violations without writing; the two job tools are the in-band view of the Tasks store (the same store `tasks/get` reads); coverage is accounting + defect detection over stored state. |
| Scene-building reads ‡: `scene_build_check`, `scene_build_job_status`, `scene_build_job_result`, `scene_cel_census` | T | F | T | F | Fail-closed validation over a held scene or a caller-supplied document — structured findings, no write; the two job tools are the in-band view of the same Tasks store the localization job tools read; the cel census measures a rendered PNG against the scene's declared cel materials (SK-0702 §9: distinct values, top-8 share, per-material band presence, melt named). |
| Avatar & sprite-motion panel reads ‡: `avatar_transfer`, `sprite_preset_dump`, `sprite_clip_sample`, `sprite_guide_eval`, `sprite_clip_inspect` | T | F | T | F | Pure document transforms over caller-supplied documents through the in-tree avatar-transfer-core and sprite-motion-core (the group-18 pattern): hierarchy matching and transfer reporting, preset dump, clip sampling and inspection, guide evaluation — deterministic computations, no decide() gate, no store state. |
| Sprite-motion registry read ‡: `sprite_get` | T | F | T | F | Reads one character's DESIGN §7 sprite-motion registration back from the project spine (the `sprites` document) — a pure read over server-held state; the write side is gated (see the declarative-writes table). |

### Declarative writes — current: unset → defaults (F / T / F / T); recommended: F / F / T / F for all 49 (59 with group 21, 61 with group 22, 62 with the sprite-motion registry)

- **Verdict:** destructive T by default is the wrong signal for the authoring core of the server. These tools *set* a named record to a supplied, gate-validated document; superseding that record's prior version is the authoring model, and the identical re-declaration has no additional effect.

| Family (members enumerated) | readOnly | destructive | idempotent | openWorld | Justification |
|---|---|---|---|---|---|
| Cast & graph authoring: `upsert_character`, `upsert_scene`, `upsert_dialogue`, `upsert_system`, `upsert_conversation_graph`, `upsert_arc`, `upsert_level`, `upsert_quest`, `declare_flag`, `declare_conditional_dialogue`, `register_scene_command`, `bind_reaction_item`, `set_reaction_profile` | F | F | T | F | "Create or update" / "Declare" / "Set" semantics throughout. `register_scene_command` states it outright: "Re-registering the identical command is a no-op". `upsert_conversation_graph` says "create or replace" — replacement of the one named document, by design, still convergent. Amendments to locked character fields are recorded in cast history, so an upsert does not silently destroy the prior version. |
| Canon declarations: `declare_canon_table`, `declare_cast_pair` | F | F | T | F | A canon table / cast pair declared as data; re-declaring the same document converges. (Changing a *frozen* cell is a gate matter, not an annotation one.) |
| Group-3 typed forms: `declare_stat_block`, `upsert_timetable`, `upsert_schedule`, `declare_minigame`, `declare_threshold_events`, `declare_run_config`, `declare_wave_table`, `declare_card_offer`, `declare_text_table`, `declare_card_table`, `declare_chapter_hand`, `declare_unlock_gate`, `declare_gallery`, `declare_unlock_chain`, `declare_age_gate`, `declare_stage_gate`, `declare_difficulty_table`, `declare_skill_table`, `declare_combo_table`, `declare_buff_table`, `declare_effect_table`, `declare_battle_table`, `declare_enemy_table`, `declare_client_generator`, `declare_settlement`, `declare_scene_table`, `declare_deduction_board`, `declare_gauge_game` | F | F | T | F | One uniform profile across the typed-form family: a named table/gate/game declared as data, validated against declared flags, stats and nodes before it lands. The annotation profile is uniform because the write shape is uniform. |
| Group-5 typed forms: `declare_timeline`, `declare_skill_tree`, `declare_stage_sequence` | F | F | T | F | Same declarative shape, scheduler/skill-tree/stage-sequence documents. |
| Safety, chain & portrait state: `set_safety_surface`, `register_chain`, `lock_portrait` | F | F | T | F | `set_safety_surface` configures one surface's presentation/wording/behaviour (enabled/ungated are gate-managed invariants the tool cannot change). `register_chain` is "register (or update)" a keeper chain. `lock_portrait` sets the frame of record; superseded frames stay in the registry with their history, so a lock destroys nothing. |
| Localization workspace state †: `loc_open`, `loc_intake_cue`, `loc_intake_scan`, `loc_census`, `loc_inventory_import`, `loc_glossary_set`, `loc_translation_set`, `loc_translations_import`, `loc_artifact_register`, `loc_ocr_image` | F | F | T | F | Each converges the workspace document to the supplied state: reopening refreshes root + fingerprint and keeps ledgers; the cue is idempotent per (programme, line) *by construction* (a replay returns the existing item unchanged); the spool scan converges the shared translation-work store to the spool's valid cues (same cue_id already present, a different cue_id for a slug a named conflict, integrity failures refused by name — existing work items are never overwritten); imports upsert by entry id and keep translation state; glossary and translation sets are by-term / by-entry sets; the artifact register upserts by SHA-256 + kind; OCR ledgers by the image's recomputed SHA-256 (the engine re-runs per call, the ledger entry converges). |
| Scene documents ‡: `scene_build_open`, `scene_build_apply` | F | F | T | F | Each sets the one named scene document: open authors or instantiates it (a bare reopen returns it unchanged), and apply commits one named edit only when the edited document validates clean — re-applying a convergent edit (`set_transform`, `set_light`, `set_camera`, `set_active_camera`) converges; a refused edit leaves the stored document byte-identical. |
| Sprite-motion registry ‡: `sprite_register` | F | F | T | F | Sets one character's DESIGN §7 registration on the project spine (the `sprites` document) through the decide() gate: the manifest is judged (hashes canonical sha256, entry non-empty, provenance named, content label `nsfw` — an `sfw` entry is refused `lane_mismatch`, its registry home being the meister store); re-registering the identical manifest converges, a changed one is a `conflict`, never an overwrite. |

### Append / record writes — current: unset → defaults (F / T / F / T); recommended: F / F / F / F for all 18 (20 with group 21, 21 with group 22)

- **Verdict:** additive only, and not idempotent — each call creates a new ledger entry, registration, prepared record, or recorded run.

| Family (members enumerated) | readOnly | destructive | idempotent | openWorld | Justification |
|---|---|---|---|---|---|
| Genesis ledger records: `record_default_ruling`, `record_clearance_sheet` | F | F | F | F | "Append-only ledger" (rulings); clearance sheets are adopted or refused on collision — a second call is a second sheet, not a no-op. |
| Registrations & project creation: `create_project`, `register_asset`, `register_portrait`, `register_channel_account` | F | F | F | F | Each births a new record: a scaffolded project, an asset record (born with its lane stamp), a portrait frame (an asset record is born with it), a channel-account credential *reference* (values are refused). |
| Canon, QA & channel records: `add_canon_rule`, `add_screenshot_spec`, `record_defect`, `record_asset_handoff`, `record_custody_refusal`, `record_auth_verification`, `prepare_handoff`, `intake_session_record` | F | F | F | F | Each records a new fact: a rule, a spec, a defect, a handoff, a verbatim custody refusal, an attestation, a prepared release-handoff record, an intaken session record held for verification. |
| Transitions & recorded runs: `activate_chain`, `run_canon_census`, `run_chain_validation`, `run_playtest` | F | F | F | F | `activate_chain` is a state transition gated on the four-leg validator. The three `run_*` tools *record the run* (input hash, artifact hash, verdict / hash, step count, stop reason) — a repeat is a new run record, the exact contrast with `generate_playtest` and `get_chain`. |
| Localization jobs †: `loc_translate_job`, `loc_image_pipeline_job` | F | F | F | F | Each call creates a *new* Tasks handle before the work runs and records a new job in the workspace; a repeat is a second job, not the same call — the exact contrast with the idempotent cue. Drafts a job lands are new records until a review path marks them. |
| Scene build jobs ‡: `scene_build_job` | F | F | F | F | Each call creates a *new* Tasks handle before the steps run and records the job on the scene document; a repeat submission is a second job with its own handle, never a silent replay of the first. |

### Output builds — current: unset → defaults (F / T / F / T); recommended: F / F / T / F for all 3 (4 with group 21)

| Family (members enumerated) | readOnly | destructive | idempotent | openWorld | Justification |
|---|---|---|---|---|---|
| Output builds: `sheet_build`, `verdict_pack_build`, `paint_fill` | F | F | T | F | Each writes an output artefact from named inputs — a contact sheet, a verdict pack assembled "into out_dir", one output PNG ("write: one output PNG"). Rebuilding from identical inputs reproduces the artefact; nothing else in the store changes. |
| Localization pack †: `loc_pack_xunity` | F | F | T | F | Assembles the XUnity pack (translation file, BepInEx config with live MT off, pack manifest) from the translation store into `out_dir`; rebuilding from the same store reproduces the pack. Its refusals (incomplete player-facing coverage without `allow_partial`) happen before anything is written. |

### Specials — individual rows

| Tool | Current | Recommended (R / D / I / O) | Justification |
|---|---|---|---|
| `update_project_meta` | unset → F / T / F / T | F / **T** / T / F | A patch that overwrites project metadata fields (name, engine, rating, age_gate, content_tags, start_node) — overwriting stored data is the spec's destructive case; re-applying the same patch converges, so idempotent T. |
| `record_denylist` | unset → F / T / F / T | F / **T** / T / F | "**Replace** the project's denylist" as genesis state (one ledger entry per change preserves history, but the current list is replaced wholesale). Re-recording the same list converges. |
| `editor_session_execute` | unset → F / T / F / T | F / **T** / F / F | Applies a batch of named commands to a *live editor session*, and the command set includes `node.remove` — actual deletion in the caller's editor. Not idempotent: a batch applies once, as one composite stack entry. This is the one tool where the spec default (destructive T) is accidentally right. |
| `editor_session_undo` | unset → F / T / F / T | F / F / F / F | Restores the most recent batch's exact before-values and moves the stack cursor; a second call undoes the *next* batch, so not idempotent. Destructive F: it restores, it does not delete. |
| `editor_session_redo` | unset → F / T / F / T | F / F / F / F | Re-applies the next undone batch and moves the cursor; symmetric with undo. |

- **Structural note:** every correction above is one mechanism — annotation profiles keyed by contract in `ardor/src/contracts.rs`, projected in `tool_definitions()` — **landed 2026-12-11** (gap 1 in §6). The per-family value census on the joined table: reads 77; declarative + output-build (F/F/T/F) 66; append + session-rewind (F/F/F/F) 23; destructive-idempotent (F/T/T/F) 2; destructive (F/T/F/F) 1 — the group-22 families ride the same `annotation_profile()` table, extended at the panel landing for the avatar + sprite-motion panel reads and at the §7-registry landing for the registry pair.

## 4. Completions candidates

- **Verdict: none — plainly, with the evidence.**
- **Why:**
  - Completions attach to prompt arguments and resource-template variables.
  - Live probes of the installed server answer `prompts/list` and `resources/templates/list` with `-32601 method not found` — there are no prompts and no resource templates.
  - The single resource is a fixed URI (`ui://ardor/project-state-board`) with no template variables.
  - There is no argument surface a `completion/complete` handler could serve, so the `completions` capability stays undeclared (§2).
- **The near-miss worth recording:**
  - Almost every tool takes a project id, and many take character, node, channel and asset ids — all chosen from server-held sets returned by `list_projects`, `list_characters`, `list_nodes`, `list_channels` and `list_assets`, which *looks* like a completions candidate.
  - But completions do not apply to tool arguments — only to prompt arguments and resource-template variables.
  - If ardor ever grows prompts (e.g. an "author" prompt taking a project argument), that argument becomes the first real candidate, completing from the project store.
  - Until then: nothing to build.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (the exchange shape, for when a surface exists — ardor serves none today):

```json
→ { "method": "completion/complete",
    "params": {
      "ref": { "type": "ref/prompt", "name": "author" },
      "argument": { "name": "project", "value": "val" } } }

← { "result": { "completion": {
      "values": ["valentina"],
      "total": 1, "hasMore": false } } }
```

## 5. Structured-output candidates

- **The finding:**
  - **Pre-landing:** no tool returned `structuredContent`, and none declared an `outputSchema` (0 of 156) — `call_tool` serialized every success payload, already a structured `serde_json::Value` from `tools::dispatch`, with `to_string_pretty` into a single text block; the structure existed until the last step, where it was flattened.
  - Failures stay `isError` results carrying compact JSON `{"error": {"code", "message"}}` as text — by design, and correctly so.
- **LANDED (2026-12-11, MCP feature wave):** `call_tool` now returns `structuredContent` alongside the unchanged pretty text on every successful call, and `outputSchema` is declared on exactly the seven tools whose shapes are pinned from the handlers' actual returns: the five candidates below (`publish_preflight`; `list_projects` + `get_project`; `run_playtest` + `verify_replay`; `get_canon_census`; `credential_status`). Two of the doc's sketches differed from the handlers and were corrected at wiring time, recorded here: candidate 1's check items carry `check`, not `name`, and its return has no `project` field (it returns `ok`, `channel`, `executor`, `checks`); candidate 2's project items carry `slug`, not `id`, and the return also carries `count`. The remaining reads return `structuredContent` without a declared schema, per the no-speculative-schemas rule.
- **Cite:** [MCP — Tools (`outputSchema` / `structuredContent`)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

- **Candidate 1 — `publish_preflight`** (the gate callers act on; its result is already a named-check list)
  - Shape per the tool description: "channel known and verified, safety audit green, auth registered, verified, and (when now is supplied) unexpired — each as a named check".
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "project": { "type": "string" }, "channel": { "type": "string" }, "ok": { "type": "boolean" }, "checks": { "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "ok": { "type": "boolean" }, "detail": { "type": "string" } } } } }, "required": ["project", "channel", "ok", "checks"] }
```

- **Candidate 2 — `list_projects` / `get_project`** (the read every session starts with; `list_projects` is also the board's backing tool)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "projects": { "type": "array", "items": { "type": "object", "properties": { "id": { "type": "string" }, "name": { "type": "string" }, "engine": { "type": "string" }, "rating": { "type": "string" } } } } }, "required": ["projects"] }
```

- **Candidate 3 — `run_playtest` / `verify_replay`** (the replay contract is a hash receipt)
  - Shape per the descriptions: a recorded run carries its hash, step count and stop reason; verification compares regenerated and recorded hashes.
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "run_hash": { "type": "string" }, "seed": { "type": "integer" }, "step_count": { "type": "integer" }, "stop_reason": { "type": "string" }, "verified": { "type": "boolean" } }, "required": ["run_hash"] }
```

- **Candidate 4 — `get_canon_census`** (verified / stale / unverified is a machine verdict, not prose)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "project": { "type": "string" }, "state": { "enum": ["verified", "canon_unverified", "census_stale"] }, "input_state_hash": { "type": "string" }, "census_artifact_hash": { "type": "string" } }, "required": ["project", "state"] }
```

- **Candidate 5 — `credential_status`** (a per-channel rollup over an enumerated status set)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "channels": { "type": "array", "items": { "type": "object", "properties": { "channel": { "type": "string" }, "auth_kind": { "type": "string" }, "status": { "enum": ["verified", "unverified", "expired", "missing"] } } } } }, "required": ["channels"] }
```

- **The remaining reads and receipts:**
  - Follow the same pattern at lower urgency — declare once each shape is pinned from the handler's return value at implementation time (the sketches above pin only what the tool descriptions state).
  - The `declare_*` / `upsert_*` write receipts are lower value still: their callers are agents that already hold the document they sent.
- **What stays text: error results, deliberately.**
  - A refusal is a sentence with a code (`canon_unverified`, `census_stale`, `nothing_to_undo`, `skill_negative_field`, and the gate's refusal codes generally).
  - The compact-JSON error shape already carries the code machine-readably inside the text, and the `isError` flag carries the rest.
  - Forcing refusals into per-tool schemas would spend the fleet's schema budget where no client needs machine shape.

## 6. Gaps summary — the backlog this doc creates, ordered by value

- **1. No annotations on any of the 138 tools. — LANDED 2026-12-11 (MCP feature wave): all 156 tools carry their §3 profiles, projected from `annotation_profile()` in the contract table; the family census is pinned in tests.**
  - The highest-leverage gap, and the broadest in the fleet so far: with every hint unset, the spec defaults (destructive **true**, openWorld **true**) present all 63 pure reads — `colour_sample`, the read-only `vn_*` family, `publish_preflight` — as destructive open-world writes.
  - The same defaults make `editor_session_execute`, whose command set includes `node.remove` against a live editor, indistinguishable from `editor_session_stack`, a pure read.
  - A client applying the spec's defaults-plus-hints logic cannot tell a dry-run (`check_canon`) from a recorded run (`run_playtest`) anywhere on this surface.
  - Fix: annotation profiles keyed by contract in `ardor/src/contracts.rs`, projected by `tool_definitions()` — the profiles and family assignments in §3. No surface change.
- **2. `instructions` exists but is one 513-char line.**
  - The first line is the whole string, over the 250-char ceiling, so a client showing only the first 250 chars of a deferred server's first line truncates it mid-sentence — losing the playtest, handoff and credential rules entirely.
  - It also carries no call/skip pairs and no failure behaviour.
  - Fix: set the §1 string as the `INSTRUCTIONS` const in `ardor/src/server.rs`. One string, no surface change. **LANDED 2026-12-11 (MCP feature wave): the §1 string as landed on `main` (1,959 chars, first line 228, with the localization line) lives in `ardor/src/instructions.md` and is served verbatim via `include_str!`, counts pinned in tests.**
- **3. `outputSchema` declared on 0 of 156 tools, and no `structuredContent` is returned at all. — LANDED 2026-12-11 (MCP feature wave): `structuredContent` on every successful call; `outputSchema` declared on the seven §5-pinned tools (see §5 for the two sketch corrections).**
  - Unlike servers whose wrapper already emits structured content, ardor flattens a structured `Value` to pretty text at the last step of `call_tool`.
  - Fix: emit `structuredContent` alongside the text in `call_tool` and declare `outputSchema`, starting with the §5 candidates (`publish_preflight`, `list_projects` / `get_project`, the playtest receipts, `get_canon_census`, `credential_status`).
- **4. `prompts/list` and `resources/templates/list` answer `-32601` instead of empty lists.**
  - The capabilities are honestly undeclared (§2), but a client that probes the list methods anyway gets a protocol error where the era's shape is an empty list.
  - Fix: implement both list handlers returning empty lists (the rmcp default handler is what answers `-32601` today). Small, and it makes §4's no-surface verdict probe-clean. **LANDED 2026-12-11 (MCP feature wave): the era guard forwards both methods and the handler answers empty lists; the capabilities stay undeclared, as §2 recommends.**
- **5. DIVERGENCE — the `/opt` specs' stamped source commit does not carry the installed surface.**
  - `/opt/ardor/specs/server.json` and `agent-card.json` stamp sourceCommit `fef941f` (bespoke 0.2.0, 2026-12-10).
  - That commit is not an ancestor of `main`, and its tree has no `ardor/src/app.rs`: its `get_info` enables tools only — a rebuild from the stamped commit would silently drop the board resource, the `resources` declaration, the UI extension and the `list_projects` `_meta.ui` link, while the card keeps advertising them.
  - The live surface *is* reproducible from `main` (`3cb2592` "MCP Apps project-state board", `76b7699` board extraction-intake view), which is why this doc's base is `main` and the live probe governed throughout.
  - Fix: regenerate the `/opt` specs from a `main`-lineage commit, or land the stamped lineage — an Owner act, named here, not done by this doc.
  - **Landed (2026-12-11):** the group-21 landing rebuilt the `/opt` install from landed `main` and regenerated the specs against it (156 tools, bespoke verify agree). The installed surface is now reproducible from `main`; bespoke's `source_commit` stamp still derives from the mirror checkout's git state rather than the built tree — the contract table plus the live verify are the surface of record.
- **6. Group 21 (localization) + the Tasks wiring — what it closes, and the reconciliation it creates.**
  - **Closed:** ardor had no localization surface at all — the Papakatsu full-English assessment (2026-12-11) ran as hand-built one-off scripts. Group 21 makes it a held capability: workspaces over a build root, the carrier census, the tagged string inventory, the locked glossary, local-engine-only translation/OCR/image jobs (an http(s) endpoint in the engines config is refused at load, in code), the SHA-256 image and artifact ledgers, XUnity pack assembly with the review gate (engine output is DRAFT; only `loc_translation_set` / `loc_translations_import` produce REVIEWED), and coverage verification with template-integrity defects. The fathom → ardor cue has its designed intake: `loc_intake_cue`, census-pending, idempotent per (programme, line), never auto-starting — and, since the fathom-cue JOIN (2026-12-11), its spool form too: `loc_intake_scan` (group 21's 18th tool, adopted whole from the cue programme's staged intake module and renamed into the `loc_*` idiom) ingests the `fathom-translation-cue/1` spool into the same shared work-item store, with Tasks seeding on ingestion.
  - **Closed:** the Tasks extension is the server's first long-work surface — handles created before work, `tasks/get` / `tasks/cancel` / `tasks/update` wired through the guard and the handler, `input_required` as the wire form of the review hold, and in-band degradation (`loc_job_status` / `loc_job_result`) for clients that never negotiated the extension.
  - **Reconciled at landing (2026-12-11):** group 21 was built on branch `pax/ardor-localization-20261211` off `df7fdc0`, whose contract table carries 95 tools; this doc's base lineage carries 138. The landing joined the lineages on `main`: the staged group-21 intake entry was replaced by the full group 21 (the staged `localization_intake_scan` survives only as the re-homed `loc_intake_scan`, 18th tool of the group — no duplicate or shadow registration), the contract census re-ran clean on the joined table (**156 tools in 21 groups**, `tools/check_tool_census.py` OK), this doc's §3 enumeration stands against the joined table, and the `/opt` install + specs regeneration (gap 5) stamp the joined lineage. The landed `get_info` advertises BOTH extensions — the incumbent lineage's UI extension and the localization lineage's Tasks extension — in one extensions map.
- **7. Group 22 (scene building) — what it closes, and the reconciliation it creates.**
  - **Closed:** ardor had no 3D scene surface — group 22 adds the scene-3d/1 document tools (`scene_build_open`, `scene_build_apply`, `scene_build_check`) and the Tasks-backed build jobs (`scene_build_job`, `scene_build_job_status`, `scene_build_job_result`), with the schisma proving embedded in `scene_build_job` (tranche-2 proving; the vendored schisma crate rides this landing, GQ-08).
  - **Reconciled at landing (2026-12-20):** group 22 was built on branch lineage off `18c236b`, whose contract table carries 113 tools (118 on that lineage with group 22); this doc's base lineage carries 156. The landing joined the lineages on `main`: the contract census re-ran on the joined table (**162 tools in 22 groups**), §3's enumeration gains the three ‡ families (reads 71; declarative + output-build 65; append + session-rewind 23), and the smoke census pins 162. A second join the same night (item 8, the panel landing) brought the final census to **167 tools in 22 groups** (reads 76); the GQ-08 vendoring merge was re-based onto that main and re-gated before landing, so the vendored schisma crate and the tranche-2 proving ride this item's landing on top of the 167 surface.
- **8. Avatar transfer + the sprite-motion panel — what it closes, and the reconciliation it creates.**
  - **Closed:** ardor had no avatar or sprite-motion surface — the panel adds `avatar_transfer` (the folded avatar-transfer-core: hierarchy matching, component and blendshape copy, controller adaptation) and the maker console's sprite-motion panel (`sprite_preset_dump`, `sprite_clip_sample`, `sprite_guide_eval`, `sprite_clip_inspect` over the in-tree sprite-motion-core), all as pure document transforms in group 22.
  - **Reconciled at landing (2026-12-20):** the panel was built on branch `pax/ardor-sprite-motion-panel-20261219` (the scene-build lineage off `18c236b`, 123 tools on that lineage); this doc's base lineage carries 156, joined to 162 by the group-22 landing (item 7). This landing joined the panel lineage on `main`: the contract census re-ran on the joined table (**167 tools in 22 groups**), §3's enumeration gains the avatar & sprite-motion panel reads family (reads 76; declarative + output-build 65; append + session-rewind 23), the annotation profiles for all eleven group-22 tools were written into `annotation_profile` at the join (the panel lineage predates the profile machinery), and the smoke census pins 167. This landing carries no schisma vendoring and no tranche-2 proving — those ride the GQ-08 landing (item 7).
- **9. Sprite-motion registry (DESIGN §7) — what it closes, and the reconciliation it creates.**
  - **Closed:** the panel (item 8) was read-only — pure transforms with no persisted state — so the §7 registration flow had no home on the NSFW side of the lane line: the OpenSprite L8 stress run's torogao registration went to meister (the SFW maker) and was refused `lane_mismatch`, because no NTRanch-side §7 registry existed. Ardor now carries the counterpart surface in group 22: `sprite_register` persists one §7 manifest per character on the project spine (a new store document, `sprites.json`; record born `candidate` with this lane's stamp) through the decide() gate under the same manifest rules meister's registry enforces — sha256-canonical hashes, bounded arrays, non-empty entry, provenance named, character in the cast — with the lane polarity reversed (the only label admitted is `nsfw`; an `sfw` entry is refused `lane_mismatch`, its home being the meister store), and `sprite_get` reads the registration back verbatim. Re-registering the identical manifest is idempotent; a changed one is a `conflict`, never an overwrite.
  - **Reconciled at landing (2026-12-21):** the contract census re-ran on the joined table (**169 tools in 22 groups**), §3's enumeration gains the registry read family and the registry declarative-write family (reads 77; declarative + output-build 66; append + session-rewind 23), the annotation profiles for both tools were written into `annotation_profile` at the landing, and the smoke + feature census pins read 169. This landing carries no /opt install: no installed server carries the pair yet, so the gunsmith-published `server.json` / agent card still describe the 167-tool surface until the next deploy.
  - **Open follow-on:** the §1 instructions string as landed carries no scene-building line; the scene branch's drafted line (see §1 drafting notes) is not wired into `ardor/src/instructions.md`. Wiring it means updating the string and re-pinning the limits-test counts — a named follow-on, not done by this landing.
- **10. Cel capability (SK-0702 law) — what it closes, and the reconciliation it creates.**
  - **Closed:** ardor's scene stack could neither author nor prove a cel-shaded scene. Group 22 gains the cel authoring surface: a material (authoring piece/character block, or runtime material object) may carry the frozen cel spec `{base, steps, thresholds, gain, ratios, outline}` as data; `validate()` carries the cel law as named findings (steps ∈ {2,3,4}; thresholds the normalised tables {0.18} / {0.12, 0.30} / {0.12, 0.22, 0.38} or strictly increasing values in (0,1); gain > 0; ratios on the law's table — lit 1.00 / mid 0.78 / shadow 0.58 / deep 0.36 — unless an explicit `ratios_override: true`; SSS and gradient terms forbidden on cel materials; one key light per cel scene; outline width 0.4–1.0 % of the declared subject height); the `cel-stage` scaffold authors a law-abiding cel scene (single key, three cel materials, hull-outlined subjects) through `scene_build_open`; `runtime_export()` emits the cel block unchanged as data — the export a torogao cel route consumes. A still route pointing at torogao's `cel_still` is local-command configuration in `scene-engines.json`, never a code dependency:
    ```json
    {"engines": {"still": {"command": ["/opt/torogao/bin/cel_still", "{file}", "{out}"]}}}
    ```
  - **Closed (the gate):** `scene_cel_census` runs the SK-0702 §9 value census over a rendered PNG with the native pngcodec: distinct subject values, top-8 share, and per-material band presence against the scene's declared cel materials — PASS = ≤ 40 distinct values, top-8 share ≥ 0.95, ≥ 2 band colours present per material; a gradient melt is named in the findings. Planted controls pin both directions (a flat-banded synthetic PNG passes; a gradient synthetic PNG fails with the melt named).
  - **Reconciled at landing (2026-12-24):** the contract census re-ran on the joined table (**170 tools in 22 groups**), §3's enumeration gains the scene-building reads family member (reads 78; declarative + output-build 66; append + session-rewind 23), the annotation profile for the tool was written into `annotation_profile` at the landing, and the smoke + feature census pins read 170. This landing carries no /opt install: no installed server carries the tool yet, so the gunsmith-published `server.json` / agent card still describe the 169-tool surface until the next deploy.
- **Everything else probed needs no work:**
  - The capability declarations (extensions, resources, tools — all backed live and in code)
  - The absence of completions, prompts, logging and experimental declarations
  - The error taxonomy (params `-32602` vs `isError` coded domain refusals)
