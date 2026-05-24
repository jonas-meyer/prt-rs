//! Internal helpers for moving strings and status codes across the FFI boundary.

use crate::error::{Error, Result};
use cityengine_prt_sys as sys;
use core::ffi::c_char;
use core::ptr::NonNull;
use std::ffi::{CStr, CString};

/// Convert a `&str` into a `CString`, mapping interior NULs to
/// [`Error::InvalidString`].
pub(crate) fn to_cstring(s: &str) -> Result<CString> {
    CString::new(s).map_err(|_| Error::InvalidString)
}

/// Take ownership of a UTF-8 C string returned by the shim: copy it into a Rust
/// `String` and free the original with `prt_string_free`.
///
/// Returns [`Error::NullString`] if `ptr` is null.
pub(crate) fn take_string(ptr: *mut c_char) -> Result<String> {
    if ptr.is_null() {
        return Err(Error::NullString);
    }
    // SAFETY: `ptr` is non-null and, per the shim's contract, points to a
    // NUL-terminated UTF-8 string that ownership has been transferred for.
    let owned = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    // SAFETY: `ptr` was produced by the shim's allocator and is freed once here;
    // it is not used again afterwards.
    unsafe { sys::prt_string_free(ptr) };
    Ok(owned)
}

/// Read the shim's thread-local last-error message as an owned `String`.
pub(crate) fn last_error() -> String {
    let ptr = sys::prt_last_error();
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: a non-null, NUL-terminated UTF-8 string owned by the shim; we only
    // borrow it to copy its contents (no free).
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}

/// Adopt a raw handle returned by the shim into a safe wrapper, then check the
/// status. Wrapping *before* the check ensures an error still runs the wrapper's
/// `Drop` (no leak) when the shim returns a non-null handle with a non-OK status.
pub(crate) fn adopt<R, H>(
    raw: *mut R,
    status: i32,
    make: impl FnOnce(NonNull<R>) -> H,
) -> Result<H> {
    let handle = NonNull::new(raw).map(make);
    Error::check(status)?;
    handle.ok_or(Error::NullHandle)
}

/// Take (and free) a shim string, then check the status, so the string is never
/// leaked when the shim returns a non-null result with a non-OK status.
pub(crate) fn take_string_checked(ptr: *mut c_char, status: i32) -> Result<String> {
    let value = take_string(ptr);
    Error::check(status)?;
    value
}

/// Take ownership of a byte buffer returned by the shim: copy it into a `Vec<u8>`
/// and free the original with `prt_bytes_free`.
pub(crate) fn take_bytes(ptr: *mut u8, len: usize) -> Vec<u8> {
    if ptr.is_null() {
        return Vec::new();
    }
    // SAFETY: `ptr` points to `len` bytes produced by the shim.
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) }.to_vec();
    // SAFETY: `ptr` came from the shim's allocator and is freed exactly once here.
    unsafe { sys::prt_bytes_free(ptr) };
    bytes
}
