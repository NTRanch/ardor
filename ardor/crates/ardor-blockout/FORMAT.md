# ardor-blockout/1 — format and semantics

The blockout data format for ardor, and the contract the `ardor-blockout`
crate implements. Clean-room adaptation of the Cyclops Level Builder
design (MIT, Copyright 2023 Mark McKay): mechanisms re-implemented from a
studied specification, no code copied. The estate command-stack standard
governs editing: every mutation is a named command (see §5).

## 1. Data model

A **scene** is an ordered set of **blocks**. A block is:

- a unique **name** (`[A-Za-z0-9_~-]{1,64}`; `~` is reserved for generated
  fragment names, see §5),
- exactly one **convex volume** in scene space,
- inherent **collision** settings: kind (`none` | `static`), layer, mask.

A **convex volume** is a closed convex polyhedron, stored as a vertex
list and a face list. Each face is a plane (unit outward normal `n`,
offset `d`; the interior half-space is `n · p <= d`) plus an ordered
vertex loop, wound counter-clockwise seen from outside, plus a material
index (`-1` = none). In memory, volumes are kept in a **canonical form**
(vertices sorted lexicographically, loops rotated to start at their
smallest vertex index, faces sorted by plane then loop), so equal
geometry built by the same operations is bit-identical.

A volume is **valid** when: counts are within the limits (§4); all
coordinates are finite; every face loop has distinct in-range indices;
every face is planar; every loop is convex and outward-wound; every
directed edge is shared by exactly one other face in the opposite
direction (closed); every vertex satisfies every face half-space
(convex); and the signed volume exceeds `MIN_VOLUME`. Validation is a
named refusal (`invalid volume: <check>`), never a repair.

## 2. Geometry and tolerances

All geometry is f64. One tolerance policy applies everywhere:

- `EPS_PLANE = 1e-9` — plane distance tolerance (world units),
- `EPS_POINT = 1e-9` — point coincidence tolerance,
- `MIN_VOLUME = 1e-12` — smallest non-degenerate volume.

**Construction.** Boxes and prisms are built from their half-space sets:
hull points are the triple-plane intersections satisfying every
half-space, and each face loop is those points sorted angularly around
the face centroid. Prisms refuse a non-planar or non-convex base.
Point-set hulls (merge, move-vertices, grid snap) use an incremental
beneath-beyond hull with coplanar triangles merged into polygon faces;
degenerate point sets (fewer than 4 distinct points, collinear,
coplanar) are refused.

**Booleans** are sequential half-space splitting against the other
volume's face planes, in canonical face order:

- `A.subtract(B)` — for each face plane of B: the part of the running
  volume outside that plane is emitted as a fragment; the part inside
  continues. The fragments are disjoint, convex, and their union is
  exactly A ∖ B. A face created against a tool face takes the tool
  face's material.
- `A.intersect(B)` — A clipped by all of B's half-spaces.
- **Merge is hull-union**, not CSG union: the merged volume is the
  convex hull of the sources' points, so concavities between merged
  blocks are filled. (This is the studied design's semantic.)
- `cut(plane)` — intersect with one half-space.

## 3. Text format

```text
ardor-blockout 1
# comments start with '#'; blank lines are ignored
block <name> <none|static> <layer> <mask>
v <x> <y> <z>
...
f <material> <i0> <i1> <i2> [i3 ...]
...
end
```

- The first non-comment line must be exactly `ardor-blockout 1`.
- One `block` section per block; `v` lines (all vertices) precede `f`
  lines (all faces). Face indices refer to the block's vertex list.
- Face loops must be wound counter-clockwise seen from outside.
- Floats are written in Rust's shortest-round-trip form (`1`, `0.5`,
  `0.30000000000000004`); parsing reproduces the identical floats.
- The writer emits blocks in name order and volumes in canonical form,
  so serialising a parsed scene reproduces the input bytes when the
  input was canonical, and always reaches a fixed point after one pass.
