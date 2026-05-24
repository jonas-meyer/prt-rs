//! Loading Rule Packages (`.rpk`) into a [`ResolveMap`].

use crate::error::{Error, Result};
use crate::session::Session;
use crate::util;
use cityengine_prt_sys as sys;
use core::fmt;
use core::marker::PhantomData;
use core::ptr::NonNull;
use std::path::Path;

/// A PRT *resolve map*: the key-to-URI table extracted from a Rule Package
/// (`.rpk`), used to locate the rule file (CGB) and the package's assets.
///
/// Created from a [`Session`] (PRT must be initialized) and borrows it, so a
/// resolve map cannot be created without a live session and cannot outlive it.
pub struct ResolveMap<'a> {
    raw: NonNull<sys::PrtResolveMap>,
    _session: PhantomData<&'a Session>,
}

impl<'a> ResolveMap<'a> {
    /// Build a resolve map from a Rule Package URI. The session ties the
    /// resolve map's lifetime to a live PRT initialization.
    pub(crate) fn from_uri(_session: &'a Session, uri: &str) -> Result<Self> {
        let c_uri = util::to_cstring(uri)?;
        let mut status = 0_i32;
        // SAFETY: `c_uri` is a valid NUL-terminated string; `status` is a valid
        // out-pointer.
        let raw = unsafe { sys::prt_resolve_map_create(c_uri.as_ptr(), &mut status) };
        util::adopt(raw, status, |raw| Self {
            raw,
            _session: PhantomData,
        })
    }

    /// Build a resolve map from a filesystem path to an `.rpk`, made absolute and
    /// percent-encoded into a `file:` URI.
    pub(crate) fn from_path(session: &'a Session, path: &Path) -> Result<Self> {
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let s = absolute.to_str().ok_or(Error::InvalidString)?;
        Self::from_uri(session, &format!("file:{}", encode_uri_path(s)))
    }

    /// Return the key of the rule file (CGB) inside the package.
    pub fn find_cgb_key(&self) -> Result<String> {
        let mut status = 0_i32;
        // SAFETY: `raw` is a live resolve map; `status` is a valid out-pointer.
        let ptr = unsafe { sys::prt_resolve_map_find_cgb_key(self.raw.as_ptr(), &mut status) };
        util::take_string_checked(ptr, status)
    }

    /// Look up the URI (or value) associated with `key`.
    pub fn get_string(&self, key: &str) -> Result<String> {
        let c_key = util::to_cstring(key)?;
        let mut status = 0_i32;
        // SAFETY: `raw` is live, `c_key` is NUL-terminated, `status` is a valid
        // out-pointer.
        let ptr = unsafe {
            sys::prt_resolve_map_get_string(self.raw.as_ptr(), c_key.as_ptr(), &mut status)
        };
        util::take_string_checked(ptr, status)
    }

    /// Raw handle for the `-sys` generate call (crate-internal).
    pub(crate) fn as_raw(&self) -> *const sys::PrtResolveMap {
        self.raw.as_ptr().cast_const()
    }
}

impl Drop for ResolveMap<'_> {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `prt_resolve_map_create` and is destroyed
        // exactly once here.
        unsafe { sys::prt_resolve_map_destroy(self.raw.as_ptr()) };
    }
}

impl fmt::Debug for ResolveMap<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolveMap").finish_non_exhaustive()
    }
}

/// Percent-encode a path for a `file:` URI (RFC 3986): keep the unreserved set
/// and `/` separators, encode everything else (including non-ASCII bytes).
fn encode_uri_path(path: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(path.len());
    for &b in path.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::encode_uri_path;

    #[test]
    fn keeps_unreserved_and_separators() {
        assert_eq!(encode_uri_path("/data/candler.rpk"), "/data/candler.rpk");
        assert_eq!(encode_uri_path("/a-b_c.~/x"), "/a-b_c.~/x");
    }

    #[test]
    fn encodes_spaces_and_reserved() {
        assert_eq!(
            encode_uri_path("/My Files/a#b?.rpk"),
            "/My%20Files/a%23b%3F.rpk"
        );
    }

    #[test]
    fn encodes_non_ascii_as_utf8() {
        // 'ä' (U+00E4) is 0xC3 0xA4 in UTF-8.
        assert_eq!(encode_uri_path("/Gebäude"), "/Geb%C3%A4ude");
    }
}
