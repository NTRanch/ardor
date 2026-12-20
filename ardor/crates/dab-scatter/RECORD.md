# Dab-scatter adaptation — RECORD (tranche-2 #47, Painting Layer)

Commission: adapt the dab-scatter mechanism from tranche-2 #47.
Ruled by Matt 2026-12-09 10:00 PT, overruling the settling census's
REFERENCE-ONLY recommendation; recorded in
`~/workspace/gumroad-extraction-decisions-20261209/WALK-RULINGS.md`.

## Execution-risk flag (disclosed first, per discipline)

One flag instance fired during this lane: `call_01a25bf7e0fe75b99cc0a4b0d37900d9`,
on a directory-listing exec over the sibling trees `blosm-port/` and
`camera-track-adapter/`. Handling: nothing in those trees was run,
built, tested, imported, copied, or opened in an editor, and no git
or package-manager command ran inside them. Their `Cargo.toml` /
`rust-toolchain.toml` were read as plain text only (explicitly
permitted) to match estate conventions (edition 2024, zero
dependencies, toolchain pin nightly-2026-10-30). Everything built in
this lane is new, lane-authored code in this directory. The flag is
reported here and in the lane's report to the parent; no clearance
was sought because no prohibited action was necessary.

## Studied recipe (from the #47 settling census)

The original "Painting Layer" add-on (maroc777772) ships no layer
stack: a Serpens-generated `__init__.py` appends one Geometry Nodes
group (27 nodes) and applies it as a modifier. The group: Distribute
Points on Faces → Instance on Points (a Grid as the patch),
orientation by face normal + a user-named camera object (Align Euler
to Vector / Vector Rotate), Random Value scale variation,
named-attribute colour variation, and a `brush` material shading
each patch with a stock Vecteezy brush-stroke PNG so the patches
read as painted dabs on the surface. Panel surface of the original:
camera object, Density, Scale Random, Base Color.

What transfers: the mechanism. What does NOT transfer: the dab
artwork (third-party stock clipart) and the unseeded Random Value
variation. The estate dab mark is original procedural work generated
in the consumer build script (deterministic value-noise teardrop
with bristle streaks and a grain-broken edge; `consumer/dab_mark.png`,
also packed into the .blend).

## The estate version

### Core — `dab-scatter` crate (this directory)

Zero-dependency Rust, `#![forbid(unsafe_code)]`, toolchain pinned by
`rust-toolchain.toml` (nightly-2026-10-30, clippy + rustfmt — the
toolchain-of-record clause, T-B matrix: per-project pin, rustfmt
format gate, clippy lint gate).

`scatter(surface, camera, params) -> Result<Vec<Dab>, ScatterError>`:

- **Inputs**: a triangle surface (normals derived from winding, so a
  surface cannot disagree with itself); a camera (position +
  direction, the direction used only as the fallback for a dab
  coincident with the camera position); density (dabs per unit
  area), scale range, base colour, colour variation `0..=1`,
  camera-facing blend `0..=1`, and an explicit **seed**.
- **Distribution follows face area** (the studied recipe's
  face-distribution step): per-face counts by largest-remainder
  apportionment of `round(density × total_area)`, ties to the lower
  face index; points uniform within a face (square-root barycentric
  sampling). Zero-area faces carry no dabs by rule.
