//! ardor-rig: ardor's in-tree rig core for the `estate-rig/1`
//! format — the VTuber grill item 7 (iki fold-in) ardor leg.
//!
//! Three pieces, all deterministic, all native Rust (a rebuild
//! of iki's mechanism in ardor's idiom; no dependency on the
//! TypeScript code, no copy of another tree's leg):
//!
//! - [`model`] + [`validate`]: the estate-rig/1 format types,
//!   the fail-fast path-qualified validator, and the writer
//!   (ITEM7-SPEC §1, §4). The format is the estate's own
//!   versioning of the `.iki` v1 contract, read firsthand from
//!   iki `packages/format/src/`.
//! - [`measure`] + [`rigger`]: the pixel-measurement
//!   auto-rigger over role-named PNG layers (SPEC §2), mirroring
//!   iki editor's `generateIkiFromLayerSet` for the core role
//!   set. Its input contract is role-named PNG layers — exactly
//!   sumus C1 `layersplit/1`'s output shape; drawn parts route
//!   to wai txt2img / C1, never to a hosted image leg (the
//!   Gemini leg of upstream is barred and is not built here).
//! - [`render`]: a deterministic CPU driven render (SPEC §3)
//!   serving the pose gates and the MCP surface. It is not a
//!   replacement for a production renderer.
//!
//! Residuals, named: upstream's rigPlan/patches/customParts/
//! extraParameters/extraPhysics zoo, forearm poses and eyeSets,
//! atlas quantisation (the atlas here is lossless), the eyelid
//! crease behaviour beyond the fold, physics *stepping* in the
//! driven render (poses are static parameter sets), and motion/
//! loop *playback* beyond pose evaluation.

pub mod measure;
pub mod model;
pub mod png;
pub mod render;
pub mod rigger;
pub mod validate;

pub use measure::{Layer, MeasureReport, measure_layers};
pub use model::Model;
pub use render::{Pose, ProbeReport, probe, render_pose};
pub use rigger::{check_layers, rig_layers};
pub use validate::validate;
