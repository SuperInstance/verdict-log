//! Minimal error type (no dependencies, usable in `no_std` + `alloc`).

use alloc::string::String;
use core::fmt;

/// Error returned by parsing, validation, adapters and aggregation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl Error {
    /// Construct an error from any string-like message.
    pub fn new(message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
        }
    }

    /// The human-readable error message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl core::error::Error for Error {}

/// Convenience result alias used throughout the crate.
pub type Result<T> = core::result::Result<T, Error>;
