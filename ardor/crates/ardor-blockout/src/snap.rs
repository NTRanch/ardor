//! Snapping.
//!
//! Grid snapping carries the studied Cyclops scale law: the snap step is
//! `unit_size * 2^power_of_two`, optionally divided by a subdivision
//! count, and a point snaps per component by `floor(p / step + 0.5) *
//! step`. The studied grid also carries an arbitrary grid transform;
//! this crate's grids are world-axis-aligned (see FORMAT.md).
//!
//! Vertex snapping in the studied design is screen-space: the snap
//! radius is in viewport pixels. A code surface has no viewport, so this
//! crate carries the named equivalent: a world-space radius, with ties
//! broken by scene scan order (blocks in scene order, vertices in
//! canonical order), which is deterministic.

use crate::scene::Scene;
use crate::vec3::Vec3;

/// A snapping grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Base unit size.
    pub unit: f64,
    /// Power-of-two exponent applied to the unit (`2^power_of_two`).
    pub power_of_two: i32,
    /// Optional subdivision count dividing the step.
    pub subdivisions: Option<u32>,
}

impl Grid {
    /// A grid with the given unit and no scaling or subdivisions.
    pub fn new(unit: f64) -> Grid {
        Grid {
            unit,
            power_of_two: 0,
            subdivisions: None,
        }
    }

    /// The effective snap step.
    pub fn step(&self) -> f64 {
        let mut s = self.unit * 2f64.powi(self.power_of_two);
        if let Some(sub) = self.subdivisions
            && sub > 0
        {
            s /= sub as f64;
        }
        s
    }

    /// Snap one scalar to the grid.
    pub fn snap_scalar(&self, x: f64) -> f64 {
        let s = self.step();
        (x / s + 0.5).floor() * s
    }

    /// Snap a point to the grid, per component.
    pub fn snap_point(&self, p: Vec3) -> Vec3 {
        Vec3::new(
            self.snap_scalar(p.x),
            self.snap_scalar(p.y),
            self.snap_scalar(p.z),
        )
    }
}

/// Snap a point to the nearest block vertex within `radius` world units,
/// optionally excluding one block by name (typically the block being
/// edited). Returns the point unchanged when no vertex is in range.
pub fn snap_to_vertex(point: Vec3, scene: &Scene, exclude: Option<&str>, radius: f64) -> Vec3 {
    let mut best: Option<Vec3> = None;
    let mut best_dist = radius;
    for block in &scene.blocks {
        if Some(block.name.as_str()) == exclude {
            continue;
        }
        for &v in &block.volume.vertices {
            let d = (v - point).length();
            if d <= best_dist && (best.is_none() || d < best_dist) {
                best = Some(v);
                best_dist = d;
            }
        }
    }
    best.unwrap_or(point)
}