- Every block is fully validated on read (§1). A file that violates the
  grammar, the limits, or validity is refused with a named error:
  `parse error at line N: ...`, `unsupported format version ...`,
  `limit exceeded: ...`, `invalid volume: ...`, `duplicate block
  name ...`, `invalid block name ...`.

### Worked example (a tetrahedron, volume 4/3)

```text
ardor-blockout 1
block tet static 1 1
v 0 0 0
v 2 0 0
v 0 2 0
v 0 0 2
f -1 0 2 1
f -1 0 1 3
f -1 0 3 2
f -1 1 2 3
end
```

## 4. Named limits

| Limit | Value | Refusal |
|---|---|---|
| blocks per scene | 1024 | `limit exceeded: blocks per scene` |
| vertices per block | 512 | `limit exceeded: vertices per block` |
| faces per block | 512 | `limit exceeded: faces per block` |
| vertices per face | 64 | `limit exceeded: vertices per face` |
| faces per boolean operand | 128 | `limit exceeded: faces per boolean operand` |
| undo history | 1024 commands | `limit exceeded: undo history` |
| block name length | 64 | `invalid block name ...` |

## 5. Commands

All editing goes through commands on a `CommandStack`; there is no
direct-mutation path. A command is a data payload (parameters plus
captured before/after scene snapshots). Undo restores the before
snapshot and redo restores the after snapshot, so both are
byte-identical by construction, and redo replays the captured result
rather than recomputing. `CommandList` composes commands: children
execute in order, undo in reverse; a refusal mid-list rolls the list
back, so a composite never applies partially.

| Command | Effect |
|---|---|
| `add_block` | add a block (name, volume, collision) |
| `remove_blocks` | remove blocks by name |
| `translate_blocks` | translate blocks by an offset |
| `move_vertices` | displace vertices, re-hull the block (a vertex moved inside the hull drops out) |
| `move_face_planar` | move one face's plane along its outward normal (canonical face index) |
| `subtract_block` | targets replaced by fragments `<target>~<n>`; tool consumed; untouched targets unchanged |
| `intersect_block` | target replaced by target ∩ tool; tool consumed; empty intersection removes the target |
| `merge_blocks` | sources replaced by their hull-union under a new name |
| `clip_block` | split a block on a plane into `<name>~lo` / `<name>~hi`; a plane that does not cut is refused |
| `snap_blocks_to_grid` | snap all vertices to a grid and re-hull; a collapsing block is refused |
| `set_collision` | replace a block's collision settings |

Boolean and hull commands validate their operands first: a block whose
volume is not a valid convex volume is refused as an operand
(`invalid operand for <op>: ...`), and operands over the face limit are
refused (`limit exceeded: faces per boolean operand`).

## 6. Snapping

- **Grid**: step = `unit * 2^power_of_two`, optionally divided by
  subdivisions; a coordinate snaps by `floor(x / step + 0.5) * step`.
  Grids are world-axis-aligned. (The studied design also has an
  arbitrary grid transform and an angle snap; neither is carried in
  this version — the command vocabulary has no rotation edits, and
  fleet blockout grids are axis-aligned.)
- **Vertex**: nearest vertex within a world-space radius, ties broken
  by scene scan order. (The studied design's radius is in screen
  pixels — a viewport property with no meaning on a code surface; the
  world-space radius is the named equivalent.)

## 7. Not carried from the studied design

- Interior-pointing face normals (this crate uses outward normals).
- Selection state and active-element indices (editor-surface state,
  not scene data).
- Per-face UV transforms, face colours, lightmap UVs (rendering data;
  the blockout format carries material indices only).
- The one-sided overlap pre-test (this crate's subtraction needs no
  pre-test; the splitting decomposition is exact for convex operands).
- Sphere/stair/cylinder convenience constructors and the glTF / scene
  exporters (engine-side concerns; consumers read volumes directly).
