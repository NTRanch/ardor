//! ardor-blockout — convex-block level blockout for the ardor maker.
//!
//! A clean-room adaptation of the Cyclops Level Builder design (MIT,
//! Copyright 2023 Mark McKay; studied, never copied — see the lane record
//! and FORMAT.md). The mechanisms carried over:
//!
//! - a level is a set of blocks, each block exactly one convex volume
//!   with inherent collision settings;
//! - a convex volume is the intersection of its face half-spaces, and
//!   booleans (subtract / intersect / merge / clip) reduce to sequential
//!   half-space splitting and point-set hulls;
//! - every edit is a named command with a data payload, executed,
//!   undone, and redone through a command stack (the estate editor
//!   command-stack standard); composite commands group sub-commands;
//! - grid and vertex snapping with the studied scale law.
//!
//! The data format is `ardor-blockout/1`, specified in FORMAT.md: a
//! line-oriented text format a human can author by hand and a program
//! can write deterministically. The `blockout-read` binary in this crate
//! loads a blockout file through the public API only and reports the
//! scene — the same surface torogao and lumen consume.
//!
//! Named limits (breaches are named refusals, never silent repairs):
//! [`scene::MAX_BLOCKS`] blocks per scene,
//! [`volume::MAX_VERTICES_PER_BLOCK`] vertices and
//! [`volume::MAX_FACES_PER_BLOCK`] faces per block,
//! [`volume::MAX_FACE_VERTICES`] vertices per face,
//! [`volume::MAX_BOOLEAN_OPERAND_FACES`] faces per boolean operand, and
//! [`command::MAX_UNDO_HISTORY`] commands of undo history.
//! The single tolerance policy is [`volume::EPS_PLANE`] /
//! [`volume::EPS_POINT`] / [`volume::MIN_VOLUME`].

pub mod command;
pub mod commands;
pub mod error;
pub mod format;
pub mod scene;
pub mod snap;
pub mod vec3;
pub mod volume;

pub use command::{Command, CommandList, CommandStack};
pub use error::{Error, Result};
pub use scene::{Block, Collision, CollisionKind, Scene};
pub use snap::Grid;
pub use vec3::{Plane, Vec3};
pub use volume::ConvexVolume;
