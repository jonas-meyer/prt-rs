//! # cityengine-prt-sys
//!
//! Low-level, unsafe FFI bindings to a hand-written C ABI shim
//! (`shim/prt_shim.{h,cpp}`) that wraps the Esri CityEngine **PRT** (Procedural
//! Runtime) C++ SDK.
//!
//! This is the `-sys` layer of the `prt-rs` workspace: it exposes only the raw
//! `extern "C"` surface and the opaque handle types. Build a safe, idiomatic
//! API on top of it with the `cityengine-prt` crate.
//!
//! ## Why a C shim?
//! PRT is a C++ SDK with no C API (exceptions, `create()`/`destroy()` lifetimes,
//! abstract callback classes). `build.rs` compiles a thin C++ shim exposing a
//! flat, exception-free C ABI, and these declarations bind to it.
//!
//! ## Conventions
//! - Strings cross the boundary as UTF-8 `*const c_char` / `*mut c_char`.
//! - Functions returning `*mut c_char` transfer ownership; free the result with
//!   [`prt_string_free`].
//! - Fallible functions write a `prt::Status` code (`0` == OK, see
//!   [`PRT_STATUS_OK`]) through an `out_status` out-parameter and return null on
//!   failure. The shim reports caught C++ exceptions as [`PRT_SHIM_INTERNAL`];
//!   retrieve the message with [`prt_last_error`].

use core::ffi::c_char;
use core::marker::{PhantomData, PhantomPinned};

