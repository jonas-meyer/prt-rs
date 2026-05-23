//! The PRT session: initialization, configuration, and (eventually) generation.

use crate::error::{Error, Result};
use crate::log::LogLevel;
use crate::resolve_map::ResolveMap;
use crate::util;
use cityengine_prt_sys as sys;
use core::ffi::c_char;
use core::fmt;
use core::marker::PhantomData;
use core::ptr::NonNull;
use std::ffi::CString;
use std::path::{Path, PathBuf};

/// Builder for a [`Session`].
#[derive(Debug, Default, Clone)]
pub struct SessionBuilder {
    extension_paths: Vec<PathBuf>,
    log_level: Option<LogLevel>,
}

impl SessionBuilder {
    /// Start a new builder with no extension paths and the default log level.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a directory PRT scans for extension/codec libraries (encoders,
    /// decoders, …). This is typically the SDK's extension directory.
    #[must_use]
    pub fn extension_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.extension_paths.push(path.into());
        self
    }

    /// Add several extension directories at once.
    #[must_use]
    pub fn extension_paths<I, P>(mut self, paths: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        self.extension_paths
            .extend(paths.into_iter().map(Into::into));
        self
    }

    /// Set the initial global log level (defaults to [`LogLevel::Info`]).
    #[must_use]
    pub fn log_level(mut self, level: LogLevel) -> Self {
        self.log_level = Some(level);
        self
    }

    /// Initialize PRT and build the [`Session`].
    pub fn build(self) -> Result<Session> {
        // Keep the CStrings alive for the duration of the call; collect their
        // pointers into a parallel array for the FFI.
        let c_paths: Vec<CString> = self
            .extension_paths
            .iter()
            .map(|p| {
                let s = p.to_str().ok_or(Error::InvalidString)?;
                util::to_cstring(s)
            })
            .collect::<Result<_>>()?;
        let ptrs: Vec<*const c_char> = c_paths.iter().map(|c| c.as_ptr()).collect();

        let log_level = self.log_level.unwrap_or(LogLevel::Info);
        let mut status = 0_i32;
        // SAFETY: `ptrs` holds `ptrs.len()` valid NUL-terminated strings (backed
        // by `c_paths`, which outlives the call); `status` is a valid out-pointer.
        let raw = unsafe {
            sys::prt_session_create(ptrs.as_ptr(), ptrs.len(), log_level as i32, &mut status)
        };
        util::adopt(raw, status, |raw| Session {
            raw,
            _marker: PhantomData,
        })
    }
}

/// An initialized PRT session.
///
/// Owns the handle returned by `prt::init`; dropping it shuts down the PRT
/// resources this session created. Not `Send`/`Sync`: drive a session from the
/// thread that created it.
pub struct Session {
    raw: NonNull<sys::PrtSession>,
    _marker: PhantomData<*const ()>,
}

impl Session {
    /// Begin configuring a new session.
    #[must_use]
    pub fn builder() -> SessionBuilder {
        SessionBuilder::new()
    }

    /// Build a [`ResolveMap`] from a Rule Package URI, e.g.
    /// `"file:/path/to/Building.rpk"`. The returned map borrows this session, so
    /// it cannot outlive it (PRT stays initialized while the map lives).
    pub fn resolve_map_from_uri(&self, uri: &str) -> Result<ResolveMap<'_>> {
        ResolveMap::from_uri(self, uri)
    }

    /// Build a [`ResolveMap`] from a filesystem path to an `.rpk`. The path is
    /// made absolute and percent-encoded into a `file:` URI.
    pub fn resolve_map_from_path(&self, path: impl AsRef<Path>) -> Result<ResolveMap<'_>> {
        ResolveMap::from_path(self, path.as_ref())
    }

    /// Generate models from a Rule Package (via its [`ResolveMap`]).
    ///
    /// Not implemented in this foundation release; returns
    /// [`Error::Unimplemented`]. Implementing it means extending the C ABI shim
    /// with the `prt::generate` pipeline, like the SDK's `prt4cmd` example:
    ///
    /// 1. create a `prt::CacheObject`;
    /// 2. find the rule file: `cgb_key = resolve_map.find_cgb_key()`, then
    ///    `cgb_uri = resolve_map.get_string(&cgb_key)`;
    /// 3. `createRuleFileInfo(cgb_uri, cache)` and scan for the zero-parameter
    ///    `@StartRule` entry;
    /// 4. `InitialShapeBuilder::set_geometry(...)` + `set_attributes(cgb_key,
    ///    start_rule, ...)`;
    /// 5. build encoder-option `AttributeMap`s and validate them via
    ///    `createEncoderInfo(id).createValidatedOptionsAndStates(...)`;
    /// 6. `FileOutputCallbacks::create(output_dir)` (or a custom in-memory
    ///    callback subclassing `prt::SimpleOutputCallbacks`);
    /// 7. `prt::generate(initial_shapes, …, encoders, encoder_opts, callbacks,
    ///    cache, …)`.
    pub fn generate(&self, _resolve_map: &ResolveMap<'_>) -> Result<()> {
        Err(Error::Unimplemented("Session::generate"))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `prt_session_create` and is destroyed exactly
        // once here.
        unsafe { sys::prt_session_destroy(self.raw.as_ptr()) };
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}
