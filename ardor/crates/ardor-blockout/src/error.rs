//! Named errors. Every refusal this crate makes is one of these variants:
//! nothing fails silently and nothing panics on bad input.

use std::fmt;

/// The crate's error type. Variants are named for the refusal they represent.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A named capacity limit was exceeded.
    LimitExceeded {
        /// What was limited (e.g. "vertices per block").
        what: &'static str,
        /// The limit that was exceeded.
        limit: usize,
        /// The size that was attempted.
        actual: usize,
    },
    /// A block name does not match `[A-Za-z0-9_~-]{1,64}`.
    InvalidName {
        /// The offending name.
        name: String,
    },
    /// Two blocks with the same name.
    DuplicateName {
        /// The duplicated name.
        name: String,
    },
    /// A command or lookup named a block that does not exist.
    UnknownBlock {
        /// The missing name.
        name: String,
    },
    /// A volume failed geometric validation: non-convex, open, degenerate,
    /// non-planar, inward-wound, or out of limits. `detail` names the check.
    InvalidVolume {
        /// The failed check.
        detail: String,
    },
    /// A boolean or hull operation was given an operand that is not a valid
    /// convex volume.
    InvalidOperand {
        /// The operation that refused the operand.
        op: &'static str,
        /// Why the operand is invalid.
        detail: String,
    },
    /// An operation's result would be empty, or a cut did not cut.
    EmptyResult {
        /// The operation that produced nothing.
        op: &'static str,
    },
    /// A point set does not span a 3D hull (too few, collinear, coplanar).
    DegenerateHull {
        /// Why the hull is degenerate.
        detail: String,
    },
    /// The blockout data format could not be parsed.
    Parse {
        /// 1-based line number.
        line: usize,
        /// What is wrong on that line.
        message: String,
    },
    /// The file is an `ardor-blockout` file of an unsupported version.
    UnsupportedVersion {
        /// The version line that was found.
        found: String,
    },
    /// Undo requested with an empty undo history.
    NothingToUndo,
    /// Redo requested with an empty redo history.
    NothingToRedo,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::LimitExceeded {
                what,
                limit,
                actual,
            } => {
                write!(
                    f,
                    "limit exceeded: {what} (limit {limit}, attempted {actual})"
                )
            }
            Error::InvalidName { name } => {
                write!(
                    f,
                    "invalid block name {name:?} (allowed: [A-Za-z0-9_~-], 1..=64 chars)"
                )
            }
            Error::DuplicateName { name } => write!(f, "duplicate block name {name:?}"),
            Error::UnknownBlock { name } => write!(f, "unknown block {name:?}"),
            Error::InvalidVolume { detail } => write!(f, "invalid volume: {detail}"),
            Error::InvalidOperand { op, detail } => {
                write!(f, "invalid operand for {op}: {detail}")
            }
            Error::EmptyResult { op } => write!(f, "empty result: {op} produced no volume"),
            Error::DegenerateHull { detail } => write!(f, "degenerate hull: {detail}"),
            Error::Parse { line, message } => write!(f, "parse error at line {line}: {message}"),
            Error::UnsupportedVersion { found } => {
                write!(
                    f,
                    "unsupported format version {found:?} (expected \"ardor-blockout 1\")"
                )
            }
            Error::NothingToUndo => write!(f, "nothing to undo"),
            Error::NothingToRedo => write!(f, "nothing to redo"),
        }
    }
}

impl std::error::Error for Error {}

/// The crate's result type.
pub type Result<T> = std::result::Result<T, Error>;
