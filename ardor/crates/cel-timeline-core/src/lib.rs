#![forbid(unsafe_code)]
//! `cel-timeline-core` — ardor's in-tree operations over
//! `torogao-cel-timeline/1` documents (Pencil2D grill
//! build 2, NSFW leg): sparse-key exposure timing with
//! insert/extend/shrink operations (M1), camera-track
//! evaluation with key split/merge (M2), and seconds-true
//! sound spans (M4). Mechanism only: no scene content, no
//! assets. The format's specification of record is its
//! entry in the torogao tree's `FORMATS.md`; this crate is
//! ardor's own implementation of the authoring surface
//! over that spec — the lib is the code surface, the
//! `cel-timeline` bin is the by-hand surface.

pub mod canonical;
pub mod error;
pub mod ops;
pub mod validate;

pub use canonical::{canonical_bytes, canonical_hash, serialize_canonical, sha256_hex};
pub use error::{CelError, CelResult};
pub use ops::{
    CameraState, camera_eval, covering_payload, delete_camera_key, extend_key, insert_camera_key,
    insert_exposure, shrink_key, sound_span,
};
pub use validate::{FORMAT, Summary, validate};