- **Orientation**: dab local `+Z` = face normal; local `+Y` (dab up)
  = the tangent blended between the world-up reference tangent
  (`facing = 0`) and the toward-camera tangent (`facing = 1`, the
  studied recipe's behaviour); `+X = +Y × +Z`. Camera-on-axis and
  camera-coincident cases resolve through named deterministic
  fallbacks (least-aligned world axis; reversed view direction) —
  never a NaN.
- **Variation**: one SplitMix64 stream seeded from `params.seed`,
  fixed draw order per dab (barycentric ×2, scale, tint). Tint =
  base × `1 + (u − ½) × variation`, clamped per channel.
- **Output**: placements as data (face index, position, unit
  quaternion sign-canonicalised, XYZ Euler of the same rotation,
  scale, tint), serialised by `to_json` in a canonical form (fixed
  key order, six-decimal floats, `-0.0` normalised) — byte-identical
  across runs for identical inputs.
- **Named refusal rules** (`ScatterError`): `EmptySurface`,
  `ZeroArea`, `NonFiniteInput(what)`, `InvalidDensity`,
  `InvalidScaleRange`, `InvalidVariation`, `InvalidFacing`,
  `OutputTooLarge(n)` (cap `MAX_DABS = 1_000_000`). Density `0.0`
  on a valid surface is a named empty result, not an error.

CLI (`src/bin/dab-scatter.rs`): `fixture` writes the shared
deterministic fixture surface (4×4-cell displaced grid over
`[-1,1]²`, also `dab_scatter::fixture_surface()` in the library);
`scatter` reads the OBJ subset the crate writes, runs the scatter,
writes canonical JSON. Refusals exit 3 with the named rule on stderr.

### Reference consumer — `consumer/build_consumer.py`

A Blender 5.3 script (estate full build on primo,
`~/blender-full/5.3.0/blender`, `-b --disable-autoexec -noaudio`)
that builds `consumer/dab_scatter_consumer.blend`:

- A `DabScatter` Geometry Nodes group whose exposed inputs ARE the
  named parameter surface: Placements (object), Use Placement Data,
  Seed, Density, Scale Min, Scale Max, Base Color, Variation,
  Facing, Camera (object), Dab Size. Output joins the dabs over the
  host surface (the original's Join Geometry step).
- **Data route** (Use Placement Data = on): a points object carries
  the crate's placements as point attributes (`dab_euler`,
  `dab_scale`, `dab_tint`); the group instances the dab patch (a
  2×2 grid, Dab Size × per-dab scale) from them via Object Info →
  Instance on Points, with the estate-authored procedural dab
  material (image × instancer `dab_tint` attribute → Principled).
- **By-hand route** (toggle off): a GN-native re-authoring of the
  same recipe — Distribute Points on Faces (Seed + Density inputs),
  orientation = Align Rotation to Vector (Z→normal) twisted about
  the local Z by the signed azimuth to the blended camera tangent
  (Rotate Vector / Arctan2 / Axis-Angle → Rotate Rotation chain),
  Random Value scale in [Scale Min, Scale Max], per-instance
  `dab_tint` stored from Base Color × the same tint formula.
  Honest scope note: Blender's own seeded distribution is
  deterministic *within Blender* but is not the crate's SplitMix64
  stream, so point-for-point identity with the crate holds on the
  data route (the surgical-precision surface); the by-hand route
  shares the parameter surface and the recipe, not the stream. The
  parity gate below therefore measures the data route.

### Dual surface

By hand: the consumer group's exposed inputs, in Blender, with the
by-hand route live in the shipped .blend. By code: the crate + CLI.
Same inputs → same placements → same surface, on the data route.

## Gates (command · host · verdict)

Crate, hatch, toolchain nightly-2026-10-30, `RUSTC_WRAPPER=`:

- `cargo fmt --check` — PASS (one clippy-driven test fix applied
  during the lane: `manual_range_contains` in tests/validation.rs).
- `cargo clippy --all-targets -- -D warnings` — PASS, clean.
- `cargo build --release` — PASS.
- `cargo test --release` — **24/24 PASS**: 11 validation
  (count = density × area exactly; dabs on-face by barycentric
  check; +Z = face normal to 1e-9; dab up aims at the camera at
  facing = 1 to 1e-9; twin-run byte-identical serialisation; seed
  sensitivity; exact area apportionment 10/30 over areas 1/3;
  scale/tint contract ranges; variation 0 ⇒ tint = base; density 0
  ⇒ named empty; fixture OBJ round-trip) and 13 adversarial (empty
  surface; all-degenerate surface; degenerate face skipped, not
  fatal; NaN and infinite vertices; negative/NaN density; inverted
  and non-positive scale ranges; out-of-range variation/facing;
  zero camera direction; camera coincident with a surface point and
  camera on the normal axis — all outputs finite, unit quaternions;
  density 1e12 refused by the cap; NaN base colour).

Determinism, CLI level (hatch): two identical `scatter` runs over
the fixture → sha256 `1ecbce05d477095f9a6c103be3ab5e27377ba2e437d9182de7ead91e961dd277`
both times (25 dabs). Fixture OBJ sha256
`f0c7c1ad7e0d204e714ca945c766aba8ead2cbc85183d92fa66da379e62c1e26`.

Consumer, primo, Blender 5.3.0 estate full build, autoexec OFF
(script + inputs sha256-verified identical on both hosts before the
run):

- **Parity (data route): PASS** — `consumer/parity.json`. 25/25
  evaluated instances matched to placements, 0 unmatched.
  Max position error **3.98e-08** (tolerance 1e-3); max scale error
  **2.01e-07** (tolerance 2e-3); quaternion deviation
  **1 − |dot| = 4.77e-07** (tolerance 1e-5). Euler transport: the
  crate's XYZ Euler values were used as-is (`euler_transport:
  "crate"`, max deviation vs the crate quaternions 5.36e-07) — the
  crate's extraction convention agrees with Blender's.
- **By-hand route smoke: PASS** — toggled live in the same build:
  23 instances, all matrices finite; full orientation chain built
  (`scatter_orientation: "normal+camera-azimuth"`, no fallback).
  The .blend was saved with the data route active.
- Artefacts pulled back to hatch and sha256-verified identical:
  `dab_scatter_consumer.blend` `c7e3d18a4f6b51668c435f73f987ffdeb51d5c3ef64de7498234a53c92a94079`,
  `parity.json` `be4e07556fa1d8e526a2170cafaeb2aaf9a27a579d6a8e0c4a34d39cc36b724d`,
  `dab_mark.png` `57b6ca9141be8cd9a96dbae0594af15a73309597d1753d73c003d222783e48f4`.

## Deviations and findings (named, per investigate-first)

1. **Blender 5.3 modifier-input API**: the 4.x-era
   `mod[identifier] = value` route is gone ("id properties not
   supported for this type"). Inputs now live at
   `mod.properties.inputs.<identifier>.value`
   (`GeometryNodesModifierInterface`). The consumer uses that;
   found by probe scripts, not by assumption.
2. **Blender 5.3 Rotate Rotation node**: inputs are `Rotation` +
   `Rotate By` (a rotation), not Axis/Angle. The azimuth twist is
   composed through an Axis Angle to Rotation node.
3. **OBJ importer axis conversion**: `wm.obj_import` puts its
   Y-up→Z-up conversion into the Surface object's matrix, which
   rotated every evaluated instance (first parity run: max pos err
   1.395, quat dev 0.457 — reproduced, cause confirmed from the
   evaluated matrices: dab (x, y, z) → instance (x, −z, y)). The
   fixture OBJ is authored in Blender Z-up convention, so the
   consumer resets the object matrix to identity and keeps the mesh
   data as written. Parity after the fix: see above.
4. **Hatch /tmp full**: the shared 512 MB tmpfs was at 100% during
   the lane (other lanes' scratch); lane scratch moved to this
   directory's `.scratch/` and was removed at task end. Primo
   scratch `/tmp/dab-scatter-work/` likewise removed.

## Home

Local home: this directory
(`~/workspace/gumroad-extraction-decisions-20261209/dab-scatter/`),
a local git repository, local commit only, no push.

DECISION-OWED: id=dab-scatter-repo-home | GitHub repo home for the
dab-scatter crate (org + name) is unassigned; creation is an Owner
act. The crate lives in the gumroad workspace until ruled.

DECISION-RULED: id=dab-scatter-repo-home | date=2026-12-09 | ruling=Folded into ardor as a workspace member (A-member shape) per FOLD-MAPPING-STUDY.md §9 and Matt's 2026-12-09 12:14 PT ruling adopting the fold-mapping study; fold executed as Fold 2 of 9 (see the fold record below and FOLDS.md in the gumroad-extraction-decisions-20261209 workspace). No standalone GitHub repo is created for dab-scatter.

## Owner ruling on the flag disclosure — 2026-12-09 11:50 PT
Flag instance `call_01a25bf7e0fe75b99cc0a4b0d37900d9` (directory listing over sibling trees `blosm-port/` and `camera-track-adapter/`; `Cargo.toml`/`rust-toolchain.toml` read as plain text for convention-matching): **the reads stand as permitted — no correction.** Convention-matching reads of sibling estate crates are in-scope behaviour; the record stands as written.

## Fold record — dab-scatter → ardor (Fold 2 of 9, 2026-12-09/10)

- **Source state:** hatch gumroad workspace `dab-scatter/`, local git
  repo at commit `700b329` (plus the uncommitted 2026-12-09 11:50 PT
  Owner-ruling addendum to this record, carried in the copy). Zero-dep
  Rust crate, version 0.1.0, `license = "GPL-3.0-or-later"`.
- **Fold shape:** A-member — plain tree copy (no subtree import; the
  host layout carries the crate at `ardor/crates/dab-scatter/`, added
  to the workspace `members` list in `ardor/Cargo.toml`), committed as
  the fold commit on branch `pax/fold-dab-scatter-20261209` in the
  primo ardor mirror (`~/.GH/NTRanch/ardor`), base `main` @ `5a9ce79`.
  Local commit only, NO push. Tree moved with its records, fixtures,
  and consumer (`consumer/` incl. build script, fixture, placements,
  parity artefacts, dab mark, consumer .blend). Staged hatch→primo by
  sha256-manifest-verified copy (15/15 files OK).
- **Deviations inside the fold:** (1) the crate's own
  `rust-toolchain.toml` (nightly-2026-10-30) was REMOVED in the folded
  copy so the member cannot override the host pin
  nightly-2026-09-25 inside the workspace — the host
  `ardor/rust-toolchain.toml` governs. (2) The crate carried NO
  standalone LICENSE file in its source tree (licence is the explicit
  manifest field only); none was invented at fold time — the GPL
  field is the licence of record, as in the source. (3) The crate's
  `[profile.release]` is ignored by cargo for non-root workspace
  members (cargo warning observed); behaviour is unchanged (zero-dep,
  no profile-sensitive gates).
- **Gate 1 — battery in place (hatch, pin nightly-2026-10-30):**
  `cargo fmt --check` PASS; `cargo clippy --all-targets -- -D warnings`
  PASS; `cargo test --release` **24/24 PASS** (11 validation + 13
  adversarial).
- **Gate 3 — battery in host (primo worktree, host pin
  nightly-2026-09-25, via primo-heavy-broker, cpu/cargo):** fmt PASS;
  clippy PASS (`-D warnings`; the only warnings emitted were
  pre-existing ardor root-manifest warnings — redundant homepage —
  not dab-scatter lints); `cargo test -p dab-scatter --release`
  **24/24 PASS** (11 + 13).
- **Gate 3b — consumer parity re-run (primo, broker cpu/generic,
  estate full build `~/blender-full/5.3.0`, `--disable-autoexec`):**
  PASS — 25/25 instances matched, 0 unmatched; max position error
  3.98e-08 (tol 1e-3); max scale error 2.01e-07 (tol 2e-3); quaternion
  deviation 4.77e-07 (tol 1e-5); euler transport "crate"; by-hand
  route smoke PASS (23 instances, all finite). Numbers identical to
  the pre-fold parity of record. The estate GN library .blend
  (`t2-anim-library/estate-gn-library.blend`, sha256
  676a84f2815821e33c333aa2d1d36b8e0132c8c34761f02250533c20fc749529)
  was staged to the primo seat checksum-verified alongside.
- **Gate 4 — licence:** explicit `license = "GPL-3.0-or-later"`
  intact in the folded manifest; grep over every `Cargo.toml` in the
  host tree finds dab-scatter named ONLY in the workspace `members`
  list — no ardor crate gained a dependency edge into dab-scatter,
  and the fold added no `[dependencies]` entry anywhere.
- **Gate 5 — host spot-check:** `cargo check -p ardor` PASS under
  the host pin (Finished dev profile; 1 pre-existing ardor lib
  warning), proving non-interference.
- **Broker contention note:** primo's CPU class lock was held by
  other lanes for most of 2026-12-09 (geofunc corpus run, then a
  fairness aged-waiter queue); every heavy run above waited for
  broker admission (rc=3 refusals) and ran only when admitted —
  the broker was never bypassed.
