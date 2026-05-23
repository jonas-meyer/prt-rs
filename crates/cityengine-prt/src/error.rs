//! Error and result types for the CityEngine PRT bindings.

use crate::util;
use cityengine_prt_sys as sys;

/// Convenience `Result` alias using [`Error`].
pub type Result<T> = core::result::Result<T, Error>;

/// Errors returned by the CityEngine PRT bindings.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A PRT API call returned a non-OK `prt::Status`.
    #[error("PRT error (status {code}): {description}")]
    Prt {
        /// The raw `prt::Status` integer value.
        code: i32,
        /// Human-readable description from `prt::getStatusDescription`.
        description: String,
    },

    /// The C++ shim caught an exception or hit an internal error.
    #[error("PRT shim error: {0}")]
    Shim(String),

    /// A PRT call unexpectedly returned a null handle.
    #[error("PRT returned a null handle")]
    NullHandle,

    /// A string returned by PRT was unexpectedly null.
    #[error("PRT returned a null string")]
    NullString,

    /// A Rust string or path could not be passed to PRT because it is not valid
    /// UTF-8 or contains an interior NUL byte.
    #[error("path or string is not valid for the PRT API (non-UTF-8 or interior NUL byte)")]
    InvalidString,

    /// Functionality that is declared but not yet implemented in this
    /// foundation release.
    #[error("not implemented yet: {0}")]
    Unimplemented(&'static str),
}

impl Error {
    /// Map a `prt::Status` code to `Ok(())` (for success) or the corresponding
    /// [`Error`].
    pub(crate) fn check(code: i32) -> Result<()> {
        match code {
            sys::PRT_STATUS_OK => Ok(()),
            sys::PRT_SHIM_INTERNAL => Err(Self::Shim(util::last_error())),
            other => Err(Self::from_status(other)),
        }
    }

    /// Build an [`Error::Prt`] from a status code, fetching its description.
    pub(crate) fn from_status(code: i32) -> Self {
        Self::Prt {
            code,
            description: describe_status(code),
        }
    }
}

/// Look up the textual description for a `prt::Status` value, with a fallback.
fn describe_status(code: i32) -> String {
    // SAFETY: `code` is a `prt::Status` value previously produced by PRT.
    let ptr = unsafe { sys::prt_status_description(code) };
    util::take_string(ptr).unwrap_or_else(|_| format!("status {code}"))
}
