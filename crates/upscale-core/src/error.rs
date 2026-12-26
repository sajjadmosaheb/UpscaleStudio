//! Error type shared by the upscale core.

use std::fmt;

/// A core error with a stable machine-readable code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreError {
    /// Stable error code (for example `NOT_FOUND` or `CANCELLED`).
    pub code: &'static str,
    /// Technical detail kept for logs and diagnostics.
    pub detail: String,
    /// Whether this error represents a user-requested cancellation.
    pub cancelled: bool,
}

impl CoreError {
    /// Creates an error from a stable code and optional detail.
    pub fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            cancelled: false,
        }
    }

    /// Creates the cancellation error used when a job is stopped by the user.
    pub fn cancelled() -> Self {
        Self {
            code: "CANCELLED",
            detail: String::new(),
            cancelled: true,
        }
    }

    /// Returns true when this error has the given code.
    pub fn has_code(&self, code: &str) -> bool {
        self.code == code
    }

    /// Returns true when this error represents a user-requested cancellation.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled || self.code == "CANCELLED"
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() {
            write!(f, "{}", self.code)
        } else {
            write!(f, "{}: {}", self.code, self.detail)
        }
    }
}

impl std::error::Error for CoreError {}

/// Convenience result alias for the core crate.
pub type CoreResult<T> = Result<T, CoreError>;
