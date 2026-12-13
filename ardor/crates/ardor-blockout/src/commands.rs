//! The concrete command vocabulary. Every command is a data payload:
//! public parameter fields plus the snapshot state captured at first
//! execution. Commands validate and compute before they mutate; a
//! refused command leaves the scene untouched (the execute wrapper also
//! restores the before snapshot on any refusal).
//!
//! Command semantics carried from the studied design:
//! - `subtract_block` replaces each target with the fragments of
//!   target-minus-tool and consumes the tool block; fragments are named
//!   `<target>~<n>` in split order. A target the tool does not touch is
//!   left exactly as it was.
//! - `intersect_block` replaces the target with target∩tool and consumes
//!   the tool; an empty intersection removes the target.
//! - `merge_blocks` is the studied hull-union: the merged block is the
//!   convex hull of all source points (concavities are filled — this is
//!   a semantic of the studied design, not an approximation of CSG union).
//! - `move_vertices` re-hulls: the block becomes the convex hull of its
//!   displaced point set, so a vertex moved inside the hull drops out.
//! - `clip_block` splits a block on a plane into `<name>~lo` (the
//!   `normal · p <= d` side) and `<name>~hi`.

use crate::command::{Command, Snapshots};
use crate::error::{Error, Result};
use crate::scene::{Block, Collision, Scene, validate_name};
use crate::snap::Grid;
use crate::vec3::{Plane, Vec3};
use crate::volume::{ConvexVolume, MAX_BOOLEAN_OPERAND_FACES};

/// Validate a boolean/hull operand and clone it.
fn operand(scene: &Scene, name: &str, op: &'static str) -> Result<ConvexVolume> {
    let block = scene.get(name)?;
    block.volume.validate().map_err(|e| Error::InvalidOperand {
        op,
        detail: format!("block {name:?}: {e}"),
    })?;
    if block.volume.faces.len() > MAX_BOOLEAN_OPERAND_FACES {
        return Err(Error::LimitExceeded {
            what: "faces per boolean operand",
            limit: MAX_BOOLEAN_OPERAND_FACES,
            actual: block.volume.faces.len(),
        });
    }
    Ok(block.volume.clone())
}

/// Add a new block.
pub struct AddBlock {
    /// Name for the new block.
    pub name: String,
    /// Volume for the new block.
    pub volume: ConvexVolume,
    /// Collision settings for the new block.
    pub collision: Collision,
    snap: Snapshots,
}

