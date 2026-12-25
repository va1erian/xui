#![forbid(unsafe_code)]

//! [`BackendError`]: why a backend operation failed.

use std::fmt;

/// Why a backend operation failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendError {
    /// The backend cannot provide the requested kind or operation.
    Unsupported(&'static str),
    /// The backend could not create the window or node.
    CreateFailed(&'static str),
    /// Anything else, described by the backend.
    Other(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackendError::Unsupported(what) => write!(f, "unsupported: {what}"),
            BackendError::CreateFailed(what) => write!(f, "could not create {what}"),
            BackendError::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for BackendError {}
