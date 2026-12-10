# FALLOFF — the coverage-falloff mechanism, adapted on its own (tranche-2 #41)

**Ruling:** Matt, 2026-12-09 09:59 PT — ADAPT the falloff idea on its
own; the #41 coating add-on itself stays REFERENCE-ONLY. Recorded in
`WALK-RULINGS.md`. **Status: BUILT + GATED.** Crate home (local):
`falloff/` in this workspace, git commit `7a52ec7` (local only, no
push). Repo home: DECISION-OWED (below).

## 1. The studied chain (measured, not inferred)

The census summary left the chain's wiring and several parameters
unmeasured, so the group was re-opened read-only (primo estate full
build, Blender 5.3.0, `-Y` autoexec off; payload SHA-256
`b1a76bce…` matches the census). The falloff sub-chain of the
"Procedural Coating Effect" group (49 nodes), traced link by link
with socket indices:

1. Points are distributed on faces (Poisson, Density 10, Density
   Max 20000, Seed 0); each point's Position is captured.
2. `d = |captured position − Empty.001 location|` (Vector Math
   DISTANCE; Object Info in ORIGINAL space). Demo Empty.001:
   location (−1.544, 0.2634, 1.6389), **uniform scale 1.4514**.
3. Noise Texture 3D at the point position: **Scale 4.0, Detail 4.5,
   Roughness 0.36666667, Lacunarity 2.0**; its Color output is
   converted to a scalar and **0.4 is added** (Math ADD).
4. Mix (RGBA, factor **0.45833334**, uniform): `f = (1−F)·d + F·(n + 0.4)`.
5. **SUBTRACT, socket order decisive:** `Object Info.Scale → in[0]`,
   combined field → in[1] — i.e. `s = width − f` with width = the
   Empty's scale. (The reverse reading — field minus width — was
   considered and is excluded by the indexed link dump.)
6. Gate: `GREATER_THAN 0` multiplied back onto `s` ⇒ `g = max(s, 0)`
   with 0 staying 0.
7. Float Curve through **(0, 0), (0.14545478, 0.7875005), (1, 1)**
   (AUTO handles), input clamped to the domain.
8. `radius = curve(g) × 4 / 100 = 0.04 · curve(g)` → Points to
   Volume Radius (Voxel Size 0.02) → Volume to Mesh (Threshold 0.1)
   → joined back over the base mesh.

So the whole mechanism is: **thickness(point) = 0.04 · curve(max(
width − [(1−F)·d + F·(noise + 0.4)], 0))** — surface accumulation
that gathers where the anchor's reach says and breaks up the way
the noise says. In the original, coverage is implicit (radius 0 ⇒
the point contributes nothing to the volume).

## 2. The primitive (clean-room)

Crate `falloff` v0.1.0 — zero-dependency Rust, `#![forbid(unsafe_code)]`,
edition 2024, toolchain pinned `nightly-2026-10-30` (the T-B matrix
pin; rustc 1.101.0-nightly). It emits the **accumulation field** as
data: per surface point, `coverage ∈ [0, 1]` (the shaped falloff)
and `thickness = coverage × max_thickness`.

Design decisions, each a deliberate deviation from the original:

- **Seeded estate noise.** Blender's hash noise is unseedable and
  Blender-only; a field built on it cannot be reproduced outside
  Blender. The crate's fBm is integer-lattice value noise
  (SplitMix-mixed hashes, quintic fade, fixed-order `f32`), with
  Blender-shaped parameters (float `detail` with a fraction-weighted
  final octave, `roughness`, `lacunarity`), amplitude-normalized to
  [0, 1]. Same inputs → byte-identical field, on any host.
- **Anchor = point + explicit `width`.** The original smuggled the
  reach in as the driver Empty's scale; here both are named inputs.
- **Curve = monotone cubic (Fritsch–Carlson)** through caller
  control points, y restricted to [0, 1] by contract, so coverage
  is in [0, 1] by construction; input clamped to the domain, as
  Blender's curve mapping clamps.
- **Coverage is its own datum**, separated from thickness (the
  original fused them into radius). A shader or baker can consume
  coverage alone; the shell consumer uses both.
- **Normals** are part of the surface contract (validated: finite,
  non-degenerate) but, faithfully to the studied chain, do not
  enter the field. A normal-bias term (snow settling on up-facing
  surfaces) is named future work, not silent scope.
