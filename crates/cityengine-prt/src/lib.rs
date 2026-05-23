//! # cityengine-prt
//!
//! Safe Rust bindings for the Esri CityEngine **PRT** (Procedural Runtime) SDK.
//! PRT is the engine behind CityEngine and PyPRT that turns CGA Rule Packages
//! (`.rpk`) plus initial shapes into generated 3D models.
//!
//! This crate is the high-level layer of the `prt-rs` workspace. It wraps the
//! raw FFI in [`cityengine-prt-sys`](cityengine_prt_sys) with RAII handles,
//! builders and a [`Result`]-based error type, so you never touch a raw pointer
//! or a `prt::Status` code directly.
//!
//! ## Status
//!
//! Experimental, and intentionally a *foundation*: session/init, version and
//! status reporting, console logging, and Rule-Package ([`ResolveMap`]) loading
//! are implemented. Model generation ([`Session::generate`]) is stubbed with a
//! documented roadmap (see its docs).
//!
//! ## Native dependency
//!
//! The underlying shim links the CityEngine PRT SDK, located at build time via
//! the `CITYENGINE_SDK_DIR` environment variable. `cargo check`, `clippy` and
//! `doc` work without the SDK; building a binary, test or example that calls
//! into PRT requires it. See the workspace `README.md`.
//!
//! ## Example
//!
//! ```ignore
//! use cityengine_prt::{ConsoleLogHandler, LogLevel, Session, set_log_level};
//!
//! let _log = ConsoleLogHandler::new()?;
//! set_log_level(LogLevel::Info);
//! println!("PRT {}", cityengine_prt::version()?);
//!
//! let session = Session::builder()
//!     .extension_path("/opt/cesdk/lib")
//!     .build()?;
//!
//! let rpk = session.resolve_map_from_path("/data/Building.rpk")?;
//! let cgb_key = rpk.find_cgb_key()?;
//! println!("rule file: {}", rpk.get_string(&cgb_key)?);
//! # Ok::<(), cityengine_prt::Error>(())
//! ```

mod error;
mod log;
mod resolve_map;
mod session;
mod util;

pub use error::{Error, Result};
pub use log::{ConsoleLogHandler, LogLevel, set_log_level};
pub use resolve_map::ResolveMap;
pub use session::{Session, SessionBuilder};

use cityengine_prt_sys as sys;

/// Return the PRT runtime version string (for example `"3.2.10650"`).
pub fn version() -> Result<String> {
    util::take_string(sys::prt_version())
}
