//! Avatar-to-avatar transfer: ardor's own in-tree copy of the
//! folded `avatar-transfer-core` (crates/avatar-transfer-core,
//! this tree) served as a pure document transform. Meister
//! serves the same capability from its own in-tree copy of the
//! same core — engine separation: the two orgs' trees share no
//! dependency; the shared conformance fixture and expectations
//! run in both trees to prove the capability is identical.
//!
//! Read-only and pure, following the group-18 pattern tools:
//! no decide() gate, no store state. One JSON transfer document
//! in — `{assets, source, target, options?}` in the core's
//! document format — and the transfer report, the adapted
//! target, and the adapted asset table out.

use serde_json::Value;

use crate::tools::ToolFailure;

/// Run one transfer. A malformed document is a typed domain
/// failure (`document_invalid`), never a panic.
pub fn transfer(args: &Value) -> Result<Value, ToolFailure> {
    avatar_transfer_core::run_transfer_document(args)
        .map_err(|e| ToolFailure::domain("document_invalid", e.0))
}
