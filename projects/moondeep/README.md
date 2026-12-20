# Ardor × MoonDeep — project state

Ardor is MoonDeep's commissioned authoring front-end (Owner ruling
2026-11-26; commissioning record: MoonDeep repo
`docs/ardor-commission.md`). This directory is Ardor-side project
state for that commission, in Ardor's own record shapes:

- `project.json` — the project record (tool group 1/2 surface).
- `canon/` — cast & canon identity records (group 2). Identity is
  locked per D-1410; written canon governs over unruled candidates.
- `pipelines/` — the commissioned Pipeline 4 chain definitions,
  in order (a)–(e).
- `chains/` — `keeper-chain 1.0`-shaped chain records per run
  (asset id, record id, canon references with hashes, verbatim
  prompt pair, checkpoint + sampler parameters, seed, finish
  operations, final SHA-256, verdict with ruling source).

**ARDOR-GAP-1 applies:** the keeper-chain registry/validator as
group-7 tools is Stage 4 build-order work and is not yet in the
shipped server, so chains are held here as canonical-JSON records
by file — the pipelines spec's manual-intake form — until the
tools land and take these records as intake. Verdict ceiling for
every chain in this commission is **candidate**; keeper is the
Owner's eye, recorded as a ruling.
