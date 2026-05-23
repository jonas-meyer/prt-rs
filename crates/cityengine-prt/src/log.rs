//! Logging: log levels and the console log handler.

use crate::error::Result;
use crate::util;
use cityengine_prt_sys as sys;
use core::fmt;
use core::marker::PhantomData;
use core::ptr::NonNull;

/// PRT log levels, mirroring `prt::LogLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
#[non_exhaustive]
pub enum LogLevel {
    /// Most verbose: trace-level diagnostics.
    Trace = 0,
    /// Debug-level diagnostics.
    Debug = 1,
    /// Informational messages.
    Info = 2,
    /// Warnings.
    Warning = 3,
    /// Recoverable errors.
    Error = 4,
    /// Fatal errors only.
    Fatal = 5,
    /// Disable logging entirely.
    Off = 1000,
}

/// Set the global PRT log-level filter.
pub fn set_log_level(level: LogLevel) {
    // SAFETY: `level` is a valid `prt::LogLevel` discriminant.
    unsafe { sys::prt_set_log_level(level as i32) };
}

/// A console log handler registered with PRT.
///
/// While this value is alive, PRT log messages are written to the process
/// console; dropping it unregisters and destroys the handler. Not `Send`/`Sync`.
pub struct ConsoleLogHandler {
    raw: NonNull<sys::PrtLogHandler>,
    _marker: PhantomData<*const ()>,
}

impl ConsoleLogHandler {
    /// Create and register a console log handler.
    pub fn new() -> Result<Self> {
        let mut status = 0_i32;
        // SAFETY: `status` is a valid out-pointer; the call has no other preconditions.
        let raw = unsafe { sys::prt_console_log_handler_create(&mut status) };
        util::adopt(raw, status, |raw| Self {
            raw,
            _marker: PhantomData,
        })
    }
}

impl Drop for ConsoleLogHandler {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `prt_console_log_handler_create` and is
        // destroyed exactly once here.
        unsafe { sys::prt_log_handler_destroy(self.raw.as_ptr()) };
    }
}

impl fmt::Debug for ConsoleLogHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConsoleLogHandler").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::LogLevel;

    // These must match prt::LogLevel in the SDK header (LogLevel.h).
    #[test]
    fn discriminants_match_prt_loglevel() {
        assert_eq!(LogLevel::Trace as i32, 0);
        assert_eq!(LogLevel::Debug as i32, 1);
        assert_eq!(LogLevel::Info as i32, 2);
        assert_eq!(LogLevel::Warning as i32, 3);
        assert_eq!(LogLevel::Error as i32, 4);
        assert_eq!(LogLevel::Fatal as i32, 5);
        assert_eq!(LogLevel::Off as i32, 1000);
    }
}
