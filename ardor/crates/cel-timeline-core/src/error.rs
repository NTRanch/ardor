//! Typed refusals. The codes are the `torogao-cel-timeline/1`
//! format's own vocabulary (`TG-CEL-*`, FORMATS.md in the
//! torogao tree): this crate operates that format, so it
//! refuses in the format's words. Every code here is
//! reachable from validation or an operation.

use std::fmt;

/// A typed refusal: a stable `TG-CEL-*` code plus a human
/// message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CelError {
    pub code: &'static str,
    pub message: String,
}

impl CelError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        CelError {
            code,
            message: message.into(),
        }
    }

    pub fn format(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-FORMAT", message)
    }
    pub fn shape(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-SHAPE", message)
    }
    pub fn name(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-NAME", message)
    }
    pub fn fps(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-FPS", message)
    }
    pub fn range(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-RANGE", message)
    }
    pub fn tracks(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-TRACKS", message)
    }
    pub fn keys(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-KEYS", message)
    }
    pub fn float_frame(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-FLOAT-FRAME", message)
    }
    pub fn camera(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-CAMERA", message)
    }
    pub fn easing(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-EASING", message)
    }
    pub fn sound(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-SOUND", message)
    }
    pub fn freeze(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-FREEZE", message)
    }
    pub fn op(message: impl Into<String>) -> Self {
        Self::new("TG-CEL-OP", message)
    }
}

impl fmt::Display for CelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for CelError {}

pub type CelResult<T> = Result<T, CelError>;