- **Contracts refuse, never clamp silently:** empty or >1,000,000
  point surfaces, non-finite positions/normals/anchor/width,
  near-zero normals, `mix_factor` outside [0, 1], noise scale ≤ 0,
  detail outside [0, 24], roughness outside [0, 1], lacunarity ≤ 0,
  negative max_thickness, and malformed curves (too few points,
  non-increasing x, y outside [0, 1], non-finite) each return a
  named typed error. No output is ever NaN for validated inputs.

Formats: surface text (`px py pz nx ny nz` per line), params text
(`key = value`, all keys required, unknown/duplicate keys refused),
field binary `ACCF` v1 (magic, u16 version, u32 count, LE `f32`
pairs) and an exact field text form (Rust `f32` Display is
shortest-round-trip). CLI: `falloff field --surface S --params P
--out F.accf [--text F.txt]`, exit codes 0/2/3/4.

## 3. Dual surface

- **By code:** the crate + CLI above; the parameter surface is the
  params file / `FalloffParams` struct — every control named.
- **By hand:** the reference consumer GN group **"Accumulation
  Shell"** (in `fixtures/consumer.blend`, built by
  `consumer/apply_field.py`). Its exposed group inputs ARE the
  parameter surface — Geometry, Coverage Cutoff, Voxel Size,
  Volume Threshold, named and ranged — plus a documented attribute
  contract (`acc_coverage`, `acc_thickness`, POINT-domain floats).
  Internals: Mesh to Points gated by `acc_coverage > cutoff`, the
  thickness attribute driving **Points to Volume's Radius — the
  same socket the original drove** — then Volume to Mesh joined
  over the input. (First build wired thickness to Mesh to Points'
  Radius instead; the shell ballooned to extent 2.996 on a 2.0
  fixture, the miswire was diagnosed from the evaluated bounds, and
  the fix is the sentence you just read.) Same field + same group
  inputs → same shell.

## 4. Gates (all run 2026-12-09, hatch unless noted)

- `cargo fmt --check` — PASS.
- `cargo clippy --all-targets -- -D warnings` — PASS, 0 warnings.
- `cargo test` — **16/16 PASS**: 8 validation (hand-computed
  distance-only field, studied-curve endpoints/monotonicity, fBm
  range + seed sensitivity, exact format round-trips), 7 adversarial
  (every refusal in §2, corrupt-file cases with named lines/keys),
  1 determinism (repeated computation byte-identical, with a
  coverage-spread sanity assert so the equality is not vacuous).
- **Determinism across processes:** two independent CLI runs over
  the fixture → identical SHA-256 in both forms: binary
  `e3223c23a80c329a27fa612fbc1613d87ec3bed08406b8a2c171d04ea1ba7387`,
  text `efba77ae19f6692560f463ab802cc0b319587a1e110b8e00d4230ede220e550a`.
- **Consumer parity (primo, Blender 5.3.0 full build, `-Y`):**
  fixture = unit icosphere, subdivisions 3, 162 vertices; studied
  parameters (params in `fixtures/params.txt`; the anchor re-placed
  on the demo ray at 1.35 units for the unit fixture). A probe
  group displaces each vertex along its normal by its
  `acc_thickness` value *inside* GN; the verifier compares the
  evaluated probe against the crate field. **PASS**, measured:
  points 162, points with coverage 109, max displaced-position
  diff **3.70e-08**, max coverage diff **2.97e-08**, max thickness
  diff **1.73e-09** — all inside the stated 1e-6 tolerance. The
  evaluated shell: 4,760 vertices / 4,728 faces, max extent 2.0354
  against the fixture's 2.0 (a thin shell, as the field dictates).
  (An earlier Mesh-to-Points probe design failed honestly:
  evaluated point clouds do not survive `to_mesh()` — 0 vertices,
  attributes gone. The displacement probe replaces it and is the
  stronger proof: the group must consume the field to move the
  vertices.)

Fixture evidence kept in `falloff/fixtures/`: `surface.txt`,
`params.txt`, `field.accf`, `field.txt`, `fixture.blend`,
`consumer.blend`. Consumer scripts in `falloff/consumer/`.

## 5. Exposure / execution notes