/// Defines a `#[repr(C)]` opaque handle type that cannot be constructed in Rust
/// and is neither `Send` nor `Sync` (it stands in for a C++ object behind a
/// pointer). See the FFI "opaque types" guidance in the Rustonomicon.
macro_rules! opaque_handle {
    ($(#[$attr:meta])* $name:ident) => {
        $(#[$attr])*
        #[repr(C)]
        pub struct $name {
            _data: [u8; 0],
            _marker: PhantomData<(*mut u8, PhantomPinned)>,
        }
    };
}

opaque_handle! {
    /// Opaque PRT session handle (owns the `prt::init` handle). Created by
    /// [`prt_session_create`].
    PrtSession
}
opaque_handle! {
    /// Opaque handle to a log handler registered with PRT. Created by
    /// [`prt_console_log_handler_create`].
    PrtLogHandler
}
opaque_handle! {
    /// Opaque handle to a PRT `ResolveMap`. Created by [`prt_resolve_map_create`].
    PrtResolveMap
}
opaque_handle! {
    /// Opaque builder for a PRT `AttributeMap` (rule attributes and other inputs).
    PrtAttributeMapBuilder
}
opaque_handle! {
    /// Opaque handle to a built PRT `AttributeMap`. Created by [`prt_attribute_map_build`].
    PrtAttributeMap
}

/// One initial shape for [`prt_generate`]: geometry (flat XYZ, CCW polygons)
/// plus optional rule attributes and metadata. All pointers must outlive the call.
#[repr(C)]
pub struct PrtShape {
    /// Flat XYZ vertex coordinates; `vertex_count` is `3 * number of vertices`.
    pub vertices: *const f64,
    /// Length of `vertices`.
    pub vertex_count: usize,
    /// Flat per-face vertex indices.
    pub indices: *const u32,
    /// Length of `indices`.
    pub index_count: usize,
    /// Vertex count of each face.
    pub face_counts: *const u32,
    /// Number of faces (length of `face_counts`).
    pub face_count: usize,
    /// Rule attributes from [`prt_attribute_map_build`], or null.
    pub attributes: *const PrtAttributeMap,
    /// Random seed.
    pub seed: i32,
    /// Shape name (NUL-terminated UTF-8), or null.
    pub name: *const c_char,
    /// Start rule (NUL-terminated UTF-8), or null to auto-detect `@StartRule`.
    pub start_rule: *const c_char,
}

/// `prt::Status` value indicating success.
pub const PRT_STATUS_OK: i32 = 0;
/// Shim-internal status: a C++ exception was caught (message via [`prt_last_error`]).
pub const PRT_SHIM_INTERNAL: i32 = -1;

unsafe extern "C" {
    /// Message for the most recent shim error on the calling thread (UTF-8).
    ///
    /// The returned pointer is owned by the shim and is valid only until the
    /// next shim call on the same thread, so copy it out immediately. It is
    /// never null (an empty string means "no error").
    pub safe fn prt_last_error() -> *const c_char;

    /// Free a UTF-8 string previously returned by this crate.
    ///
    /// # Safety
    /// `s` must be null, or a pointer returned by one of this crate's string
    /// functions ([`prt_version`], [`prt_status_description`],
    /// [`prt_resolve_map_find_cgb_key`], [`prt_resolve_map_get_string`]) that
    /// has not already been freed. The pointer must not be used afterwards.
    pub unsafe fn prt_string_free(s: *mut c_char);

    /// Return the PRT version string (UTF-8, heap-owned; free with
    /// [`prt_string_free`]). Null on failure.
    pub safe fn prt_version() -> *mut c_char;

    /// Return a human-readable description of a `prt::Status` value (UTF-8,
    /// heap-owned; free with [`prt_string_free`]). Null on failure.
    ///
    /// # Safety
    /// `status` must be a valid `prt::Status` value (e.g. one produced by PRT);
    /// an out-of-range value becomes an invalid C++ enumerator inside the shim.
    pub unsafe fn prt_status_description(status: i32) -> *mut c_char;

    /// Set the global PRT log-level filter.
    ///
    /// # Safety
    /// `level` must be a valid `prt::LogLevel` value.
    pub unsafe fn prt_set_log_level(level: i32);

    /// Initialize PRT with the given extension/plugin directories and log level,
    /// returning a session handle (or null on failure, with `out_status` set).
    ///
    /// # Safety
    /// `ext_paths` must point to `n_paths` valid, NUL-terminated UTF-8 strings
    /// that live for the duration of the call. `out_status` must be null or
    /// point to a writable `i32`.
    pub unsafe fn prt_session_create(
        ext_paths: *const *const c_char,
        n_paths: usize,
        log_level: i32,
        out_status: *mut i32,
    ) -> *mut PrtSession;

    /// Destroy a session created by [`prt_session_create`].
    ///
    /// # Safety
    /// `session` must be null or a valid handle from [`prt_session_create`] that
    /// has not already been destroyed.
    pub unsafe fn prt_session_destroy(session: *mut PrtSession);

    /// Create and register a console log handler, returning its handle (or null
    /// on failure, with `out_status` set).
    ///
    /// # Safety
    /// `out_status` must be null or point to a writable `i32`.
    pub unsafe fn prt_console_log_handler_create(out_status: *mut i32) -> *mut PrtLogHandler;

    /// Unregister and destroy a log handler created by
    /// [`prt_console_log_handler_create`].
    ///
    /// # Safety
    /// `handler` must be null or a valid handle that has not already been destroyed.
    pub unsafe fn prt_log_handler_destroy(handler: *mut PrtLogHandler);

    /// Build a `ResolveMap` from a Rule Package (`.rpk`) URI, returning its
    /// handle (or null on failure, with `out_status` set).
    ///
    /// # Safety
    /// `rpk_uri` must be a valid, NUL-terminated UTF-8 string. `out_status` must
    /// be null or point to a writable `i32`.
    pub unsafe fn prt_resolve_map_create(
        rpk_uri: *const c_char,
        out_status: *mut i32,
    ) -> *mut PrtResolveMap;

    /// Destroy a resolve map created by [`prt_resolve_map_create`].
    ///
    /// # Safety
    /// `resolve_map` must be null or a valid handle that has not already been destroyed.
    pub unsafe fn prt_resolve_map_destroy(resolve_map: *mut PrtResolveMap);

    /// Return the CGB (rule file) key in a resolve map (UTF-8, heap-owned; free
    /// with [`prt_string_free`]). Null on failure.
    ///
    /// # Safety
    /// `resolve_map` must be a valid handle. `out_status` must be null or point
    /// to a writable `i32`.
    pub unsafe fn prt_resolve_map_find_cgb_key(
        resolve_map: *const PrtResolveMap,
        out_status: *mut i32,
    ) -> *mut c_char;

    /// Look up the value associated with `key` in a resolve map (UTF-8,
    /// heap-owned; free with [`prt_string_free`]). Null on failure.
    ///
    /// # Safety
    /// `resolve_map` must be a valid handle and `key` a valid, NUL-terminated
    /// UTF-8 string. `out_status` must be null or point to a writable `i32`.
    pub unsafe fn prt_resolve_map_get_string(
        resolve_map: *const PrtResolveMap,
        key: *const c_char,
        out_status: *mut i32,
    ) -> *mut c_char;

    /// Create an attribute-map builder.
    ///
    /// # Safety
    /// `out_status` must be null or point to a writable `i32`.
    pub unsafe fn prt_attribute_map_builder_create(
        out_status: *mut i32,
    ) -> *mut PrtAttributeMapBuilder;

    /// Destroy an attribute-map builder.
    ///
    /// # Safety
    /// `builder` must be null or a valid handle that has not already been destroyed.
    pub unsafe fn prt_attribute_map_builder_destroy(builder: *mut PrtAttributeMapBuilder);

    /// Set a `bool` attribute on the builder.
    ///
    /// # Safety
    /// `b` must be a valid builder and `key` a valid NUL-terminated UTF-8 string.
    pub unsafe fn prt_amb_set_bool(b: *mut PrtAttributeMapBuilder, key: *const c_char, value: bool);

    /// Set an `i32` attribute on the builder.
    ///
    /// # Safety
    /// `b` must be a valid builder and `key` a valid NUL-terminated UTF-8 string.
    pub unsafe fn prt_amb_set_int(b: *mut PrtAttributeMapBuilder, key: *const c_char, value: i32);

    /// Set an `f64` attribute on the builder.
    ///
    /// # Safety
    /// `b` must be a valid builder and `key` a valid NUL-terminated UTF-8 string.
    pub unsafe fn prt_amb_set_float(b: *mut PrtAttributeMapBuilder, key: *const c_char, value: f64);

    /// Set a string attribute on the builder.
    ///
    /// # Safety
    /// `b` must be a valid builder; `key`/`value` valid NUL-terminated UTF-8 strings.
    pub unsafe fn prt_amb_set_string(
        b: *mut PrtAttributeMapBuilder,
        key: *const c_char,
        value: *const c_char,
    );

    /// Set a `bool` array attribute on the builder.
    ///
    /// # Safety
    /// `b` must be a valid builder, `key` a valid NUL-terminated UTF-8 string, and
    /// `values` must point to `count` readable `bool`s (or be null when `count` is 0).
    pub unsafe fn prt_amb_set_bool_array(
        b: *mut PrtAttributeMapBuilder,
        key: *const c_char,
        values: *const bool,
        count: usize,
    );

    /// Set an `i32` array attribute on the builder.
    ///
    /// # Safety
    /// As [`prt_amb_set_bool_array`], with `count` readable `i32`s.
    pub unsafe fn prt_amb_set_int_array(
        b: *mut PrtAttributeMapBuilder,
        key: *const c_char,
        values: *const i32,
        count: usize,
    );

    /// Set an `f64` array attribute on the builder.
    ///
    /// # Safety
    /// As [`prt_amb_set_bool_array`], with `count` readable `f64`s.
    pub unsafe fn prt_amb_set_float_array(
        b: *mut PrtAttributeMapBuilder,
        key: *const c_char,
        values: *const f64,
        count: usize,
    );

    /// Set a string array attribute on the builder.
    ///
    /// # Safety
    /// As [`prt_amb_set_bool_array`], with `count` valid NUL-terminated UTF-8 strings.
    pub unsafe fn prt_amb_set_string_array(
        b: *mut PrtAttributeMapBuilder,
        key: *const c_char,
        values: *const *const c_char,
        count: usize,
    );

    /// Build an immutable `AttributeMap` and reset the builder. Null on failure.
    ///
    /// # Safety
    /// `b` must be a valid builder; `out_status` null or a writable `i32`.
    pub unsafe fn prt_attribute_map_build(
        b: *mut PrtAttributeMapBuilder,
        out_status: *mut i32,
    ) -> *mut PrtAttributeMap;

    /// Destroy a built attribute map.
    ///
    /// # Safety
    /// `map` must be null or a valid handle that has not already been destroyed.
    pub unsafe fn prt_attribute_map_destroy(map: *mut PrtAttributeMap);

    /// Free a buffer returned by [`prt_generate`].
    ///
    /// # Safety
    /// `bytes` must be null or a pointer returned by [`prt_generate`] that has
    /// not already been freed.
    pub unsafe fn prt_bytes_free(bytes: *mut u8);

    /// Generate models from `shapes`, encode them with `encoder_id`, and return
    /// the single output block.
    ///
    /// On success `*out_bytes`/`*out_len` hold a heap buffer to free with
    /// [`prt_bytes_free`]; on failure they are null/0 and `*out_status` is set
    /// (including when the encoder yields zero or more than one output block).
    ///
    /// # Safety
    /// `session` and `resolve_map` must be valid handles. `shapes` must point to
    /// `shape_count` valid [`PrtShape`]s, and `encoder_id` to a NUL-terminated
    /// UTF-8 string, all outliving the call. `out_bytes`, `out_len`, `out_status`
    /// must be null or point to writable storage.
    pub unsafe fn prt_generate(
        session: *mut PrtSession,
        resolve_map: *const PrtResolveMap,
        shapes: *const PrtShape,
        shape_count: usize,
        encoder_id: *const c_char,
        out_bytes: *mut *mut u8,
        out_len: *mut usize,
        out_status: *mut i32,
    );
}