impl AddBlock {
    /// Create the command.
    pub fn new(name: &str, volume: ConvexVolume, collision: Collision) -> AddBlock {
        AddBlock {
            name: name.to_string(),
            volume,
            collision,
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        scene.add_block(Block {
            name: self.name.clone(),
            volume: self.volume.clone(),
            collision: self.collision,
        })
    }
}

impl Command for AddBlock {
    fn name(&self) -> &str {
        "add_block"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Remove one or more blocks.
pub struct RemoveBlocks {
    /// Names of the blocks to remove.
    pub names: Vec<String>,
    snap: Snapshots,
}

impl RemoveBlocks {
    /// Create the command.
    pub fn new(names: &[&str]) -> RemoveBlocks {
        RemoveBlocks {
            names: names.iter().map(|s| s.to_string()).collect(),
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        for n in &self.names {
            scene.get(n)?;
        }
        scene.blocks.retain(|b| !self.names.contains(&b.name));
        Ok(())
    }
}

impl Command for RemoveBlocks {
    fn name(&self) -> &str {
        "remove_blocks"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Translate one or more blocks by an offset.
pub struct TranslateBlocks {
    /// Names of the blocks to move.
    pub names: Vec<String>,
    /// Translation offset.
    pub offset: Vec3,
    snap: Snapshots,
}

impl TranslateBlocks {
    /// Create the command.
    pub fn new(names: &[&str], offset: Vec3) -> TranslateBlocks {
        TranslateBlocks {
            names: names.iter().map(|s| s.to_string()).collect(),
            offset,
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        let mut moved: Vec<(String, ConvexVolume)> = Vec::new();
        for n in &self.names {
            let b = scene.get(n)?;
            moved.push((n.clone(), b.volume.translated(self.offset)));
        }
        for (n, v) in moved {
            scene.get_mut(&n)?.volume = v;
        }
        Ok(())
    }
}

impl Command for TranslateBlocks {
    fn name(&self) -> &str {
        "translate_blocks"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Move selected vertices of a block by an offset and re-hull the block
/// (the hull of the displaced point set; see the module documentation).
pub struct MoveVertices {
    /// Block to edit.
    pub block: String,
    /// Vertex indices (into the block's canonical vertex list).
    pub vertices: Vec<u32>,
    /// Displacement offset.
    pub offset: Vec3,
    snap: Snapshots,
}

impl MoveVertices {
    /// Create the command.
    pub fn new(block: &str, vertices: &[u32], offset: Vec3) -> MoveVertices {
        MoveVertices {
            block: block.to_string(),
            vertices: vertices.to_vec(),
            offset,
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        let op = "move_vertices";
        let block = scene.get(&self.block)?.clone();
        block.volume.validate().map_err(|e| Error::InvalidOperand {
            op,
            detail: format!("block {:?}: {e}", self.block),
        })?;
        if self.vertices.is_empty() {
            return Err(Error::InvalidOperand {
                op,
                detail: "no vertices selected".into(),
            });
        }
        let mut points = block.volume.vertices.clone();
        let mut seen: Vec<u32> = Vec::new();
        for &vi in &self.vertices {
            if vi as usize >= points.len() {
                return Err(Error::InvalidOperand {
                    op,
                    detail: format!("vertex index {vi} out of range"),
                });
            }
            if !seen.contains(&vi) {
                seen.push(vi);
                points[vi as usize] = points[vi as usize] + self.offset;
            }
        }
        let vol = ConvexVolume::hull_of(&points, &[&block.volume])?;
        scene.get_mut(&self.block)?.volume = vol;
        Ok(())
    }
}

impl Command for MoveVertices {
    fn name(&self) -> &str {
        "move_vertices"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Move one face's plane along its outward normal by an offset
/// (positive expands the block). The face is addressed by its index in
/// the block's canonical face order.
pub struct MoveFacePlanar {
    /// Block to edit.
    pub block: String,
    /// Canonical face index.
    pub face: usize,
    /// Offset along the face's outward normal.
    pub offset: f64,
    snap: Snapshots,
}

impl MoveFacePlanar {
    /// Create the command.
    pub fn new(block: &str, face: usize, offset: f64) -> MoveFacePlanar {
        MoveFacePlanar {
            block: block.to_string(),
            face,
            offset,
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        let op = "move_face_planar";
        let block = scene.get(&self.block)?.clone();
        block.volume.validate().map_err(|e| Error::InvalidOperand {
            op,
            detail: format!("block {:?}: {e}", self.block),
        })?;
        if self.face >= block.volume.faces.len() {
            return Err(Error::InvalidOperand {
                op,
                detail: format!("face index {} out of range", self.face),
            });
        }
        let vol = block
            .volume
            .face_translated(self.face, self.offset)
            .ok_or(Error::EmptyResult { op })?;
        scene.get_mut(&self.block)?.volume = vol;
        Ok(())
    }
}

impl Command for MoveFacePlanar {
    fn name(&self) -> &str {
        "move_face_planar"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Subtract a tool block from each target block. Targets are replaced
/// by their fragments (named `<target>~<n>`); untouched targets are left
/// as they are; the tool is consumed.
pub struct SubtractBlock {
    /// Blocks to subtract from.
    pub targets: Vec<String>,
    /// Block to subtract (consumed).
    pub tool: String,
    snap: Snapshots,
}

impl SubtractBlock {
    /// Create the command.
    pub fn new(targets: &[&str], tool: &str) -> SubtractBlock {
        SubtractBlock {
            targets: targets.iter().map(|s| s.to_string()).collect(),
            tool: tool.to_string(),
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        let op = "subtract_block";
        if self.targets.contains(&self.tool) {
            return Err(Error::InvalidOperand {
                op,
                detail: "the tool is also a target".into(),
            });
        }
        let mut seen: Vec<&String> = Vec::new();
        for t in &self.targets {
            if seen.contains(&t) {
                return Err(Error::InvalidOperand {
                    op,
                    detail: format!("target {t:?} listed twice"),
                });
            }
            seen.push(t);
        }
        let tool_vol = operand(scene, &self.tool, op)?;
        // Plan first: (target, fragments) with None = untouched.
        let mut plan: Vec<(String, Option<Vec<ConvexVolume>>)> = Vec::new();
        for t in &self.targets {
            let tv = operand(scene, t, op)?;
            if tv.intersect(&tool_vol).is_none() {
                plan.push((t.clone(), None));
                continue;
            }
            let frags = tv.subtract(&tool_vol);
            if frags.len() == 1 && frags[0] == tv {
                plan.push((t.clone(), None));
            } else {
                plan.push((t.clone(), Some(frags)));
            }
        }
        // Fragment names must not collide with anything that survives.
        let mut frag_names: Vec<String> = Vec::new();
        for (t, frags) in &plan {
            if let Some(frags) = frags {
                for i in 0..frags.len() {
                    let n = format!("{t}~{}", i + 1);
                    validate_name(&n)?;
                    if frag_names.contains(&n) {
                        return Err(Error::DuplicateName { name: n });
                    }
                    if scene.index_of(&n).is_some() && !self.targets.contains(&n) && n != self.tool
                    {
                        return Err(Error::DuplicateName { name: n });
                    }
                    frag_names.push(n);
                }
            }
        }
        let mut out: Vec<Block> = Vec::new();
        for b in &scene.blocks {
            if b.name == self.tool {
                continue;
            }
            match plan.iter().find(|(n, _)| n == &b.name) {
                Some((_, Some(frags))) => {
                    for (i, f) in frags.iter().enumerate() {
                        out.push(Block {
                            name: format!("{}~{}", b.name, i + 1),
                            volume: f.clone(),
                            collision: b.collision,
                        });
                    }
                }
                _ => out.push(b.clone()),
            }
        }
        if out.len() > crate::scene::MAX_BLOCKS {
            return Err(Error::LimitExceeded {
                what: "blocks per scene",
                limit: crate::scene::MAX_BLOCKS,
                actual: out.len(),
            });
        }
        scene.blocks = out;
        Ok(())
    }
}

impl Command for SubtractBlock {
    fn name(&self) -> &str {
        "subtract_block"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Replace a target with its intersection with a tool block; the tool
/// is consumed. An empty intersection removes the target.
pub struct IntersectBlock {
    /// Block to intersect.
    pub target: String,
    /// Block to intersect with (consumed).
    pub tool: String,
    snap: Snapshots,
}

impl IntersectBlock {
    /// Create the command.
    pub fn new(target: &str, tool: &str) -> IntersectBlock {
        IntersectBlock {
            target: target.to_string(),
            tool: tool.to_string(),
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        let op = "intersect_block";
        if self.target == self.tool {
            return Err(Error::InvalidOperand {
                op,
                detail: "the tool is the target".into(),
            });
        }
        let tool_vol = operand(scene, &self.tool, op)?;
        let target_vol = operand(scene, &self.target, op)?;
        let result = target_vol.intersect(&tool_vol);
        let mut out: Vec<Block> = Vec::new();
        for b in &scene.blocks {
            if b.name == self.tool {
                continue;
            }
            if b.name == self.target {
                if let Some(v) = &result {
                    out.push(Block {
                        volume: v.clone(),
                        ..b.clone()
                    });
                }
            } else {
                out.push(b.clone());
            }
        }
        scene.blocks = out;
        Ok(())
    }
}

impl Command for IntersectBlock {
    fn name(&self) -> &str {
        "intersect_block"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Merge blocks into one block: the convex hull of all source points,
/// placed at the earliest source's position, with the first named
/// source's collision settings.
pub struct MergeBlocks {
    /// Blocks to merge (at least two).
    pub names: Vec<String>,
    /// Name for the merged block.
    pub new_name: String,
    snap: Snapshots,
}

impl MergeBlocks {
    /// Create the command.
    pub fn new(names: &[&str], new_name: &str) -> MergeBlocks {
        MergeBlocks {
            names: names.iter().map(|s| s.to_string()).collect(),
            new_name: new_name.to_string(),
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        let op = "merge_blocks";
        if self.names.len() < 2 {
            return Err(Error::InvalidOperand {
                op,
                detail: "merge needs at least two blocks".into(),
            });
        }
        validate_name(&self.new_name)?;
        if scene.index_of(&self.new_name).is_some() && !self.names.contains(&self.new_name) {
            return Err(Error::DuplicateName {
                name: self.new_name.clone(),
            });
        }
        let mut sources: Vec<Block> = Vec::new();
        for n in &self.names {
            let b = scene.get(n)?.clone();
            b.volume.validate().map_err(|e| Error::InvalidOperand {
                op,
                detail: format!("block {n:?}: {e}"),
            })?;
            sources.push(b);
        }
        let points: Vec<Vec3> = sources
            .iter()
            .flat_map(|b| b.volume.vertices.iter().copied())
            .collect();
        let refs: Vec<&ConvexVolume> = sources.iter().map(|b| &b.volume).collect();
        let merged = ConvexVolume::hull_of(&points, &refs)?;
        let first_idx = self
            .names
            .iter()
            .filter_map(|n| scene.index_of(n))
            .min()
            .expect("sources exist");
        let collision = sources[0].collision;
        let mut out: Vec<Block> = Vec::new();
        for (i, b) in scene.blocks.iter().enumerate() {
            if i == first_idx {
                out.push(Block {
                    name: self.new_name.clone(),
                    volume: merged.clone(),
                    collision,
                });
            }
            if self.names.contains(&b.name) {
                continue;
            }
            out.push(b.clone());
        }
        scene.blocks = out;
        Ok(())
    }
}

impl Command for MergeBlocks {
    fn name(&self) -> &str {
        "merge_blocks"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Split a block on a plane into `<name>~lo` and `<name>~hi`. A plane
/// that does not cut the block into two non-empty pieces is refused.
pub struct ClipBlock {
    /// Block to clip.
    pub name: String,
    /// Clip plane; `~lo` is the `normal · p <= d` side.
    pub plane: Plane,
    /// Material for the two new cut faces.
    pub cut_material: i32,
    snap: Snapshots,
}

impl ClipBlock {
    /// Create the command.
    pub fn new(name: &str, plane: Plane, cut_material: i32) -> ClipBlock {
        ClipBlock {
            name: name.to_string(),
            plane,
            cut_material,
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        let op = "clip_block";
        let block = scene.get(&self.name)?.clone();
        block.volume.validate().map_err(|e| Error::InvalidOperand {
            op,
            detail: format!("block {:?}: {e}", self.name),
        })?;
        let lo = block.volume.cut(self.plane, self.cut_material);
        let hi = block.volume.cut(self.plane.flipped(), self.cut_material);
        let (lo, hi) = match (lo, hi) {
            (Some(lo), Some(hi)) => (lo, hi),
            _ => return Err(Error::EmptyResult { op }),
        };
        let lo_name = format!("{}~lo", self.name);
        let hi_name = format!("{}~hi", self.name);
        validate_name(&lo_name)?;
        validate_name(&hi_name)?;
        for n in [&lo_name, &hi_name] {
            if scene.index_of(n).is_some() && *n != self.name {
                return Err(Error::DuplicateName { name: n.clone() });
            }
        }
        let mut out: Vec<Block> = Vec::new();
        for b in &scene.blocks {
            if b.name == self.name {
                out.push(Block {
                    name: lo_name.clone(),
                    volume: lo.clone(),
                    collision: b.collision,
                });
                out.push(Block {
                    name: hi_name.clone(),
                    volume: hi.clone(),
                    collision: b.collision,
                });
            } else {
                out.push(b.clone());
            }
        }
        scene.blocks = out;
        Ok(())
    }
}

impl Command for ClipBlock {
    fn name(&self) -> &str {
        "clip_block"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Snap every vertex of the named blocks to a grid and re-hull each
/// block. A block that collapses under the grid is refused by name
/// (degenerate hull), never silently repaired.
pub struct SnapBlocksToGrid {
    /// Blocks to snap.
    pub names: Vec<String>,
    /// The grid.
    pub grid: Grid,
    snap: Snapshots,
}

impl SnapBlocksToGrid {
    /// Create the command.
    pub fn new(names: &[&str], grid: Grid) -> SnapBlocksToGrid {
        SnapBlocksToGrid {
            names: names.iter().map(|s| s.to_string()).collect(),
            grid,
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        let op = "snap_blocks_to_grid";
        let mut snapped: Vec<(String, ConvexVolume)> = Vec::new();
        for n in &self.names {
            let b = scene.get(n)?;
            b.volume.validate().map_err(|e| Error::InvalidOperand {
                op,
                detail: format!("block {n:?}: {e}"),
            })?;
            let points: Vec<Vec3> = b
                .volume
                .vertices
                .iter()
                .map(|&p| self.grid.snap_point(p))
                .collect();
            let vol = ConvexVolume::hull_of(&points, &[&b.volume])?;
            snapped.push((n.clone(), vol));
        }
        for (n, v) in snapped {
            scene.get_mut(&n)?.volume = v;
        }
        Ok(())
    }
}

impl Command for SnapBlocksToGrid {
    fn name(&self) -> &str {
        "snap_blocks_to_grid"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}

/// Replace a block's collision settings.
pub struct SetCollision {
    /// Block to edit.
    pub name: String,
    /// New collision settings.
    pub collision: Collision,
    snap: Snapshots,
}

impl SetCollision {
    /// Create the command.
    pub fn new(name: &str, collision: Collision) -> SetCollision {
        SetCollision {
            name: name.to_string(),
            collision,
            snap: Snapshots::default(),
        }
    }

    fn apply(&mut self, scene: &mut Scene) -> Result<()> {
        scene.get_mut(&self.name)?.collision = self.collision;
        Ok(())
    }
}

impl Command for SetCollision {
    fn name(&self) -> &str {
        "set_collision"
    }
    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        let mut snap = std::mem::take(&mut self.snap);
        let result = crate::command::snap_execute(&mut snap, scene, |sc| self.apply(sc));
        self.snap = snap;
        result
    }
    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.undo(scene)
    }
    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        self.snap.redo(scene)
    }
}