The add-on zips were never installed or executed; the `.blend`
payload (hash-verified against the census) was opened read-only in
headless Blender with autoexec off, on primo, in scratch that has
been deleted. Primo Blender runs were short headless reads/builds
of the census class (seconds), not brokered heavy compute. Hatch
`/tmp` filled during the lane (512 MB tmpfs); scratch moved to the
workspace and was removed at task end.

DECISION-OWED: id=falloff-repo-home | the crate's repo home (org +
name) — it currently lives as a local-only git repo at
`falloff/` in this workspace, commit `7a52ec7`; no remote exists
and nothing was pushed.

## 6. Fold — falloff → ardor (2026-12-10)

DECISION-RULED: id=falloff-repo-home | the crate's repo home is
ardor, as workspace member `crates/falloff` — per
FOLD-MAPPING-STUDY.md §8 and the fold below (FOLDS.md, Fold 1).
The DECISION-OWED above is closed.

- **Shape:** A-member (ardor workspace member, own fields —
  cinematic-core precedent). Plain tree copy (no subtree import)
  into `ardor/crates/falloff/` in a fresh worktree of the primo
  ardor mirror (`~/.local/share/pax/fold-falloff-20261209/wt`),
  branch `pax/fold-falloff-20261209`, base `main` @ `5a9ce79`
  (the same base as fold 2). The crate's git history is not
  embedded — the fold commit is the import. Local commit only,
  NO push.
- **Staging (gate 2):** the originally stopped lane had already
  staged the crate and the members edit on a divergent local
  base (`a2ec125`); this lane re-derived the primo audit
  firsthand, checksum-verified the staged crate against the
  hatch source of record (**20/20 files OK**), then re-based the
  uncommitted branch onto `main` @ `5a9ce79` and re-applied the
  members edit. Tree carries src, tests, fixtures, consumer
  scripts, and this record (as in-tree `RECORD.md`).
- **Gate 1 (in place, hatch, pin nightly-2026-10-30):** fmt
  PASS · clippy `-D warnings` PASS · `cargo test` **16/16**
  (validation 8, adversarial 7, determinism 1).
- **Gate 3 (in host, primo worktree, host pin
  nightly-2026-09-25, broker cpu/cargo):** fmt PASS · clippy
  PASS · `cargo test -p falloff --release` **16/16** (8 + 7 +
  1) — identical.
- **Gate 3b (consumer parity re-run, primo, broker cpu/generic,
  estate full build `~/blender-full/5.3.0`, `-Y`):** PASS —
  the folded release binary regenerated the field byte-identical
  to the fixtures of record (accf sha256 `e3223c23…`, text
  `efba77ae…`); probe parity: points 162, points with coverage
  109, max displaced-position diff 3.70e-08, max coverage diff
  2.97e-08, max thickness diff 1.73e-09 (tol 1e-6); shell 4,760
  vertices / 4,728 faces, max extent 2.0354 — identical numbers
  to the pre-fold parity of record (§4).
- **Gate 4 (licence):** explicit `license = "GPL-3.0-or-later"`
  and `version = "0.1.0"` intact in the folded manifest; no
  `workspace = true` inheritance anywhere in it (grep-verified);
  grep over all host manifests finds falloff named ONLY in the
  workspace `members` list — no dependency edge.
- **Gate 5 (host spot-check):** `cargo check -p ardor` PASS
  under the host pin.
- **Gate 6:** DECISION-RULED above.
- **Gate 7:** this section + the FOLDS.md Fold 1 section.
- **Deviations:** (1) the crate's own `rust-toolchain.toml`
  (nightly-2026-10-30) was removed in the folded copy so it
  cannot override the host pin inside the workspace (fold-2
  precedent); (2) the member-dir `Cargo.lock` was dropped — the
  workspace root lock governs (fold-5 precedent); (3) the source
  crate carried NO standalone LICENSE file — none was invented;
  the explicit GPL manifest field is the licence of record
  (fold-2 precedent); (4) the branch was re-based from the
  stopped lane's `a2ec125` onto `main` @ `5a9ce79` before any
  commit (see Staging). Broker note: gate 3 waited through five
  C-3b fairness refusals (~5 min) before admission; the broker
  was never bypassed.
- **Source removal:** the hatch source copy `falloff/` was
  removed after all gates went green (the move is a move).
